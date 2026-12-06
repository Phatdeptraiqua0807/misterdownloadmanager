// GitHub as the MDM crash reporter app (a GitHub App: Issues read/write, Metadata read, on this
// one repository). Its private key lives only in the Worker's secrets.

const API = 'https://api.github.com';
const UA = 'mdm-crash-relay';

function b64url(bytes) {
  let s = '';
  for (const b of bytes) s += String.fromCharCode(b);
  return btoa(s).replace(/=+$/, '').replace(/\+/g, '-').replace(/\//g, '_');
}

function derLength(n) {
  if (n < 0x80) return [n];
  const out = [];
  while (n > 0) {
    out.unshift(n & 0xff);
    n >>= 8;
  }
  return [0x80 | out.length, ...out];
}

/** GitHub gives a PKCS#1 key ("BEGIN RSA PRIVATE KEY"); Web Crypto reads PKCS#8: wrap it. */
export function pemToPkcs8(pem) {
  const body = pem.replace(/-----[^-]+-----/g, '').replace(/\s+/g, '');
  const der = Uint8Array.from(atob(body), (c) => c.charCodeAt(0));
  if (pem.includes('BEGIN PRIVATE KEY')) return der;
  // SEQUENCE { INTEGER 0, SEQUENCE { OID rsaEncryption, NULL }, OCTET STRING { pkcs1 } }
  const algo = [0x30, 0x0d, 0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01, 0x05, 0x00];
  const octet = [0x04, ...derLength(der.length)];
  const inner = [0x02, 0x01, 0x00, ...algo, ...octet];
  const total = inner.length + der.length;
  const out = new Uint8Array([0x30, ...derLength(total), ...inner, ...der]);
  return out;
}

export async function appJwt(appId, pem, now = Math.floor(Date.now() / 1000)) {
  const key = await crypto.subtle.importKey(
    'pkcs8',
    pemToPkcs8(pem),
    { name: 'RSASSA-PKCS1-v1_5', hash: 'SHA-256' },
    false,
    ['sign'],
  );
  const enc = new TextEncoder();
  const head = b64url(enc.encode(JSON.stringify({ alg: 'RS256', typ: 'JWT' })));
  const claims = b64url(enc.encode(JSON.stringify({ iat: now - 60, exp: now + 540, iss: String(appId) })));
  const sig = await crypto.subtle.sign('RSASSA-PKCS1-v1_5', key, enc.encode(`${head}.${claims}`));
  return `${head}.${claims}.${b64url(new Uint8Array(sig))}`;
}

export class GitHub {
  constructor(env, fetchImpl = fetch) {
    this.env = env;
    this.fetch = fetchImpl;
    this.repo = env.REPO;
    this.token = null;
    this.expires = 0;
  }

  async installationToken() {
    if (this.token && Date.now() < this.expires - 60_000) return this.token;
    const jwt = await appJwt(this.env.GITHUB_APP_ID, this.env.GITHUB_APP_PRIVATE_KEY);
    const headers = { Authorization: `Bearer ${jwt}`, Accept: 'application/vnd.github+json', 'User-Agent': UA };
    const inst = await this.fetch(`${API}/repos/${this.repo}/installation`, { headers });
    if (!inst.ok) throw new Error(`installation: HTTP ${inst.status}`);
    const { id } = await inst.json();
    const t = await this.fetch(`${API}/app/installations/${id}/access_tokens`, { method: 'POST', headers });
    if (!t.ok) throw new Error(`token: HTTP ${t.status}`);
    const j = await t.json();
    this.token = j.token;
    this.expires = Date.parse(j.expires_at);
    return this.token;
  }

  async call(method, path, body) {
    const token = await this.installationToken();
    const r = await this.fetch(`${API}${path}`, {
      method,
      headers: {
        Authorization: `Bearer ${token}`,
        Accept: 'application/vnd.github+json',
        'User-Agent': UA,
        'X-GitHub-Api-Version': '2022-11-28',
        ...(body ? { 'Content-Type': 'application/json' } : {}),
      },
      body: body ? JSON.stringify(body) : undefined,
    });
    if (!r.ok) throw new Error(`${method} ${path}: HTTP ${r.status}`);
    return r.status === 204 ? null : r.json();
  }

  getIssue(n) {
    return this.call('GET', `/repos/${this.repo}/issues/${n}`);
  }

  createIssue(title, body, labels) {
    return this.call('POST', `/repos/${this.repo}/issues`, { title, body, labels });
  }

  updateIssue(n, fields) {
    return this.call('PATCH', `/repos/${this.repo}/issues/${n}`, fields);
  }

  comment(n, body) {
    return this.call('POST', `/repos/${this.repo}/issues/${n}/comments`, { body });
  }

  /** The issue a signature already has, found by the marker in its body (when the record is lost). */
  async findByMarker(marker) {
    const q = encodeURIComponent(`repo:${this.repo} is:issue in:body "${marker}"`);
    const r = await this.call('GET', `/search/issues?q=${q}&per_page=5`);
    return r.items?.[0]?.number ?? null;
  }

  /** The first release published after `time`: the version a fix closed then shipped in. */
  async releaseAfter(time) {
    const list = await this.call('GET', `/repos/${this.repo}/releases?per_page=50`);
    const after = list
      .filter((r) => !r.draft && r.published_at && Date.parse(r.published_at) > Date.parse(time))
      .sort((a, b) => Date.parse(a.published_at) - Date.parse(b.published_at));
    return after[0]?.tag_name?.replace(/^v/, '') ?? null;
  }
}
