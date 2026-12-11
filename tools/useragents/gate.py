"""The daily User-Agent list's gate (#2559): which candidates are published, from look-ups made
in each environment MDM ships (tools/useragents/update.py probe), and when a human must look.

Data only in, data only out; no network, no clock (the day is given), so the tests
(tools/useragents/tests) drive it with made-up look-ups.

The rules:

- In each environment, every video is first looked up with yt-dlp's own User-Agent (the
  baseline). A video whose baseline failed says nothing there that day: the site may refuse the
  runner's data-centre address, ask for a log-in, or the video may be gone. It isn't counted
  against any candidate.
- An environment with no video left (every site's baseline failed, or no results at all) gives
  no information. Two or more such environments: the list stays as it is.
- A candidate passes when, in every environment that gave information, it passed every video
  that environment's baseline passed (a failure was already retried once by the probe).
- Except a rate limit: a look-up the site refused with HTTP 429 both times (the runner's shared
  address asked too often; the baseline, asked first, often still passes) isn't counted against
  a candidate that passed the same video in another environment that day. A candidate refused
  so everywhere it was asked still fails: then it may be the User-Agent the site refuses.
- With a proxy (update.py), a look-up passed when it passed directly or through the proxy.
- Per browser and system, the newest candidate that passed is published. Fewer than
  MIN_AGENTS published: the list stays as it is.
- A video whose baseline says it was removed, in no environment found, two days in a row: a
  human replaces it (tools/useragents/videos.json).
"""

import datetime
import re

MIN_AGENTS = 2
REMOVED_DAYS = 2

# yt-dlp's messages for a video that is gone. TikTok's "Video not available, status code 0" is
# the refusal an identity causes (#2557), never a removal.
REMOVED = re.compile(
    r"video (?:is |has been )?(?:unavailable|removed|deleted)"
    r"|(?:post|video|media) (?:has been |was )?(?:removed|deleted)"
    r"|no longer available|this video is private|does not exist|HTTP Error 404"
    r"|account (?:has been )?(?:terminated|suspended|banned)",
    re.IGNORECASE,
)
IDENTITY_REFUSAL = re.compile(r"status code 0\b", re.IGNORECASE)

BROWSERS = ("Chrome", "Firefox")
SYSTEMS = ("Windows", "macOS")


def is_removed(error):
    """Whether yt-dlp's error says the video itself is gone."""
    return bool(error) and bool(REMOVED.search(error)) and not IDENTITY_REFUSAL.search(error)


def key_of(video):
    return f"{video['site']}:{video['id']}"


def family(agent):
    return (agent.get("browser", "").split(" ")[0], agent.get("os", ""))


def order_key(agent):
    """Newest first; on the same day Chrome (the most used), then Windows."""
    browser, system = family(agent)
    day = datetime.date.fromisoformat(agent["since"]).toordinal() if agent.get("since") else 0
    return (
        -day,
        BROWSERS.index(browser) if browser in BROWSERS else len(BROWSERS),
        SYSTEMS.index(system) if system in SYSTEMS else len(SYSTEMS),
        agent["ua"],
    )


def pick(passed):
    """Per browser and system, the newest that passed, in the list's order."""
    chosen = {}
    for agent in sorted(passed, key=order_key):
        chosen.setdefault(family(agent), agent)
    return sorted(chosen.values(), key=order_key)


class Decision:
    def __init__(self):
        self.publish = False  # write the list (the published agents below)
        self.agents = []  # the agents to publish, each with its "tested" record
        self.passed = []  # every candidate that passed (before pick)
        self.failed = {}  # ua -> [(environment, video key, error)]
        self.environments = {}  # environment -> "tested on N videos" | "no information: ..."
        self.informative = {}  # environment -> [video keys its baseline passed]
        self.notes = []  # what the run skipped, in words
        self.alerts = []  # why a human must look (opens or updates the issue)
        self.state = {}  # kept for the next day (removed-video streaks)


def judge(candidates, videos, runs, expected, state, day, min_agents=MIN_AGENTS):
    """The day's decision.

    candidates: [{ua, browser, os, since}], the list's candidates.
    videos: [{site, id, url, ...}], the test videos (tools/useragents/videos.json).
    runs: {environment: probe result or None}; a probe result is
        {"videos": {key: {"baseline": {"ok", "error"}, "agents": {ua: {"ok", "error"}}}}}.
    expected: the environments that should have run.
    state: what the previous day kept ({"removed": {key: {"days", "last", "since"}}}).
    day: today, "YYYY-MM-DD".
    """
    d = Decision()
    keys = [key_of(v) for v in videos]
    sites = sorted({v["site"] for v in videos})
    removed_today = set()
    seen_ok = set()
    no_info = []

    for env in expected:
        run = runs.get(env)
        if not run:
            no_info.append(env)
            d.environments[env] = "no information: no results"
            d.notes.append(f"{env}: no results (the look-ups didn't run or didn't finish)")
            continue
        ok = []
        for key in keys:
            base = (run.get("videos", {}).get(key) or {}).get("baseline")
            if base and base.get("ok"):
                ok.append(key)
                seen_ok.add(key)
                continue
            error = (base or {}).get("error") or "not looked up"
            d.notes.append(f"{env}: {key} skipped, yt-dlp's own User-Agent failed too: {error}")
            if base and is_removed(error):
                removed_today.add(key)
        for site in sites:
            if not any(k.startswith(site + ":") for k in ok):
                d.notes.append(f"{env}: {site} skipped (its baseline failed on every video)")
        if ok:
            d.informative[env] = ok
            d.environments[env] = f"tested on {len(ok)} of {len(keys)} videos"
        else:
            no_info.append(env)
            d.environments[env] = "no information: every site's baseline failed"

    # Removed videos: found removed today and found working nowhere, day after day.
    removed_today -= seen_ok
    yesterday = (datetime.date.fromisoformat(day) - datetime.timedelta(days=1)).isoformat()
    before = (state or {}).get("removed", {})
    d.state = {"day": day, "removed": {}}
    for key in sorted(removed_today):
        prev = before.get(key)
        if prev and prev.get("last") == day:
            days = prev.get("days", 1)
        elif prev and prev.get("last") == yesterday:
            days = prev.get("days", 1) + 1
        else:
            days = 1
        since = (prev or {}).get("since") or day if days > 1 else day
        d.state["removed"][key] = {"days": days, "last": day, "since": since}
        if days >= REMOVED_DAYS:
            d.alerts.append(
                f"The test video {key} looks removed (yt-dlp's own User-Agent says so, "
                f"{days} days in a row since {since}): replace it in tools/useragents/videos.json."
            )

    if len(no_info) >= 2:
        d.alerts.append(
            f"{len(no_info)} environments gave no information ({', '.join(no_info)}): "
            "the list was kept as it is."
        )
        return d
    if not d.informative:
        d.alerts.append("No environment gave information: the list was kept as it is.")
        return d

    def result_of(env, key, ua):
        return ((runs[env]["videos"].get(key) or {}).get("agents") or {}).get(ua)

    for cand in candidates:
        failures, limited = [], []
        passed = {env: [] for env in d.informative}
        for env, ok_keys in d.informative.items():
            for key in ok_keys:
                result = result_of(env, key, cand["ua"])
                if result and result.get("ok"):
                    passed[env].append(key)
                elif result and result.get("rate_limited"):
                    limited.append((env, key, result.get("error") or "HTTP Error 429"))
                else:
                    failures.append((env, key, (result or {}).get("error") or "not looked up"))
        name = f"{cand.get('browser', '?')} {cand.get('os', '')}".strip()
        for env, key, error in limited:
            elsewhere = [e for e in d.informative if key in passed[e]]
            if elsewhere:
                d.notes.append(f"{env}: {key} as {name} rate-limited (HTTP 429), not counted: "
                               f"it passed in {', '.join(elsewhere)}")
            else:
                failures.append((env, key, error))
        if failures:
            d.failed[cand["ua"]] = failures
            continue
        agent = {k: cand[k] for k in ("ua", "browser", "os", "since") if k in cand}
        agent["tested"] = {"day": day, "passed": passed}
        d.passed.append(agent)

    d.agents = pick(d.passed)
    if len(d.agents) < min_agents:
        d.alerts.append(
            f"Only {len(d.agents)} User-Agent(s) passed every environment (at least "
            f"{min_agents} are needed): the list was kept as it is."
        )
        d.agents = []
        return d
    d.publish = True
    return d
