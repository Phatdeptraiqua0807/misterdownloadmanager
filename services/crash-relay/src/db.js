// What the relay keeps, in D1 (migrations/0001_crash_relay.sql). Every write a report makes is
// here; KV only caches the releases' function indexes (read-mostly).

const DAY = 86400;

export const today = (nowSec) => new Date(nowSec * 1000).toISOString().slice(0, 10);

export async function getRecord(db, hash) {
  const row = await db.prepare('SELECT record FROM signatures WHERE hash = ?').bind(hash).first();
  return row ? JSON.parse(row.record) : null;
}

/** Insert the signature's row if no one has: true for the one report that did. */
export async function claim(db, hash, rec, nowSec) {
  const r = await db
    .prepare('INSERT INTO signatures (hash, record, updated) VALUES (?, ?, ?) ON CONFLICT (hash) DO NOTHING')
    .bind(hash, JSON.stringify(rec), nowSec)
    .run();
  return r.meta.changes === 1;
}

export async function putRecord(db, hash, rec, nowSec) {
  await db
    .prepare(
      'INSERT INTO signatures (hash, record, updated) VALUES (?, ?, ?) ON CONFLICT (hash) DO UPDATE SET record = excluded.record, updated = excluded.updated',
    )
    .bind(hash, JSON.stringify(rec), nowSec)
    .run();
}

export async function dropRecord(db, hash) {
  await db.prepare('DELETE FROM signatures WHERE hash = ?').bind(hash).run();
}

/** One more of today's `what` (new, held, notes), if under `cap`: atomic, so never past it. */
export async function take(db, what, cap, nowSec) {
  if (cap < 1) return false;
  const row = await db
    .prepare(
      'INSERT INTO counters (name, n) VALUES (?, 1) ON CONFLICT (name) DO UPDATE SET n = n + 1 WHERE n < ? RETURNING n',
    )
    .bind(`${what}:${today(nowSec)}`, cap)
    .first();
  return row !== null;
}

export async function seen(db, id) {
  const row = await db.prepare('SELECT result FROM seen WHERE id = ?').bind(id).first();
  return row ? JSON.parse(row.result) : null;
}

export async function remember(db, id, result, nowSec) {
  await db
    .prepare('INSERT INTO seen (id, result, at) VALUES (?, ?, ?) ON CONFLICT (id) DO NOTHING')
    .bind(id, JSON.stringify(result), nowSec)
    .run();
}

export async function hold(db, report, why, nowSec) {
  await db
    .prepare('INSERT INTO held (id, at, why, report) VALUES (?, ?, ?, ?) ON CONFLICT (id) DO NOTHING')
    .bind(report.id, nowSec, why, JSON.stringify({ ...report, note: undefined }))
    .run();
}

export async function keepNote(db, report, issue, nowSec) {
  await db
    .prepare(
      'INSERT INTO notes (id, at, issue, signature, version, note) VALUES (?, ?, ?, ?, ?, ?) ON CONFLICT (id) DO NOTHING',
    )
    .bind(report.id, nowSec, issue, report.signature, report.version, report.note)
    .run();
}

/** Old rows away: replays after 30 days, held reports after 30, notes after 180, counters of days gone by. */
export async function prune(db, nowSec) {
  await db.batch([
    db.prepare('DELETE FROM seen WHERE at < ?').bind(nowSec - 30 * DAY),
    db.prepare('DELETE FROM held WHERE at < ?').bind(nowSec - 30 * DAY),
    db.prepare('DELETE FROM notes WHERE at < ?').bind(nowSec - 180 * DAY),
    db.prepare('DELETE FROM counters WHERE name NOT LIKE ?').bind(`%:${today(nowSec)}`),
  ]);
}
