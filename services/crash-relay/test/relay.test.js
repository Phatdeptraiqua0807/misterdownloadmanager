import assert from 'node:assert/strict';
import { generateKeyPairSync, createVerify } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { beforeEach, describe, test } from 'node:test';

import { appJwt } from '../src/github.js';
import { handle } from '../src/index.js';
import { fnv1a32, trimFunction } from '../src/names.js';
import { clearMemory, indexUrl } from '../src/symbols.js';
import { osLabel, rendererLabel } from '../src/validate.js';
import { compareVersions } from '../src/version.js';
import { D1, FakeGitHub, INDEX_060, MemoryKV, fakeFetch, makeIndex, report } from './helpers.js';

const REPO = 'anefzaoui/misterdownloadmanager';
const INDEX_URL = indexUrl(REPO, '0.6.0', 'windows-x64');
const reindex = (v) => ({ ...INDEX_060, version: v });

let env;
let gh;
let fetch;

function post(body, headers = {}) {
  const text = typeof body === 'string' ? body : JSON.stringify(body);
  return handle(
    new Request('https://relay.test/v1/report', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'CF-Connecting-IP': '198.51.100.7', ...headers },
      body: text,
    }),
    env,
    { github: gh, fetch },
  );
}

const id = (n) => String(n).padStart(32, '0');

beforeEach(() => {
  clearMemory();
  env = { REPO, DB: new D1(), INDEX: new MemoryKV(), MAX_NEW_ISSUES_PER_DAY: '20' };
  gh = new FakeGitHub();
  fetch = fakeFetch({
    [INDEX_URL]: INDEX_060,
    [indexUrl(REPO, '0.6.1', 'windows-x64')]: reindex('0.6.1'),
    [indexUrl(REPO, '0.6.2', 'windows-x64')]: reindex('0.6.2'),
    [indexUrl(REPO, '0.6.0', 'linux-x86_64')]: makeIndex('0.6.0', 'linux-x86_64', {
      misterdownloadmanager: { ranges: [[0x1000, 0x1fff], [0x2000, 0x2400], [0x9000, 0x9100]], names: INDEX_060_NAMES },
    }),
  });
});

const INDEX_060_NAMES = [
  'misterdownloadmanager::winui::combo_edit',
  'misterdownloadmanager::dialogs::AddUrl::show',
  'egui::context::Context::write',
  'parking_lot::raw_rwlock::RawRwLock::lock_exclusive_slow',
];

describe('a first report', () => {
  test('opens one issue with the title, labels and table, and keeps the note private', async () => {
    const r = await post(report({ note: 'I opened Add URL and pasted C:\\Users\\Someone\\file.zip' }));
    assert.equal(r.status, 200);
    assert.deepEqual(await r.json(), { status: 'filed', issue: 100 });
    const issue = gh.issues.get(100);
    assert.equal(issue.title, '[Automatic Freeze Report] freeze in misterdownloadmanager::winui::combo_edit');
    assert.deepEqual(issue.labels, ['bug', 'automatic report', 'freeze report', 'Windows']);
    assert.match(issue.body, /\| Reports \| 1 \|/);
    assert.match(issue.body, /\| MDM versions \| 0\.6\.0 \(1\) \|/);
    assert.match(issue.body, /\| Systems \| Windows 11 \(26100\) x86_64 \(1\) \|/);
    assert.match(issue.body, /\| Drawing with \| Direct3D 12 on NVIDIA \(1\) \|/);
    assert.match(issue.body, / {2}0: ntdll\.dll \+ 0xa124\n {2}1: parking_lot/);
    // Nothing of the note, nor the raw system or GPU text, reaches GitHub.
    assert.doesNotMatch(issue.body, /Someone|Add URL|Pro 24H2|RTX/);
    const notes = env.DB.rows('SELECT * FROM notes');
    assert.equal(notes.length, 1);
    const kept = notes[0];
    assert.equal(kept.issue, 100);
    assert.match(kept.note, /pasted/);
  });

  test('a replay of the same report id changes nothing', async () => {
    await post(report());
    const again = await post(report());
    assert.deepEqual(await again.json(), { status: 'duplicate', issue: 100 });
    assert.equal(gh.issues.size, 1);
    assert.match(gh.issues.get(100).body, /\| Reports \| 1 \|/);
  });

  test('each kind has its own title prefix and label', async () => {
    await post(
      report({
        id: id(1),
        kind: 'crash',
        signature: 'crash in misterdownloadmanager::app::App::dialogs',
        freeze: undefined,
        frames: [{ module: 'misterdownloadmanager.exe', offset: 0x1500, function: 'misterdownloadmanager::app::App::dialogs' }],
      }),
    );
    await post(
      report({
        id: id(2),
        kind: 'panic',
        signature: 'panic in crates/app/src/list.rs:120',
        freeze: undefined,
        frames: [],
        os: { name: 'Linux', version: 'Ubuntu 24.04.1 LTS', arch: 'x86_64' },
      }),
    );
    assert.equal(gh.issues.get(100).title, '[Automatic Crash Report] crash in misterdownloadmanager::app::App::dialogs');
    assert.deepEqual(gh.issues.get(100).labels, ['bug', 'automatic report', 'crash report', 'Windows']);
    assert.equal(gh.issues.get(101).title, '[Automatic Error Report] panic in crates/app/src/list.rs:120');
    assert.deepEqual(gh.issues.get(101).labels, ['bug', 'automatic report', 'error report', 'Linux']);
    assert.match(gh.issues.get(101).body, /Ubuntu 24\.04\.1 x86_64/);
  });
});

describe('later reports of the same signature', () => {
  test('the same case is counted without a comment', async () => {
    await post(report({ id: id(1) }));
    await post(report({ id: id(2) }));
    assert.equal(gh.issues.size, 1);
    assert.match(gh.issues.get(100).body, /\| Reports \| 2 \|/);
    assert.equal(gh.comments.length, 0);
  });

  test('a new version or system is a comment; the table follows', async () => {
    await post(report({ id: id(1) }));
    await post(report({ id: id(2), mdm: { version: '0.6.1', build: 'abcdef0' } }));
    assert.equal(gh.comments.length, 1);
    assert.match(gh.comments[0].body, /New for this problem: MDM 0\.6\.1\./);
    assert.match(gh.issues.get(100).body, /\| MDM versions \| 0\.6\.0 \(1\), 0\.6\.1 \(1\) \|/);
    await post(report({ id: id(3), os: { name: 'Windows', version: 'Windows 10 Home 22H2 (19045)', arch: 'x86_64' } }));
    assert.equal(gh.comments.length, 2);
    assert.match(gh.comments[1].body, /Windows 10 \(19045\) x86_64/);
  });

  test('a different stack is a comment with the stack', async () => {
    await post(report({ id: id(1) }));
    const frames = report().frames.slice(3);
    await post(report({ id: id(2), frames }));
    assert.equal(gh.comments.length, 1);
    assert.match(gh.comments[0].body, /a different stack/);
    assert.match(gh.comments[0].body, /```\n {2}0: misterdownloadmanager::winui::combo_edit/);
  });

  test('closed as fixed: older or the fixed version only counts, a newer one reopens', async () => {
    await post(report({ id: id(1) }));
    gh.close(100, 'completed', '2026-12-10T00:00:00Z');
    gh.releases.push({ version: '0.6.1', published: '2026-12-11T00:00:00Z' });
    await post(report({ id: id(2) }));
    await post(report({ id: id(3), mdm: { version: '0.6.1', build: 'abcdef0' } }));
    assert.equal(gh.issues.get(100).state, 'closed');
    assert.equal(gh.comments.length, 0);
    assert.match(gh.issues.get(100).body, /\| Reports \| 3 \|/);
    await post(report({ id: id(4), mdm: { version: '0.6.2', build: 'abcdef1' } }));
    assert.equal(gh.issues.get(100).state, 'open');
    assert.equal(gh.comments.length, 1);
    assert.match(gh.comments[0].body, /^Seen again in MDM 0\.6\.2 on Windows 11 \(26100\) x86_64, after the fix in 0\.6\.1: reopened\./);
  });

  test('closed as not planned is only counted', async () => {
    await post(report({ id: id(1) }));
    gh.close(100, 'not_planned', '2026-12-10T00:00:00Z');
    gh.releases.push({ version: '0.6.1', published: '2026-12-11T00:00:00Z' });
    await post(report({ id: id(2), mdm: { version: '0.6.2', build: 'abcdef1' } }));
    assert.equal(gh.issues.get(100).state, 'closed');
    assert.equal(gh.comments.length, 0);
  });

  test('a lost record finds its issue again by the marker', async () => {
    await post(report({ id: id(1) }));
    env.DB = new D1();
    clearMemory();
    await post(report({ id: id(2) }));
    assert.equal(gh.issues.size, 1);
  });
});

describe('held, never posted', () => {
  test('a version that is no release: answered, nothing written, not even its note', async () => {
    for (let n = 0; n < 50; n++) {
      const r = await post(report({ id: id(n), mdm: { version: `9.9.${n}`, build: 'abcdef0' }, note: 'hello' }));
      assert.equal(r.status, 202);
    }
    assert.equal(gh.issues.size, 0);
    assert.equal(env.DB.writes, 0);
    assert.equal(env.INDEX.writes ?? 0, 0);
  });

  test('Android (no symbols published yet)', async () => {
    const r = await post(report({ os: { name: 'Android', version: 'Android 14', arch: 'aarch64' } }));
    assert.equal(r.status, 202);
    assert.equal(gh.issues.size, 0);
  });

  test('past the daily cap of new issues', async () => {
    env.MAX_NEW_ISSUES_PER_DAY = '1';
    await post(report({ id: id(1) }));
    const r = await post(
      report({
        id: id(2),
        signature: 'freeze in misterdownloadmanager::dialogs::AddUrl::show',
        frames: report().frames.slice(4),
      }),
    );
    assert.equal(r.status, 202);
    assert.equal(gh.issues.size, 1);
    assert.equal(env.DB.rows('SELECT id FROM held').length, 1);
    // Its signature isn't left claimed: a report of it tomorrow opens the issue.
    assert.equal(env.DB.rows('SELECT hash FROM signatures').length, 1);
  });

  test('held reports and notes are capped a day', async () => {
    env.MAX_NEW_ISSUES_PER_DAY = '0';
    env.MAX_HELD_PER_DAY = '2';
    for (let n = 0; n < 5; n++) assert.equal((await post(report({ id: id(n) }))).status, 202);
    assert.equal(env.DB.rows('SELECT id FROM held').length, 2);
    env.MAX_NEW_ISSUES_PER_DAY = '20';
    env.MAX_NOTES_PER_DAY = '3';
    for (let n = 10; n < 16; n++) await post(report({ id: id(n), note: `note ${n}` }));
    assert.equal(env.DB.rows('SELECT id FROM notes').length, 3);
  });

  test("while one report opens a signature's issue, another of it is asked to come back", async () => {
    // The row a first report claims before it asks GitHub (db.js claim): one wins the insert.
    const { sha256hex } = await import('../src/issues.js');
    const { claim } = await import('../src/db.js');
    const hash = (await sha256hex(report().signature)).slice(0, 32);
    const nowSec = Math.floor(Date.now() / 1000);
    const claimed = {
      hash: await sha256hex(report().signature),
      signature: report().signature,
      kind: 'freeze',
      issue: null,
      count: 0,
      first: '2026-12-06T00:00:00Z',
      last: '2026-12-06T00:00:00Z',
      firstVersion: '0.6.0',
      firstSystem: 'Windows 11 (26100) x86_64',
      firstStack: '  0: ntdll.dll + 0xa124',
      versions: {},
      systems: {},
      renderers: {},
      stacks: [],
      fixed: null,
      creating: nowSec,
    };
    assert.equal(await claim(env.DB, hash, claimed, nowSec), true);
    assert.equal(await claim(env.DB, hash, claimed, nowSec), false);
    assert.equal((await post(report({ id: id(1) }))).status, 503);
    assert.equal(gh.issues.size, 0);
    // A claim left by a report that never finished (2 minutes on) is taken over.
    env.DB.db.prepare('UPDATE signatures SET record = ?').run(JSON.stringify({ ...claimed, creating: nowSec - 600 }));
    assert.equal((await post(report({ id: id(2) }))).status, 200);
    assert.equal(gh.issues.size, 1);
  });

  test('a busy day of one known problem costs two writes a report', async () => {
    await post(report({ id: id(0) }));
    const w = env.DB.writes;
    for (let n = 1; n <= 20; n++) await post(report({ id: id(n) }));
    assert.equal(env.DB.writes - w, 40);
    assert.equal(env.INDEX.writes, 1);
  });
});

describe('refused', () => {
  const cases = {
    'an unknown field': report({ extra: 'x' }),
    'an unknown kind': report({ kind: 'bug' }),
    'free text in a function name': report({
      frames: [{ module: 'misterdownloadmanager.exe', offset: 0x1010, function: 'Visit my site' }],
    }),
    'a URL in a module': report({ frames: [{ module: 'https://x', offset: 1 }] }),
    'a frame outside every function': report({
      frames: [{ module: 'misterdownloadmanager.exe', offset: 0x5000, function: 'misterdownloadmanager::winui::combo_edit' }],
    }),
    'a function the release lacks': report({
      signature: 'freeze in misterdownloadmanager::buy_now',
      frames: [{ module: 'misterdownloadmanager.exe', offset: 0x1010, function: 'misterdownloadmanager::buy_now' }],
    }),
    'a signature from elsewhere': report({ signature: 'freeze in misterdownloadmanager::elsewhere' }),
    'a home path in the system': report({ os: { name: 'Windows', version: 'C:\\Users\\Someone', arch: 'x86_64' } }),
    'an e-mail in the renderer': report({ renderer: 'OpenGL by someone@example.com' }),
    'an IP address': report({ os: { name: 'Linux', version: 'Ubuntu 10.0.0.12', arch: 'x86_64' } }),
    'too many frames': report({ frames: Array(49).fill({ module: 'ntdll.dll', offset: 1 }) }),
    'a wrong schema': report({ schema: 2 }),
    'a version with text': report({ mdm: { version: '0.6.0 buy now', build: 'abcdef0' } }),
    'a panic location climbing out': report({ kind: 'panic', freeze: undefined, signature: 'panic in ../../etc/passwd.rs:1' }),
  };
  for (const [what, body] of Object.entries(cases)) {
    test(what, async () => {
      const r = await post(body);
      assert.equal(r.status, 400, `${what}: ${JSON.stringify(await r.json())}`);
      assert.equal(gh.issues.size, 0);
    });
  }

  test('not JSON, too large, wrong type', async () => {
    assert.equal((await post('{')).status, 400);
    assert.equal((await post('x'.repeat(20000))).status, 400);
    assert.equal((await post(report(), { 'Content-Type': 'text/plain' })).status, 415);
  });

  test('over the rate limit', async () => {
    env.RL_IP = { limit: async () => ({ success: false }) };
    assert.equal((await post(report())).status, 429);
    assert.equal(gh.issues.size, 0);
  });

  test('a system module keeps only its module and offset', async () => {
    const frames = [{ module: 'ntdll.dll', offset: 0x10, function: 'NtWaitForSingleObject' }, ...report().frames.slice(1)];
    await post(report({ frames }));
    assert.doesNotMatch(gh.issues.get(100).body, /NtWaitForSingleObject/);
    assert.match(gh.issues.get(100).body, /0: ntdll\.dll \+ 0x10/);
  });
});

describe('pieces', () => {
  test('function names are trimmed as report.rs trims them', () => {
    assert.equal(trimFunction('misterdownloadmanager::winui::combo_edit::{{closure}}'), 'misterdownloadmanager::winui::combo_edit');
    assert.equal(trimFunction('mdm_engine::job::Job<alloc::string::String>::run'), 'mdm_engine::job::Job::run');
    assert.equal(trimFunction('crashy::frozen(std::sync::Mutex<i32>*)'), 'crashy::frozen');
    assert.equal(trimFunction('<T as core::fmt::Debug>::fmt'), 'T as core::fmt::Debug');
  });

  test('FNV-1a matches the reference values', () => {
    assert.equal(fnv1a32(''), 0x811c9dc5);
    assert.equal(fnv1a32('a'), 0xe40c292c);
    assert.equal(fnv1a32('foobar'), 0xbf9cf968);
  });

  test('systems and renderers in the relay own words', () => {
    assert.equal(osLabel('Windows', 'Windows 11 Pro 24H2 (26100)', 'x86_64'), 'Windows 11 (26100) x86_64');
    // As 0.5.2 words it (#2549).
    assert.equal(osLabel('Windows', 'Windows 11 Pro 26H1 (build 28000)', 'x86_64'), 'Windows 11 (28000) x86_64');
    assert.equal(osLabel('Linux', 'Fedora Linux 41 (Workstation Edition)', 'x86_64'), 'Fedora Linux 41 x86_64');
    assert.equal(osLabel('Linux', 'MyBox 1.0', 'aarch64'), 'Linux aarch64');
    assert.equal(osLabel('macOS', 'macOS 15.1.1', 'aarch64'), 'macOS 15.1.1 aarch64');
    assert.equal(
      rendererLabel('OpenGL on Intel(R) UHD Graphics 620 (4.6.0 - Build 31.0.101.2125) — Direct3D 12 failed here before'),
      'OpenGL on Intel',
    );
    assert.equal(rendererLabel('Direct3D 12 on My Custom GPU'), 'Direct3D 12');
  });

  test('versions order as releases do', () => {
    assert.ok(compareVersions('0.6.0-pre.2', '0.6.0') < 0);
    assert.ok(compareVersions('0.6.1', '0.6.0') > 0);
    assert.ok(compareVersions('0.10.0', '0.9.9') > 0);
    assert.equal(compareVersions('0.6.0', '0.6.0'), 0);
  });

  test("the app's key signs a JWT GitHub can check (PKCS#1, as GitHub hands it out)", async () => {
    const { privateKey, publicKey } = generateKeyPairSync('rsa', {
      modulusLength: 2048,
      privateKeyEncoding: { type: 'pkcs1', format: 'pem' },
      publicKeyEncoding: { type: 'spki', format: 'pem' },
    });
    const jwt = await appJwt(12345, privateKey, 1_800_000_000);
    const [h, c, s] = jwt.split('.');
    const claims = JSON.parse(Buffer.from(c, 'base64url').toString());
    assert.deepEqual(claims, { iat: 1_799_999_940, exp: 1_800_000_540, iss: '12345' });
    const v = createVerify('RSA-SHA256');
    v.update(`${h}.${c}`);
    assert.ok(v.verify(publicKey, Buffer.from(s, 'base64url')));
  });
});

describe('a real release index (0.5.2, Windows x64, as symbols.py makes it)', () => {
  const real = JSON.parse(readFileSync(new URL('./fixtures/functions-0.5.2-windows-x64.json', import.meta.url), 'utf8'));
  const url052 = indexUrl(REPO, '0.5.2', 'windows-x64');
  const v052 = { version: '0.5.2', build: '605a0c7' };

  test('#2549 as 0.5.2 reported it: system frames only, its signature from the first', async () => {
    fetch = fakeFetch({ [url052]: real });
    const offsets = [0x1aa2a, 0x1a3a7];
    const r = await post(
      report({
        mdm: v052,
        os: { name: 'Windows', version: 'Windows 11 Pro 26H1 (build 28000)', arch: 'x86_64' },
        renderer: 'OpenGL on AMD Radeon HD 7470 (3.3.13399 Core Profile Context 15.201.1201.0)',
        signature: 'freeze in CoreUIComponents.dll+0x1aa2a',
        frames: [
          ...offsets.map((offset) => ({ module: 'CoreUIComponents.dll', offset })),
          { module: 'textinputframework.dll', offset: 0x756db },
          { module: 'ntdll.dll', offset: 0x165cf4 },
        ],
      }),
    );
    assert.equal(r.status, 200, JSON.stringify(await r.clone().json()));
    const issue = gh.issues.get(100);
    assert.equal(issue.title, '[Automatic Freeze Report] freeze in CoreUIComponents.dll+0x1aa2a');
    assert.match(issue.body, /Windows 11 \(28000\) x86_64/);
    assert.match(issue.body, /OpenGL on AMD \(1\)/);
  });

  test("MDM's own functions pass; names the release lacks don't", async () => {
    fetch = fakeFetch({ [url052]: real });
    const ok = await post(
      report({
        id: id(1),
        mdm: v052,
        kind: 'crash',
        freeze: undefined,
        signature: 'crash in misterdownloadmanager::app::App::dialogs',
        frames: [{ module: 'misterdownloadmanager.exe', offset: 0x2000, function: 'misterdownloadmanager::app::App::dialogs' }],
      }),
    );
    assert.equal(ok.status, 200);
    const bad = await post(
      report({
        id: id(2),
        mdm: v052,
        kind: 'crash',
        freeze: undefined,
        signature: 'crash in misterdownloadmanager::free_prizes',
        frames: [{ module: 'misterdownloadmanager.exe', offset: 0x2000, function: 'misterdownloadmanager::free_prizes' }],
      }),
    );
    assert.equal(bad.status, 400);
    assert.equal(gh.issues.size, 1);
  });
});
