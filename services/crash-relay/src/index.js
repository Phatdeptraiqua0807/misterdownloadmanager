// MDM's crash relay: POST /v1/report takes one report from MDM (crates/crash/src/auto.rs), checks
// it, and files it on GitHub as the crash reporter app. See README.md.

import { GitHub } from './github.js';
import { keepNote, remember, seen, take } from './db.js';
import { file, sha256hex } from './issues.js';
import { checkFrames, loadIndex, platformOf } from './symbols.js';
import { MAX_BODY, Refused, validate } from './validate.js';

const json = (status, body) =>
  new Response(JSON.stringify(body), { status, headers: { 'Content-Type': 'application/json' } });

/** A rate-limit binding said no (absent bindings, as in tests, allow). */
async function limited(binding, key) {
  if (!binding) return false;
  const { success } = await binding.limit({ key });
  return !success;
}

export async function handle(request, env, deps = {}) {
  const url = new URL(request.url);
  if (request.method === 'GET' && url.pathname === '/') {
    return new Response('MDM crash relay. See https://github.com/' + env.REPO + '\n');
  }
  if (url.pathname !== '/v1/report') return json(404, { error: 'not found' });
  if (request.method !== 'POST') return json(405, { error: 'POST only' });
  if (!(request.headers.get('Content-Type') ?? '').startsWith('application/json')) {
    return json(415, { error: 'JSON only' });
  }
  if (Number(request.headers.get('Content-Length') ?? 0) > MAX_BODY) return json(413, { error: 'too large' });
  // The address is only a rate-limit key here: it isn't stored or passed on.
  const ip = request.headers.get('CF-Connecting-IP') ?? '';
  if (await limited(env.RL_IP, ip)) return json(429, { error: 'slow down' });

  const raw = await request.text();
  let report;
  try {
    report = validate(raw);
  } catch (e) {
    if (e instanceof Refused) return json(400, { error: e.why });
    throw e;
  }

  const db = env.DB;
  const nowSec = Math.floor(Date.now() / 1000);
  const before = await seen(db, report.id);
  if (before) return json(200, { ...before, status: 'duplicate' });

  const sigHash = (await sha256hex(report.signature)).slice(0, 32);
  if (await limited(env.RL_SIG, sigHash)) return json(429, { error: 'slow down' });

  // A real release only: its function index must exist and agree with the stack. A version
  // without one costs no write at all: answered "held", nothing kept, not even its note.
  const platform = platformOf(report.os, report.arch);
  let index = null;
  try {
    index = platform ? await loadIndex(env, report.version, platform, deps.fetch) : null;
  } catch {
    return json(503, { error: 'try later' });
  }
  if (!index) return json(202, { status: 'held' });
  let frames;
  try {
    frames = checkFrames(index, report);
  } catch (e) {
    if (e instanceof Refused) return json(400, { error: e.why });
    throw e;
  }

  const gh = deps.github ?? new GitHub(env, deps.fetch);
  let result;
  try {
    result = await file(env, gh, report, frames, nowSec);
  } catch {
    return json(503, { error: 'try later' });
  }
  if (result.status === 'busy') return json(503, { error: 'try later' });
  // The user's own words: never on GitHub, a few hundred a day at most. The maintainer reads
  // them with wrangler (README).
  if (report.note && (await take(db, 'notes', Number(env.MAX_NOTES_PER_DAY ?? 200), nowSec))) {
    await keepNote(db, report, result.issue ?? null, nowSec);
  }
  const out = { status: result.status, ...(result.issue ? { issue: result.issue } : {}) };
  await remember(db, report.id, out, nowSec);
  return json(result.status === 'held' ? 202 : 200, out);
}

export default {
  fetch(request, env) {
    return handle(request, env);
  },
};
