-- MDM's crash relay (README.md). D1, not KV, for everything written per report: D1's free tier
-- takes far more writes a day, and a counter here is atomic.

-- One row per signature: its issue and the table's numbers (JSON, issues.js).
CREATE TABLE signatures (
  hash TEXT PRIMARY KEY,
  record TEXT NOT NULL,
  updated INTEGER NOT NULL
);

-- Report ids already handled, and what was answered (replays answer the same, change nothing).
CREATE TABLE seen (
  id TEXT PRIMARY KEY,
  result TEXT NOT NULL,
  at INTEGER NOT NULL
);

-- Daily caps: new issues, held reports, notes ("new:2026-12-06").
CREATE TABLE counters (
  name TEXT PRIMARY KEY,
  n INTEGER NOT NULL
);

-- Reports of real releases held back by the daily cap of new issues: never posted.
CREATE TABLE held (
  id TEXT PRIMARY KEY,
  at INTEGER NOT NULL,
  why TEXT NOT NULL,
  report TEXT NOT NULL
);

-- The users' own words: private, never posted (README: "Reading the notes").
CREATE TABLE notes (
  id TEXT PRIMARY KEY,
  at INTEGER NOT NULL,
  issue INTEGER,
  signature TEXT NOT NULL,
  version TEXT NOT NULL,
  note TEXT NOT NULL
);
CREATE INDEX notes_at ON notes (at);
CREATE INDEX seen_at ON seen (at);
