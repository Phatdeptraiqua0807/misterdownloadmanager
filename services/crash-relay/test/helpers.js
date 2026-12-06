import { readdirSync, readFileSync } from 'node:fs';
import { DatabaseSync } from 'node:sqlite';

import { fnv1a32 } from '../src/names.js';

const MIGRATIONS = new URL('../migrations/', import.meta.url);

// D1's binding over node:sqlite (as website/ratings' tests do): prepare/bind/first/all/run, and
// batch in one transaction. `writes` counts the statements that change rows.
class Statement {
  constructor(d1, sql, args = []) {
    this.d1 = d1;
    this.sql = sql;
    this.args = args;
  }
  bind(...args) {
    return new Statement(this.d1, this.sql, args);
  }
  async first(column) {
    const row = this.d1.db.prepare(this.sql).get(...this.args);
    if (!/^\s*SELECT\b/i.test(this.sql) && row) this.d1.writes++;
    if (!row) return null;
    return column ? row[column] : { ...row };
  }
  async all() {
    return { success: true, results: this.d1.db.prepare(this.sql).all(...this.args).map((r) => ({ ...r })) };
  }
  async run() {
    return this.runNow();
  }
  runNow() {
    const info = this.d1.db.prepare(this.sql).run(...this.args);
    if (Number(info.changes)) this.d1.writes++;
    return { success: true, results: [], meta: { changes: Number(info.changes) } };
  }
}

export class D1 {
  constructor() {
    this.writes = 0;
    this.db = new DatabaseSync(':memory:');
    for (const f of readdirSync(MIGRATIONS).sort()) this.db.exec(readFileSync(new URL(f, MIGRATIONS), 'utf8'));
  }
  prepare(sql) {
    return new Statement(this, sql);
  }
  async batch(statements) {
    this.db.exec('BEGIN');
    try {
      const out = statements.map((s) => s.runNow());
      this.db.exec('COMMIT');
      return out;
    } catch (e) {
      this.db.exec('ROLLBACK');
      throw e;
    }
  }
  rows(sql) {
    return this.db.prepare(sql).all().map((r) => ({ ...r }));
  }
}

export class MemoryKV {
  constructor() {
    this.map = new Map();
  }
  async get(k) {
    return this.map.has(k) ? this.map.get(k) : null;
  }
  async put(k, v) {
    this.writes = (this.writes ?? 0) + 1;
    this.map.set(k, v);
  }
  keys(prefix) {
    return [...this.map.keys()].filter((k) => k.startsWith(prefix));
  }
}

function b64(u32) {
  const bytes = new Uint8Array(new Uint32Array(u32).buffer);
  let s = '';
  for (const b of bytes) s += String.fromCharCode(b);
  return btoa(s);
}

/** An index as symbols.py writes it. */
export function makeIndex(version, platform, modules) {
  const out = { schema: 1, version, platform, modules: {} };
  for (const [name, { ranges, names }] of Object.entries(modules)) {
    out.modules[name] = {
      ranges: b64(ranges.flat()),
      names: b64([...new Set(names.map(fnv1a32))].sort((a, b) => a - b)),
    };
  }
  return out;
}

export const INDEX_060 = makeIndex('0.6.0', 'windows-x64', {
  'misterdownloadmanager.exe': {
    ranges: [
      [0x1000, 0x1fff],
      [0x2000, 0x2400],
      [0x9000, 0x9100],
    ],
    names: [
      'misterdownloadmanager::winui::combo_edit',
      'misterdownloadmanager::dialogs::AddUrl::show',
      'egui::context::Context::write',
      'parking_lot::raw_rwlock::RawRwLock::lock_exclusive_slow',
      'misterdownloadmanager::app::App::dialogs',
    ],
  },
});

/** Fake fetch serving release assets by URL. */
export function fakeFetch(assets) {
  const calls = [];
  const fn = async (url) => {
    calls.push(String(url));
    if (Object.hasOwn(assets, url)) return new Response(JSON.stringify(assets[url]), { status: 200 });
    return new Response('Not Found', { status: 404 });
  };
  fn.calls = calls;
  return fn;
}

/** Fake GitHub with the calls issues.js makes. */
export class FakeGitHub {
  constructor() {
    this.issues = new Map();
    this.comments = [];
    this.releases = [];
    this.next = 100;
    this.log = [];
  }
  async findByMarker(m) {
    for (const [n, i] of this.issues) if (i.body.includes(m)) return n;
    return null;
  }
  async createIssue(title, body, labels) {
    const number = this.next++;
    this.issues.set(number, { number, title, body, labels, state: 'open', state_reason: null, closed_at: null });
    this.log.push(['create', number]);
    return { number };
  }
  async getIssue(n) {
    return { ...this.issues.get(n) };
  }
  async updateIssue(n, fields) {
    const i = this.issues.get(n);
    Object.assign(i, fields);
    if (fields.state === 'open') {
      i.state_reason = 'reopened';
      i.closed_at = null;
    }
    this.log.push(['update', n, Object.keys(fields).join(',')]);
  }
  async comment(n, body) {
    this.comments.push({ n, body });
  }
  async releaseAfter(time) {
    const after = this.releases.filter((r) => r.published > time).sort((a, b) => (a.published < b.published ? -1 : 1));
    return after[0]?.version ?? null;
  }
  close(n, reason, at) {
    Object.assign(this.issues.get(n), { state: 'closed', state_reason: reason, closed_at: at });
  }
}

export function report(over = {}) {
  return {
    schema: 1,
    id: 'a'.repeat(32),
    kind: 'freeze',
    signature: 'freeze in misterdownloadmanager::winui::combo_edit',
    mdm: { version: '0.6.0', build: '181b4027f' },
    os: { name: 'Windows', version: 'Windows 11 Pro 24H2 (26100)', arch: 'x86_64' },
    renderer: 'Direct3D 12 on NVIDIA GeForce RTX 3060',
    freeze: { seconds: 9, verdict: 'waiting' },
    frames: [
      { module: 'ntdll.dll', offset: 0xa124 },
      { module: 'misterdownloadmanager.exe', offset: 0x1010, function: 'parking_lot::raw_rwlock::RawRwLock::lock_exclusive_slow' },
      { module: 'misterdownloadmanager.exe', offset: 0x1200, function: 'egui::context::Context::write' },
      { module: 'misterdownloadmanager.exe', offset: 0x2010, function: 'misterdownloadmanager::winui::combo_edit' },
      { module: 'misterdownloadmanager.exe', offset: 0x9050, function: 'misterdownloadmanager::dialogs::AddUrl::show' },
    ],
    ...over,
  };
}
