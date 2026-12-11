"""The daily User-Agent list's gate (#2559), with made-up look-ups: no network, no yt-dlp.

    python -I -m unittest discover -s tools/useragents/tests -v
"""

import argparse
import contextlib
import io
import json
import pathlib
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

import gate  # noqa: E402
import update  # noqa: E402

DAY = "2026-12-05"
VIDEOS = [
    {"site": "tiktok", "id": "t1", "url": "https://www.tiktok.com/@tiktok/video/1"},
    {"site": "youtube", "id": "y1", "url": "https://www.youtube.com/watch?v=y1"},
    {"site": "instagram", "id": "i1", "url": "https://www.instagram.com/p/i1/"},
    {"site": "tiktok", "id": "t2", "url": "https://www.tiktok.com/@tiktok/video/2"},
    {"site": "youtube", "id": "y2", "url": "https://www.youtube.com/watch?v=y2"},
    {"site": "instagram", "id": "i2", "url": "https://www.instagram.com/p/i2/"},
]
KEYS = [gate.key_of(v) for v in VIDEOS]


def agent(browser, os_name, since):
    return {"ua": f"Mozilla/5.0 ({os_name}) {browser.replace(' ', '/')}", "browser": browser,
            "os": os_name, "since": since}


CHROME_W = agent("Chrome 160", "Windows", "2026-12-02")
CHROME_M = agent("Chrome 160", "macOS", "2026-12-02")
FIREFOX_W = agent("Firefox 161", "Windows", "2026-11-24")
FIREFOX_M = agent("Firefox 161", "macOS", "2026-11-24")
OLD_CHROME_W = agent("Chrome 159", "Windows", "2026-11-04")
CANDS = [CHROME_W, CHROME_M, FIREFOX_W, FIREFOX_M]
ENVS = ["windows", "macos", "linux", "android"]

OK = {"ok": True, "tries": 1}


def fail(error="ERROR: [TikTok] 1: Video not available, status code 0"):
    return {"ok": False, "tries": 2, "error": error}


def run(cands=CANDS, baseline_fails=None, agent_fails=None):
    """One environment's probe: everything passes, but for the baselines in `baseline_fails`
    ({key: error}) and the look-ups in `agent_fails` ({(ua, key): error})."""
    baseline_fails = baseline_fails or {}
    agent_fails = agent_fails or {}
    videos = {}
    for key in KEYS:
        if key in baseline_fails:
            videos[key] = {"baseline": fail(baseline_fails[key]), "agents": {}}
            continue
        videos[key] = {
            "baseline": OK,
            "agents": {c["ua"]: fail(agent_fails[(c["ua"], key)]) if (c["ua"], key) in agent_fails
                       else OK for c in cands},
        }
    return {"yt_dlp": "2026.11.23", "videos": videos}


def all_ok(**overrides):
    runs = {env: run() for env in ENVS}
    runs.update(overrides)
    return runs


class Gate(unittest.TestCase):
    def judge(self, runs, cands=CANDS, state=None, day=DAY):
        return gate.judge(cands, VIDEOS, runs, ENVS, state or {}, day)

    def uas(self, agents):
        return [a["ua"] for a in agents]

    def test_all_pass_publishes_all_with_their_record(self):
        d = self.judge(all_ok())
        self.assertTrue(d.publish)
        self.assertEqual(self.uas(d.agents), self.uas(CANDS))
        self.assertEqual(d.alerts, [])
        tested = d.agents[0]["tested"]
        self.assertEqual(tested["day"], DAY)
        self.assertEqual(sorted(tested["passed"]), sorted(ENVS))
        self.assertEqual(tested["passed"]["android"], KEYS)

    def test_a_video_whose_baseline_failed_says_nothing(self):
        # On Linux, Instagram's log-in wall refuses yt-dlp's own User-Agent for i1, and Chrome's:
        # i1 is skipped there, not counted against Chrome.
        wall = "ERROR: [Instagram] i1: Requested content is not available, rate-limit reached or login required"
        runs = all_ok(linux=run(baseline_fails={"instagram:i1": wall},
                                agent_fails={(CHROME_W["ua"], "instagram:i1"): wall}))
        d = self.judge(runs)
        self.assertTrue(d.publish)
        self.assertIn(CHROME_W["ua"], self.uas(d.agents))
        self.assertNotIn("instagram:i1", d.agents[0]["tested"]["passed"]["linux"])
        self.assertIn("instagram:i1", d.agents[0]["tested"]["passed"]["windows"])
        self.assertTrue(any("linux: instagram:i1 skipped" in n for n in d.notes))
        self.assertEqual(d.alerts, [])

    def test_a_site_whose_every_baseline_failed_is_skipped_and_said(self):
        runs = all_ok(macos=run(baseline_fails={"instagram:i1": "x", "instagram:i2": "x"}))
        d = self.judge(runs)
        self.assertTrue(d.publish)
        self.assertIn("macos: instagram skipped (its baseline failed on every video)", d.notes)
        self.assertEqual(d.environments["macos"], "tested on 4 of 6 videos")

    def test_a_candidate_failing_where_the_baseline_passed_is_dropped(self):
        runs = all_ok(windows=run(agent_fails={(FIREFOX_M["ua"], "tiktok:t2"): "status code 0"}))
        d = self.judge(runs)
        self.assertTrue(d.publish)
        self.assertEqual(self.uas(d.agents), self.uas([CHROME_W, CHROME_M, FIREFOX_W]))
        self.assertEqual(d.failed[FIREFOX_M["ua"]], [("windows", "tiktok:t2", "status code 0")])

    def test_it_must_pass_in_every_environment(self):
        # Fine on every computer, refused by the phone's flavour only: not published.
        runs = all_ok(android=run(agent_fails={(CHROME_W["ua"], "youtube:y1"): "HTTP Error 403"}))
        d = self.judge(runs)
        self.assertNotIn(CHROME_W["ua"], self.uas(d.agents))
        self.assertEqual(d.failed[CHROME_W["ua"]][0][0], "android")

    def test_a_missing_look_up_is_a_failure(self):
        r = run()
        del r["videos"]["youtube:y2"]["agents"][CHROME_M["ua"]]
        d = self.judge(all_ok(macos=r))
        self.assertNotIn(CHROME_M["ua"], self.uas(d.agents))

    def test_fewer_than_two_keeps_the_list(self):
        fails = {(c["ua"], "tiktok:t1"): "status code 0" for c in CANDS[1:]}
        d = self.judge(all_ok(windows=run(agent_fails=fails)))
        self.assertFalse(d.publish)
        self.assertEqual(d.agents, [])
        self.assertEqual(self.uas(d.passed), [CHROME_W["ua"]])
        self.assertTrue(any("Only 1 User-Agent(s) passed" in a for a in d.alerts))

    def test_two_are_enough(self):
        fails = {(c["ua"], "tiktok:t1"): "status code 0" for c in CANDS[2:]}
        d = self.judge(all_ok(windows=run(agent_fails=fails)))
        self.assertTrue(d.publish)
        self.assertEqual(self.uas(d.agents), self.uas([CHROME_W, CHROME_M]))

    def test_one_environment_without_information_is_said_and_passed_over(self):
        blocked = {k: "ERROR: HTTP Error 429: Too Many Requests" for k in KEYS}
        d = self.judge(all_ok(linux=run(baseline_fails=blocked)))
        self.assertTrue(d.publish)
        self.assertEqual(d.environments["linux"], "no information: every site's baseline failed")
        self.assertNotIn("linux", d.agents[0]["tested"]["passed"])
        self.assertEqual(d.alerts, [])

    def test_two_environments_without_information_keep_the_list(self):
        blocked = {k: "ERROR: HTTP Error 429" for k in KEYS}
        d = self.judge(all_ok(linux=run(baseline_fails=blocked), macos=None))
        self.assertFalse(d.publish)
        self.assertEqual(d.environments["macos"], "no information: no results")
        self.assertTrue(any("2 environments gave no information" in a for a in d.alerts))

    def test_every_site_skipped_everywhere_keeps_the_list(self):
        blocked = {k: "x" for k in KEYS}
        d = self.judge({env: run(baseline_fails=blocked) for env in ENVS})
        self.assertFalse(d.publish)
        self.assertTrue(d.alerts)

    def test_a_newer_release_that_fails_leaves_its_predecessor(self):
        cands = [CHROME_W, CHROME_M, FIREFOX_W, FIREFOX_M, OLD_CHROME_W]
        runs = {env: run(cands) for env in ENVS}
        runs["windows"] = run(cands, agent_fails={(CHROME_W["ua"], "tiktok:t1"): "status code 0"})
        d = self.judge(runs, cands=cands)
        self.assertEqual(self.uas(d.agents),
                         self.uas([CHROME_M, FIREFOX_W, FIREFOX_M, OLD_CHROME_W]))
        # When the newer one passes, the older one isn't published beside it.
        d = self.judge({env: run(cands) for env in ENVS}, cands=cands)
        self.assertEqual(self.uas(d.agents), self.uas(CANDS))
        self.assertIn(OLD_CHROME_W["ua"], self.uas(d.passed))


class Removed(unittest.TestCase):
    GONE = "ERROR: [youtube] y2: Video unavailable. This video has been removed by the uploader"

    def judge(self, runs, state, day):
        return gate.judge(CANDS, VIDEOS, runs, ENVS, state, day)

    def gone_everywhere(self):
        return {env: run(baseline_fails={"youtube:y2": self.GONE}) for env in ENVS}

    def test_two_days_in_a_row_ask_a_human(self):
        d1 = self.judge(self.gone_everywhere(), {}, "2026-12-05")
        self.assertEqual(d1.state["removed"]["youtube:y2"]["days"], 1)
        self.assertEqual(d1.alerts, [])
        self.assertTrue(d1.publish)  # the other videos still tell
        d2 = self.judge(self.gone_everywhere(), d1.state, "2026-12-06")
        self.assertEqual(d2.state["removed"]["youtube:y2"],
                         {"days": 2, "last": "2026-12-06", "since": "2026-12-05"})
        self.assertTrue(any("youtube:y2 looks removed" in a and "videos.json" in a
                            for a in d2.alerts))
        # A second run the same day doesn't count a day more.
        d3 = self.judge(self.gone_everywhere(), d2.state, "2026-12-06")
        self.assertEqual(d3.state["removed"]["youtube:y2"]["days"], 2)

    def test_a_gap_starts_over(self):
        d1 = self.judge(self.gone_everywhere(), {}, "2026-12-01")
        d2 = self.judge(self.gone_everywhere(), d1.state, "2026-12-05")
        self.assertEqual(d2.state["removed"]["youtube:y2"],
                         {"days": 1, "last": "2026-12-05", "since": "2026-12-05"})
        self.assertEqual(d2.alerts, [])

    def test_a_day_it_was_found_ends_the_streak(self):
        d1 = self.judge(self.gone_everywhere(), {}, "2026-12-05")
        d2 = self.judge(all_ok(), d1.state, "2026-12-06")
        self.assertEqual(d2.state["removed"], {})
        d3 = self.judge(self.gone_everywhere(), d2.state, "2026-12-07")
        self.assertEqual(d3.alerts, [])

    def test_found_in_one_environment_is_not_removed(self):
        runs = self.gone_everywhere()
        runs["android"] = run()
        d1 = self.judge(runs, {}, "2026-12-05")
        d2 = self.judge(runs, d1.state, "2026-12-06")
        self.assertEqual(d2.state["removed"], {})
        self.assertEqual(d2.alerts, [])

    def test_what_counts_as_removed(self):
        for gone in [self.GONE, "ERROR: [TikTok] 1: Post has been removed",
                     "ERROR: Video unavailable", "ERROR: HTTP Error 404: Not Found",
                     "ERROR: This video is no longer available because the account has been terminated."]:
            self.assertTrue(gate.is_removed(gone), gone)
        for not_gone in ["ERROR: [TikTok] 1: Video not available, status code 0",
                         "ERROR: [Instagram] i1: Instagram sent an empty media response",
                         "ERROR: Sign in to confirm you're not a bot",
                         "ERROR: HTTP Error 429: Too Many Requests", "", None]:
            self.assertFalse(gate.is_removed(not_gone), not_gone)


class Probe(unittest.TestCase):
    def test_a_failure_is_tried_once_more_after_a_pause(self):
        answers = iter([(False, "status code 0"), (True, "")])
        slept, logged = [], []
        r = update.look_up(["yt-dlp"], "u", None, None, logged.append, slept.append,
                           once=lambda *a: next(answers))
        self.assertEqual(r, {"ok": True, "tries": 2, "first_error": "status code 0"})
        self.assertEqual(slept, [update.RETRY_PAUSE])
        self.assertTrue(any("trying once more" in line for line in logged))
        answers = iter([(False, "first"), (False, "second")])
        r = update.look_up(["yt-dlp"], "u", None, None, logged.append, slept.append,
                           once=lambda *a: next(answers))
        self.assertEqual(r, {"ok": False, "tries": 2, "error": "second"})
        r = update.look_up(["yt-dlp"], "u", None, None, logged.append, slept.append,
                           once=lambda *a: (True, ""))
        self.assertEqual(r, {"ok": True, "tries": 1})

    def test_candidates_skip_what_the_baseline_failed_and_look_ups_are_spaced(self):
        asked, slept = [], []

        def once(program, url, ua, js):
            asked.append((url, ua))
            return (False, "login required") if url.endswith("/p/i1/") else (True, "")

        saved, update.ytdlp_version = update.ytdlp_version, lambda program: "2026.11.23"
        try:
            out = update.probe("windows", [CHROME_W, FIREFOX_W], VIDEOS, ["yt-dlp"], "node",
                               log=lambda s: None, sleep=slept.append, once=once)
        finally:
            update.ytdlp_version = saved
        # 6 baselines (i1 tried twice), then 2 candidates x 5 videos.
        self.assertEqual(len(asked), 7 + 10)
        self.assertFalse(any(ua and url.endswith("/p/i1/") for url, ua in asked))
        self.assertEqual(out["videos"]["instagram:i1"]["agents"], {})
        self.assertEqual(out["videos"]["tiktok:t1"]["agents"][CHROME_W["ua"]], OK)
        # One pause between look-ups, the retry's own pause besides.
        self.assertEqual(slept.count(update.SPACING), 6 + 10 - 1)
        self.assertEqual(slept.count(update.RETRY_PAUSE), 1)
        # Each candidate's look-ups go round the sites in turn.
        chrome = [url for url, ua in asked if ua == CHROME_W["ua"]]
        self.assertEqual(chrome, [v["url"] for v in VIDEOS if v["id"] != "i1"])

    def test_formats_are_the_videos_or_their_first_entrys(self):
        self.assertTrue(update.has_formats({"formats": [{"url": "https://x/1.mp4"}]}))
        self.assertTrue(update.has_formats({"entries": [{"formats": [{"url": "u"}]}]}))
        self.assertFalse(update.has_formats({"formats": []}))
        self.assertFalse(update.has_formats({"formats": [{"format_id": "sb0"}]}))
        self.assertFalse(update.has_formats({"entries": []}))
        self.assertFalse(update.has_formats(None))


class Publish(unittest.TestCase):
    """`update.py gate`: what is written, and when nothing is."""

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.d = pathlib.Path(self.dir.name)
        self.file = self.d / "user-agents.json"
        self.saved = update.FILE, update.VIDEOS
        update.FILE = self.file
        update.VIDEOS = self.d / "videos.json"
        update.VIDEOS.write_text(json.dumps({"videos": VIDEOS}), encoding="utf-8")
        (self.d / "c.json").write_text(json.dumps(CANDS), encoding="utf-8")
        (self.d / "results").mkdir()

    def tearDown(self):
        update.FILE, update.VIDEOS = self.saved
        self.dir.cleanup()

    def gate(self, runs, day=DAY):
        for env, r in runs.items():
            path = self.d / "results" / f"{env}.json"
            if r is None:
                path.unlink(missing_ok=True)
            else:
                path.write_text(json.dumps(r), encoding="utf-8")
        args = argparse.Namespace(
            candidates=self.d / "c.json", results=self.d / "results", expect=",".join(ENVS),
            state=self.d / "state" / "state.json", report=self.d / "report.md",
            alert=self.d / "alert.md", day=day)
        with contextlib.redirect_stdout(io.StringIO()):
            update.run_gate(args)

    def test_written_once_then_left_alone_and_never_broken(self):
        self.file.write_text(json.dumps({"version": 1, "updated": "2026-11-01",
                                         "agents": [{"ua": OLD_CHROME_W["ua"]}]}), encoding="utf-8")
        self.gate(all_ok())
        data = json.loads(self.file.read_text(encoding="utf-8"))
        self.assertEqual([a["ua"] for a in data["agents"]], [c["ua"] for c in CANDS])
        self.assertEqual(data["updated"], DAY)
        self.assertEqual(data["tested"]["environments"], ENVS)
        self.assertEqual(data["agents"][0]["tested"]["passed"]["windows"], KEYS)
        self.assertFalse((self.d / "alert.md").exists())
        self.assertIn("| yt-dlp's own (baseline) |", (self.d / "report.md").read_text(encoding="utf-8"))
        # The next day, the same User-Agents pass: the file is left as it is.
        before = self.file.read_bytes()
        self.gate(all_ok(), day="2026-12-06")
        self.assertEqual(self.file.read_bytes(), before)
        # Too few pass: the file stays, the alert says why.
        fails = {(c["ua"], "tiktok:t1"): "status code 0" for c in CANDS[1:]}
        self.gate(all_ok(windows=run(agent_fails=fails)), day="2026-12-07")
        self.assertEqual(self.file.read_bytes(), before)
        self.assertIn("Only 1 User-Agent(s) passed", (self.d / "alert.md").read_text(encoding="utf-8"))
        # A good day again: no alert left behind.
        self.gate(all_ok(), day="2026-12-08")
        self.assertFalse((self.d / "alert.md").exists())

    def test_the_file_stays_readable_by_older_builds(self):
        self.gate(all_ok())
        data = json.loads(self.file.read_text(encoding="utf-8"))
        # What MDM 0.6's parser needs (crates/tools/src/agents.rs, List and Agent); the rest
        # are fields it ignores (agents::tests::a_list_with_fields_it_doesnt_know_is_read).
        self.assertEqual(data["version"], 1)
        for a in data["agents"]:
            self.assertTrue(a["ua"].startswith("Mozilla/5.0 ("))
            self.assertEqual(set(a) - {"ua", "browser", "os", "since"}, {"tested"})


class TheVideos(unittest.TestCase):
    def test_the_real_list_is_two_per_site_in_turn(self):
        videos = json.loads((HERE.parent / "videos.json").read_text(encoding="utf-8"))["videos"]
        sites = [v["site"] for v in videos]
        self.assertEqual(sorted(sites), sorted(["tiktok", "youtube", "instagram"] * 2))
        self.assertEqual(sites[:3], sites[3:])
        for v in videos:
            self.assertTrue(v["url"].startswith("https://") and v["id"] in v["url"], v)
            self.assertTrue(v["why"], v)
        self.assertEqual(len({gate.key_of(v) for v in videos}), len(videos))


if __name__ == "__main__":
    unittest.main()


TOO_MANY = ("ERROR: [Instagram] i1: Unable to download webpage: HTTP Error 429: Too Many Requests "
            "(caused by <HTTPError 429: Too Many Requests>)")


def limited():
    return {"ok": False, "tries": 2, "error": TOO_MANY, "rate_limited": True}


class RateLimits(unittest.TestCase):
    def judge(self, runs):
        return gate.judge(CANDS, VIDEOS, runs, ENVS, {}, DAY)

    def test_the_6_december_run_publishes(self):
        # https://github.com/anefzaoui/misterdownloadmanager/issues/2656: three candidates got a
        # 429 from Instagram on the macOS runner only, after the baseline (asked first) passed.
        # Each passed the same video on the other systems: not counted.
        mac = run()
        for ua, key in [(CHROME_W["ua"], "instagram:i1"), (CHROME_W["ua"], "instagram:i2"),
                        (CHROME_M["ua"], "instagram:i2"), (FIREFOX_W["ua"], "instagram:i1")]:
            mac["videos"][key]["agents"][ua] = limited()
        d = self.judge(all_ok(macos=mac))
        self.assertTrue(d.publish)
        self.assertEqual(self.uas(d.agents), self.uas(CANDS))
        self.assertEqual(d.failed, {})
        self.assertTrue(any("macos: instagram:i1 as Chrome 160 Windows rate-limited (HTTP 429), "
                            "not counted: it passed in windows, linux, android" in n
                            for n in d.notes))
        # What it passed is what it was proven on: not the rate-limited video on macOS.
        chrome = next(a for a in d.agents if a["ua"] == CHROME_W["ua"])
        self.assertNotIn("instagram:i1", chrome["tested"]["passed"]["macos"])
        self.assertIn("instagram:i1", chrome["tested"]["passed"]["windows"])

    def test_a_429_everywhere_is_a_failure(self):
        # Refused so in every environment: it may be the User-Agent the site refuses.
        runs = {}
        for env in ENVS:
            r = run()
            r["videos"]["instagram:i1"]["agents"][FIREFOX_M["ua"]] = limited()
            runs[env] = r
        d = self.judge(runs)
        self.assertNotIn(FIREFOX_M["ua"], self.uas(d.agents))
        self.assertEqual(d.failed[FIREFOX_M["ua"]][0][1], "instagram:i1")

    def test_any_other_failure_still_drops(self):
        mac = run(agent_fails={(CHROME_W["ua"], "tiktok:t1"): "status code 0"})
        d = self.judge(all_ok(macos=mac))
        self.assertNotIn(CHROME_W["ua"], self.uas(d.agents))

    def uas(self, agents):
        return [a["ua"] for a in agents]


class Proxy(unittest.TestCase):
    PROXY = "http://user-acct42-type-residential-session-{session}:s3cretpass@gw.example:10080"

    def test_a_429_waits_longer_and_is_marked(self):
        slept, logged = [], []
        answers = iter([(False, TOO_MANY), (False, TOO_MANY)])
        r = update.look_up(["yt-dlp"], "u", None, None, logged.append, slept.append,
                           once=lambda *a: next(answers))
        self.assertEqual(slept, [update.RATE_LIMIT_PAUSE])
        self.assertTrue(r["rate_limited"])
        answers = iter([(False, TOO_MANY), (False, "status code 0")])
        r = update.look_up(["yt-dlp"], "u", None, None, logged.append, slept.append,
                           once=lambda *a: next(answers))
        self.assertNotIn("rate_limited", r)

    def test_the_proxys_own_failure_isnt_retried(self):
        slept, asked = [], []

        def once(*a):
            asked.append(a)
            return False, "ERROR: Unable to download webpage: Tunnel connection failed: 402 Payment Required"
        r = update.look_up(["yt-dlp"], "u", None, None, lambda s: None, slept.append,
                           once=once, proxy=self.PROXY)
        self.assertTrue(r["proxy_failed"])
        self.assertEqual((len(asked), slept), (1, []))
        self.assertEqual(asked[0][4], self.PROXY)

    def test_either_passing_is_a_pass_and_the_table_says_which(self):
        ok, bad = {"ok": True, "tries": 1}, {"ok": False, "tries": 2, "error": "x"}
        self.assertEqual(update.mark(update.either(ok, ok)), "pass")
        self.assertEqual(update.mark(update.either(ok, bad)), "pass (direct only)")
        self.assertEqual(update.mark(update.either(bad, ok)), "pass (proxy only)")
        self.assertEqual(update.mark(update.either(bad, bad)), "FAIL")
        self.assertEqual(update.mark(update.either(limited(), limited())), "429")
        self.assertFalse(update.either(limited(), bad).get("rate_limited"))

    def test_probe_asks_both_ways_and_gives_up_on_a_dead_proxy(self):
        asked = []

        def once(program, url, ua, js, proxy=None):
            asked.append(proxy)
            if proxy:
                return False, "ERROR: Tunnel connection failed: 402 Payment Required"
            return True, ""
        saved, update.ytdlp_version = update.ytdlp_version, lambda program: "2026.11.23"
        try:
            out = update.probe("macos", [CHROME_W], VIDEOS, ["yt-dlp"], "node", log=lambda s: None,
                               sleep=lambda s: None, once=once, proxy=self.PROXY)
        finally:
            update.ytdlp_version = saved
        self.assertTrue(out["proxy"])
        self.assertEqual(asked.count(self.PROXY), update.PROXY_GIVE_UP)
        self.assertEqual(asked.count(None), 6 + 6)
        self.assertIn("402", out["proxy_failed"])
        self.assertTrue(out["videos"]["tiktok:t1"]["baseline"]["ok"])
        self.assertNotIn("s3cretpass", json.dumps(out))

    def test_the_proxy_never_shows(self):
        used = self.PROXY.replace("{session}", "ab12cd34")
        for text in [f"ERROR: Unable to connect to proxy {used}",
                     "ERROR: 407 for user-acct42-type-residential-session-ab12cd34 at gw.example",
                     "ERROR: bad password s3cretpass"]:
            out = update.scrub(text, used)
            for secret in ("s3cretpass", "acct42", "gw.example"):
                self.assertNotIn(secret, out)
        self.assertEqual(update.scrub("ERROR: HTTP Error 429", used), "ERROR: HTTP Error 429")
