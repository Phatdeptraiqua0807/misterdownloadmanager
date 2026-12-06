# MDM's crash relay

A Cloudflare Worker that files MDM's crash, freeze and internal-error reports on GitHub, for the
users who agreed to send them automatically (#2707). MDM posts a small, structured report here;
the Worker checks it and files it as a GitHub App. **MDM itself holds no token or secret**: only
this Worker can post, with the App's private key kept in its secrets.

```
MDM ──HTTPS POST /v1/report──▶ Worker ──checks──▶ GitHub App ──▶ one issue per signature
                                  └─ the user's optional note ─▶ D1 (private, never on GitHub)
```

## What it does with a report

1. **Checks it** (`src/validate.js`): only the known fields, each with a strict shape and length;
   no free text, URLs, paths, e-mail or IP addresses. Anything else is refused (400).
2. **Checks the stack against the release** (`src/symbols.js`): CI publishes, beside each
   release's symbols, `MisterDownloadManager-<version>-functions-<platform>.json`
   (`tools/installer/symbols.py`). A frame in one of MDM's programs must fall inside one of its
   functions and name one of them; the signature must come from the stack. A version without
   that file is no release: the answer is **held** (202), and nothing of it is kept, not even
   its note, so made-up versions cost no write.
3. **Files it** (`src/issues.js`): one issue per signature, found by a marker in its body.
   - The first report opens `[Automatic Crash Report] …`, `[Automatic Freeze Report] …` or
     `[Automatic Error Report] …`, labelled `bug`, `automatic report`, `crash report` /
     `freeze report` / `error report`, and the platform (`Windows`, `Linux`, `macOS`, `Android`).
   - The body's table (reports, first and last seen, versions, systems, renderers) is updated in
     place by each report.
   - A comment only for a new version, a new system or a different stack.
   - An issue closed as **completed** is reopened, with a comment, when a version newer than the
     fix shows it again. The fix's version is the first release published after the close. Older
     versions, and issues closed as not planned, are only counted.
   - Systems and renderers are shown in the Worker's own words (`Windows 11 (26100) x86_64`,
     `Direct3D 12 on NVIDIA`), never as sent.
4. **Limits**: per sending address (the address is a rate-limit key only, never stored) and per
   signature; a daily cap on new issues (`MAX_NEW_ISSUES_PER_DAY`), past which reports of real
   releases are held for the maintainer (`MAX_HELD_PER_DAY` kept, the rest only answered); notes
   kept only for reports that passed the release check (`MAX_NOTES_PER_DAY`); a report's random
   `id` is remembered for 30 days, so a replay changes nothing. When a signature's first report
   is opening its issue, another report of it gets 503 and comes back later: one issue each.
5. **Storage that fits the free plans**: everything a report writes goes to D1 (two rows for a
   report of a known problem: its signature's and its id's; free tier: 100,000 rows a day); the
   counters are atomic (`INSERT … ON CONFLICT … WHERE n < cap RETURNING`). KV only caches each
   release's function index, written once per release and platform (KV's free tier: 1,000
   writes a day). Old rows are pruned as new issues open: replays and held reports after 30
   days, notes after 180.

Answers: `200 {"status":"filed","issue":N}`, `200 {"status":"duplicate",…}`,
`202 {"status":"held"}`, `400 {"error":…}` (MDM doesn't send it again), `429`/`503` (MDM tries
again later).

## The report (schema 1)

```json
{
  "schema": 1,
  "id": "32 hex digits, random per report",
  "kind": "crash | freeze | panic",
  "signature": "freeze in misterdownloadmanager::winui::combo_edit",
  "mdm": { "version": "0.6.0", "build": "181b4027f" },
  "os": { "name": "Windows | Linux | macOS | Android", "version": "Windows 11 Pro 24H2 (26100)", "arch": "x86_64 | aarch64 | x86 | arm" },
  "renderer": "Direct3D 12 on NVIDIA GeForce RTX 3060",
  "freeze": { "seconds": 9, "verdict": "running | waiting | starved | over | unknown" },
  "frames": [{ "module": "misterdownloadmanager.exe", "offset": 4660, "function": "misterdownloadmanager::winui::combo_edit" }],
  "note": "optional, the user's own words: private"
}
```

More kinds come with a new entry in `KINDS` (`src/validate.js`) and, if they need fields of their
own, a new `schema`.

## Tests

```
npm test                      # node:test, GitHub and the releases faked
npm run dev                   # wrangler dev on 127.0.0.1:8787 (never another address)
```

## Setting it up (once)

### 1. The GitHub App

On GitHub: **Settings → Developer settings → GitHub Apps → New GitHub App** (under the account
that owns the repository).

- Name: `MDM crash reporter` (shown as the issues' author, `mdm-crash-reporter[bot]`).
- Homepage: the repository's address. Webhook: **off** (untick *Active*).
- Repository permissions: **Issues: Read and write**, **Metadata: Read-only**. Nothing else;
  no account permissions, no events.
- *Where can this GitHub App be installed?* **Only on this account.**
- Create it, note its **App ID**, then **Generate a private key** (a `.pem` file downloads).
- **Install App** → only select repositories → `misterdownloadmanager`.

### 2. Labels

```
node scripts/setup-labels.mjs        # with the maintainer's own gh login; existing labels kept
```

### 3. Cloudflare

A Cloudflare API token (**My Profile → API Tokens → Create Token → Custom token**) with:
**Account → Workers Scripts: Edit**, **Account → Workers KV Storage: Edit**, **Account → D1: Edit**,
**Account → Account Settings: Read**, and **Zone → Workers Routes: Edit** and **Zone → DNS: Edit**
for misterdownloadmanager.com (the Custom Domain). The token that deployed the ratings service
already has these, if it was kept. Then, in this folder:

```
npm ci
$env:CLOUDFLARE_API_TOKEN = "<token>"; $env:CLOUDFLARE_ACCOUNT_ID = "<account id>"
npx wrangler d1 create mdm-crash-relay        # put its database_id in wrangler.toml
npx wrangler d1 migrations apply mdm-crash-relay --remote
npx wrangler kv namespace create INDEX       # put its id in wrangler.toml
npx wrangler secret put GITHUB_APP_ID           # pasted when asked
npx wrangler secret put GITHUB_APP_PRIVATE_KEY  # Get-Content <file>.pem -Raw | npx wrangler secret put GITHUB_APP_PRIVATE_KEY
npx wrangler deploy
```

It answers at `https://crash.misterdownloadmanager.com` (a Custom Domain on the site's zone, as
the ratings service; Cloudflare makes its DNS record and certificate), the address MDM sends to
(`crates/crash/src/auto.rs`, `RELAY_URL`; `MDM_CRASH_RELAY_URL` overrides it for tests). Delete
the `.pem` after storing it.

## Reading the notes and held reports

Notes (the users' own words) and held reports never reach GitHub. With the token set as above:

```
npx wrangler d1 execute mdm-crash-relay --remote --command "SELECT datetime(at, 'unixepoch') AS at, issue, signature, version, note FROM notes ORDER BY at DESC LIMIT 50"
npx wrangler d1 execute mdm-crash-relay --remote --command "SELECT datetime(at, 'unixepoch') AS at, why, report FROM held ORDER BY at DESC LIMIT 50"
```

Notes are kept 180 days, held reports 30.
