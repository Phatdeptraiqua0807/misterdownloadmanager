#!/usr/bin/env python3
"""Rebuild data/user-agents.json, the computer browsers' User-Agents a video look-up may ask
with (#2559). Only User-Agents proven to work on real videos are published.

1. `candidates`: the browsers' current User-Agents, from their own release feeds, plus the ones
   the list holds now (an older one stays a candidate, so a new release that fails leaves its
   predecessor in place):
   - Chrome: Google's VersionHistory API, the stable channel's releases serving now, for
     Windows and macOS (https://developer.chrome.com/docs/web-platform/versionhistory/reference);
   - Firefox: Mozilla's product details, its latest release and the day its major version came
     out (https://product-details.mozilla.org/1.0/).
   Each is written the way the browser sends it today: Chrome's reduced one
   (`Chrome/<major>.0.0.0`), Firefox's (`rv:<major>.0 ... Firefox/<major>.0`).
2. `probe`: in one environment (a yt-dlp build MDM ships, on its system), each test video of
   tools/useragents/videos.json is looked up with yt-dlp's own User-Agent (the baseline), then
   as each candidate, the way MDM looks a video up (`-J`, metadata only, never a download). A
   failure is tried once more after a pause. Look-ups are spaced a few seconds apart.
3. `gate`: the probes' results from every environment decide what is published
   (tools/useragents/gate.py says how). The file is rewritten only when the published
   User-Agents change; a run that can't prove at least two writes nothing and says why.

    python tools/useragents/update.py candidates --out c.json
    python tools/useragents/update.py probe --env windows --candidates c.json \\
        --yt-dlp <yt-dlp program> [--python <python>] [--js-runtime node] --out windows.json
    python tools/useragents/update.py gate --candidates c.json --results <folder> \\
        --expect windows,macos,linux,android --state state.json --report report.md --alert alert.md

The file is data only, read by MDM (crates/tools/src/agents.rs, which checks every entry again
and ignores the fields it doesn't know), newest first. The daily workflow
.github/workflows/user-agents.yml runs all three and opens a pull request when it changed.
"""

import argparse
import datetime
import json
import pathlib
import re
import subprocess
import sys
import time
import urllib.request

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import gate  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parents[2]
FILE = ROOT / "data" / "user-agents.json"
VIDEOS = pathlib.Path(__file__).resolve().parent / "videos.json"
SCHEMA = 1

CHROME = (
    "https://versionhistory.googleapis.com/v1/chrome/platforms/{platform}/channels/stable/"
    "versions/all/releases?filter=endtime=none"
)
FIREFOX_VERSIONS = "https://product-details.mozilla.org/1.0/firefox_versions.json"
FIREFOX_MAJORS = "https://product-details.mozilla.org/1.0/firefox_history_major_releases.json"

CHROME_UA = {
    "Windows": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) "
    "Chrome/{major}.0.0.0 Safari/537.36",
    "macOS": "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 "
    "(KHTML, like Gecko) Chrome/{major}.0.0.0 Safari/537.36",
}
FIREFOX_UA = {
    "Windows": "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:{major}.0) Gecko/20100101 "
    "Firefox/{major}.0",
    "macOS": "Mozilla/5.0 (Macintosh; Intel Mac OS X 10.15; rv:{major}.0) Gecko/20100101 "
    "Firefox/{major}.0",
}

# A look-up's limit, and the pauses that keep the test light for the sites.
LOOK_UP_TIMEOUT = 120
SPACING = 5
RETRY_PAUSE = 30


def get_json(url):
    request = urllib.request.Request(url, headers={"User-Agent": "MisterDownloadManager-tools"})
    with urllib.request.urlopen(request, timeout=30) as answer:
        return json.load(answer)


def read_json(path):
    return json.loads(pathlib.Path(path).read_text(encoding="utf-8"))


def write_json(path, data):
    path = pathlib.Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, indent=2, ensure_ascii=True) + "\n", encoding="utf-8", newline="\n")


def major_of(version):
    major = version.split(".")[0]
    if not major.isdigit():
        raise ValueError(f"not a version: {version!r}")
    return int(major)


def chrome(os_name, platform):
    """Chrome's newest stable major serving on `platform`, and the day its first build there
    started serving."""
    releases = get_json(CHROME.format(platform=platform)).get("releases", [])
    serving = [
        (major_of(r["version"]), r["serving"]["startTime"][:10])
        for r in releases
        if r.get("version") and r.get("serving", {}).get("startTime")
    ]
    if not serving:
        raise ValueError(f"no stable Chrome release serving on {platform}")
    major = max(m for m, _ in serving)
    since = min(day for m, day in serving if m == major)
    return {
        "ua": CHROME_UA[os_name].format(major=major),
        "browser": f"Chrome {major}",
        "os": os_name,
        "since": since,
    }


def firefox():
    latest = get_json(FIREFOX_VERSIONS)["LATEST_FIREFOX_VERSION"]
    major = major_of(latest)
    since = get_json(FIREFOX_MAJORS).get(f"{major}.0")
    if not since:
        raise ValueError(f"no release day for Firefox {major}")
    return [
        {
            "ua": FIREFOX_UA[os_name].format(major=major),
            "browser": f"Firefox {major}",
            "os": os_name,
            "since": since,
        }
        for os_name in ("Windows", "macOS")
    ]


def current():
    """The list as it is now (None when there's none or it isn't this format)."""
    try:
        data = read_json(FILE)
    except (OSError, ValueError):
        return None
    return data if data.get("version") == SCHEMA else None


def candidates():
    """The feeds' User-Agents, then the list's own ones the feeds no longer give, in the list's
    order (newest first)."""
    found = [chrome("Windows", "win"), chrome("macOS", "mac")] + firefox()
    seen = {a["ua"] for a in found}
    for a in (current() or {}).get("agents", []):
        if a.get("ua") and a["ua"] not in seen:
            seen.add(a["ua"])
            found.append({k: a[k] for k in ("ua", "browser", "os", "since") if k in a})
    return sorted(found, key=gate.order_key)


# ---- probe -------------------------------------------------------------------------------

ANSI = re.compile(r"\x1b\[[0-9;]*m")


def has_formats(info):
    """Whether yt-dlp's answer holds a playable format (the video's, or its first entry's)."""
    if not isinstance(info, dict):
        return False
    if any(isinstance(f, dict) and f.get("url") for f in info.get("formats") or []):
        return True
    entries = [e for e in info.get("entries") or [] if isinstance(e, dict)]
    return bool(entries) and has_formats(entries[0])


def look_up_once(program, url, ua, js_runtime):
    """One look-up the way MDM makes it (crates/tools/src/resolve.rs, look_up_as): (ok, error)."""
    args = list(program) + [
        "--ignore-config",
        "--no-update",
        "-J",
        "--no-playlist",
        "--flat-playlist",
        "--playlist-items",
        "1:1",
        "--socket-timeout",
        "20",
        # Its messages in UTF-8 on every system, as MDM asks (Windows' console page otherwise).
        "--encoding",
        "utf-8",
    ]
    if js_runtime:
        args += ["--no-js-runtimes", "--js-runtimes", js_runtime]
    if ua:
        args += ["--user-agent", ua]
    args += ["--", url]
    try:
        done = subprocess.run(args, capture_output=True, timeout=LOOK_UP_TIMEOUT)
    except subprocess.TimeoutExpired:
        return False, f"no answer within {LOOK_UP_TIMEOUT} s"
    err = ANSI.sub("", done.stderr.decode("utf-8", "replace"))
    errors = [line.strip() for line in err.splitlines() if line.startswith("ERROR:")]
    if done.returncode == 0:
        try:
            info = json.loads(done.stdout.decode("utf-8", "replace"))
        except ValueError:
            return False, "yt-dlp's answer isn't JSON"
        if has_formats(info):
            return True, ""
        return False, "found, but no format"
    lines = err.strip().splitlines()
    message = errors[-1] if errors else (lines[-1] if lines else f"exit code {done.returncode}")
    # yt-dlp's advice to report the error upstream says nothing about the look-up.
    message = message.split("; please report this issue")[0]
    return False, message[:300]


def look_up(program, url, ua, js_runtime, log, sleep=time.sleep, once=look_up_once):
    """A look-up, tried once more after RETRY_PAUSE when it fails (sites and networks fail now
    and then; this is a measurement, not a test of MDM). Both tries are said in the log."""
    ok, error = once(program, url, ua, js_runtime)
    if ok:
        return {"ok": True, "tries": 1}
    log(f"    failed, trying once more in {RETRY_PAUSE} s: {error}")
    sleep(RETRY_PAUSE)
    ok, error2 = once(program, url, ua, js_runtime)
    if ok:
        log("    passed on the second try")
        return {"ok": True, "tries": 2, "first_error": error}
    log(f"    failed again: {error2}")
    return {"ok": False, "tries": 2, "error": error2 or error}


def ytdlp_version(program):
    try:
        done = subprocess.run(list(program) + ["--ignore-config", "--no-update", "--version"],
                              capture_output=True, timeout=60)
        return done.stdout.decode("utf-8", "replace").strip()
    except (OSError, subprocess.TimeoutExpired):
        return ""


def probe(env, cands, videos, program, js_runtime, log=print, sleep=time.sleep,
          videos_only=False, once=look_up_once):
    """Every video as yt-dlp's own, then as each candidate where that passed."""
    out = {
        "environment": env,
        "day": datetime.date.today().isoformat(),
        "yt_dlp": ytdlp_version(program),
        "videos": {},
    }
    first = True

    def ask(key, url, ua, label):
        nonlocal first
        if not first:
            sleep(SPACING)
        first = False
        log(f"{env}: {key} as {label}")
        return look_up(program, url, ua, js_runtime, log, sleep, once)

    for v in videos:
        key = gate.key_of(v)
        out["videos"][key] = {"baseline": ask(key, v["url"], None, "yt-dlp's own"), "agents": {}}
    if videos_only:
        return out
    # Candidate by candidate, the videos in turn: one site is asked every few look-ups only.
    for cand in cands:
        for v in videos:
            key = gate.key_of(v)
            if not out["videos"][key]["baseline"]["ok"]:
                continue
            label = f"{cand.get('browser', '?')} {cand.get('os', '')}"
            out["videos"][key]["agents"][cand["ua"]] = ask(key, v["url"], cand["ua"], label)
    return out


# ---- gate --------------------------------------------------------------------------------

def mark(result):
    if result is None:
        return "-"
    if result.get("ok"):
        return "pass (2nd try)" if result.get("tries", 1) > 1 else "pass"
    return "FAIL"


def report(decision, cands, videos, runs, expected, day):
    """The run's table and notes, in Markdown (the job's summary, the pull request, the issue)."""
    keys = [gate.key_of(v) for v in videos]
    lines = [f"### User-Agent list, tested {day}", ""]
    for env in expected:
        run = runs.get(env)
        about = f" (yt-dlp {run.get('yt_dlp') or '?'})" if run else ""
        lines += [f"**{env}**: {decision.environments.get(env, '?')}{about}", ""]
        if not run:
            continue
        lines += ["| User-Agent | " + " | ".join(f"`{k}`" for k in keys) + " |",
                  "|---|" + "---|" * len(keys)]
        rows = [("yt-dlp's own (baseline)", None)] + [
            (f"{c.get('browser', '?')} {c.get('os', '')}".strip(), c["ua"]) for c in cands]
        for label, ua in rows:
            cells = []
            for key in keys:
                entry = run.get("videos", {}).get(key) or {}
                if ua is None:
                    cells.append(mark(entry.get("baseline")))
                elif not (entry.get("baseline") or {}).get("ok"):
                    cells.append("skipped")
                else:
                    cells.append(mark(entry.get("agents", {}).get(ua)))
            lines.append(f"| {label} | " + " | ".join(cells) + " |")
        lines.append("")
    if decision.publish:
        lines.append("**Published** (passed every video in every environment that gave information):")
        lines += [f"- {a['browser']} {a['os']}" for a in decision.agents]
        others = [a for a in decision.passed if a not in decision.agents]
        if others:
            lines += ["", "Also passed, not published (a newer one of the same browser passed):"]
            lines += [f"- {a['browser']} {a['os']}" for a in others]
    else:
        lines.append("**Nothing published**: the list was kept as it is.")
    if decision.failed:
        lines += ["", "Dropped:"]
        for ua, failures in decision.failed.items():
            name = next((f"{c.get('browser')} {c.get('os')}" for c in cands if c["ua"] == ua), ua)
            env, key, error = failures[0]
            more = f" (and {len(failures) - 1} more)" if len(failures) > 1 else ""
            lines.append(f"- {name}: {env}, `{key}`: {error}{more}")
    if decision.notes:
        lines += ["", "Skipped (they say nothing about the candidates):"]
        lines += [f"- {n}" for n in decision.notes]
    if decision.alerts:
        lines += ["", "**Needs a look:**"]
        lines += [f"- {a}" for a in decision.alerts]
    return "\n".join(lines) + "\n"


def run_gate(args):
    day = args.day or datetime.date.today().isoformat()
    cands = read_json(args.candidates)
    videos = read_json(VIDEOS)["videos"]
    expected = [e for e in args.expect.split(",") if e]
    runs = {}
    for env in expected:
        try:
            runs[env] = read_json(pathlib.Path(args.results) / f"{env}.json")
        except (OSError, ValueError):
            runs[env] = None
    try:
        state = read_json(args.state)
    except (OSError, ValueError):
        state = {}
    decision = gate.judge(cands, videos, runs, expected, state, day)
    write_json(args.state, decision.state)
    text = report(decision, cands, videos, runs, expected, day)
    pathlib.Path(args.report).write_text(text, encoding="utf-8", newline="\n")
    alert = pathlib.Path(args.alert)
    if decision.alerts:
        alert.write_text(text, encoding="utf-8", newline="\n")
    elif alert.exists():
        alert.unlink()
    print(text)
    if not decision.publish:
        return 0
    old = current()
    old_agents = [a.get("ua") for a in (old or {}).get("agents", [])]
    if old and old_agents == [a["ua"] for a in decision.agents] and all(
            "tested" in a for a in old["agents"]):
        print("user-agents.json: the same User-Agents passed, no change")
        return 0
    yt = sorted({(runs[e] or {}).get("yt_dlp", "") for e in decision.informative} - {""})
    write_json(FILE, {
        "version": SCHEMA,
        "updated": day,
        "tested": {"day": day, "yt_dlp": ", ".join(yt),
                   "environments": list(decision.informative)},
        "agents": decision.agents,
    })
    print("user-agents.json: written")
    return 0


def main():
    # A site's or yt-dlp's message may hold any character; Windows' console page can't print
    # them all, and the run must not end over a log line.
    for stream in (sys.stdout, sys.stderr):
        stream.reconfigure(encoding="utf-8", errors="replace")
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = parser.add_subparsers(dest="command", required=True)

    c = sub.add_parser("candidates", help="the browsers' User-Agents to test")
    c.add_argument("--out", required=True)

    p = sub.add_parser("probe", help="look the test videos up in this environment")
    p.add_argument("--env", required=True, help="the environment's name (windows, android, ...)")
    p.add_argument("--candidates", help="from `candidates` (not needed with --videos-only)")
    p.add_argument("--yt-dlp", dest="ytdlp", required=True, help="the yt-dlp program")
    p.add_argument("--python", help="the Python that runs it (a zipapp, as on Android)")
    p.add_argument("--js-runtime", help="yt-dlp's --js-runtimes value (node, quickjs:<path>)")
    p.add_argument("--videos-only", action="store_true",
                   help="only check that yt-dlp's own User-Agent finds each video")
    p.add_argument("--out")

    g = sub.add_parser("gate", help="decide what is published")
    g.add_argument("--candidates", required=True)
    g.add_argument("--results", required=True, help="a folder of <environment>.json")
    g.add_argument("--expect", required=True, help="the environments, comma-separated")
    g.add_argument("--state", required=True, help="kept from day to day (removed videos)")
    g.add_argument("--report", required=True)
    g.add_argument("--alert", required=True, help="written only when a human must look")
    g.add_argument("--day", help="today (YYYY-MM-DD), for tests")

    args = parser.parse_args()
    if args.command == "candidates":
        found = candidates()
        write_json(args.out, found)
        for a in found:
            print(f"{a['since']}  {a['browser']:<12} {a['os']:<8} {a['ua']}")
        return 0
    if args.command == "probe":
        if not args.videos_only and not args.candidates:
            parser.error("probe needs --candidates (or --videos-only)")
        program = ([args.python, "-I"] if args.python else []) + [args.ytdlp]
        cands = [] if args.videos_only else read_json(args.candidates)
        videos = read_json(VIDEOS)["videos"]
        out = probe(args.env, cands, videos, program, args.js_runtime,
                    log=lambda s: print(s, flush=True), videos_only=args.videos_only)
        if args.out:
            write_json(args.out, out)
        bad = [k for k, v in out["videos"].items() if not v["baseline"]["ok"]]
        print(f"{args.env}: yt-dlp {out['yt_dlp']}; the baseline failed on {len(bad)} video(s) {bad}")
        return 0
    return run_gate(args)


if __name__ == "__main__":
    sys.exit(main())
