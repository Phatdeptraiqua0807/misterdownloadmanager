"""tools/ci/pr_body.py: a pull request's Verified / Not verified lines, ROADMAP.md and a
changelog entry (a file in changes/) for a change users see; strict for the repository's own
branches, warnings for a fork, nothing for a bot.
Run: python3 -m unittest discover -s tools/ci/tests -v
"""

from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools" / "ci"))

import pr_body  # noqa: E402

REPO = "owner/project"
GOOD = "What it does.\n\nVerified: real window, light and dark\nNot verified: macOS\n"
APP = ["crates/app/src/dialogs.rs"]


def event(body: str | None, *, fork: bool = False, login: str = "someone", kind: str = "User") -> dict:
    head = "someone/project" if fork else REPO
    return {"repository": {"full_name": REPO},
            "pull_request": {"body": body, "user": {"login": login, "type": kind},
                             "head": {"repo": {"full_name": head}}}}


def rules(results: list[pr_body.Result]) -> dict[str, str]:
    return {r.rule: r.level for r in results}


class Verified(unittest.TestCase):
    def test_both_lines_pass(self):
        self.assertEqual(pr_body.check(event(GOOD), ["tools/ci/x.py"]), [])

    def test_forms(self):
        for body in ("**Verified:** tests only\n**Not verified:** nothing left",
                     "- Verified: VM\n- Not verified: Windows 7", "verified: x\nnot verified: y"):
            with self.subTest(body=body):
                self.assertEqual(pr_body.check(event(body), []), [])

    def test_missing_or_empty_lines_fail(self):
        for body in (None, "", "Verified: real window", "Not verified: macOS",
                     "Verified:\nNot verified: x", "It was Verified: inline\nNot verified: x"):
            with self.subTest(body=body):
                self.assertEqual(rules(pr_body.check(event(body), [])), {"pr-verified": "error"})


class Roadmap(unittest.TestCase):
    def test_user_facing_change_needs_roadmap_and_warns_for_changelog(self):
        got = rules(pr_body.check(event(GOOD), APP))
        self.assertEqual(got, {"pr-roadmap": "error", "pr-changelog": "warning"})

    def test_both_files_pass(self):
        self.assertEqual(pr_body.check(event(GOOD), APP + ["ROADMAP.md", "CHANGELOG.md"]), [])

    def test_a_changelog_fragment_counts_as_the_changelog(self):
        for entry in ("changes/fix-video-names.md", "changes/Fix_2.x.md"):
            with self.subTest(entry=entry):
                self.assertEqual(pr_body.check(event(GOOD), APP + ["ROADMAP.md", entry]), [])
        # Its README, a file in a folder of it, or another kind of file isn't an entry.
        for other in ("changes/README.md", "changes/sub/x.md", "changes/x.txt", "docs/changes/x.md"):
            with self.subTest(other=other):
                got = rules(pr_body.check(event(GOOD), APP + ["ROADMAP.md", other]))
                self.assertEqual(got, {"pr-changelog": "warning"})

    def test_escape_lines(self):
        body = GOOD + "Roadmap: none (a refactor with nothing to tell)\nChangelog: none (same)\n"
        self.assertEqual(pr_body.check(event(body), APP), [])
        self.assertIn("pr-roadmap", rules(pr_body.check(event(GOOD + "Roadmap: none ()\n"), APP)))

    def test_what_users_see(self):
        self.assertEqual(pr_body.user_facing([
            "crates/app/src/a.rs", "extension/popup/popup.js", "android/app/src/main/x.kt",
            "crates/app/tests/x.rs", "crates/app/src/tests.rs", "crates/engine/src/sparse_tests.rs",
            "crates/labserver/src/main.rs", "crates/app/README.md", "extension/_locales/de/messages.json",
            "crates/app/Cargo.toml", "tools/ci/x.py", "website/index.html", "i18n/de.tsv"]),
            ["crates/app/src/a.rs", "extension/popup/popup.js", "android/app/src/main/x.kt"])


class PrivatePath(unittest.TestCase):
    def test_a_private_path_fails_and_says_where_not_what(self):
        body = GOOD + "Built in C:\\" + "mdm-wt\\task\\target.\n"
        got = pr_body.check(event(body), [])
        self.assertEqual(rules(got), {"pr-private-path": "error"})
        self.assertIn("line 5", got[0].message)
        self.assertNotIn("task", got[0].message)

    def test_fork_is_warned(self):
        body = GOOD + "Log: C:\\Users\\" + "Kimberly\\AppData\\Local\\x.log\n"
        self.assertEqual(rules(pr_body.check(event(body, fork=True), [])),
                         {"pr-private-path": "warning", "pr-body": "notice"})

    def test_examples_pass(self):
        body = GOOD + "Data in %APPDATA%\\misterdownloadmanager, e.g. C:\\Users\\you\\AppData.\n"
        self.assertEqual(pr_body.check(event(body), []), [])


class Who(unittest.TestCase):
    def test_fork_is_warned_with_a_note(self):
        got = rules(pr_body.check(event("", fork=True), APP))
        self.assertEqual(got, {"pr-verified": "warning", "pr-roadmap": "warning",
                               "pr-changelog": "warning", "pr-body": "notice"})

    def test_deleted_fork_counts_as_a_fork(self):
        e = event("")
        e["pull_request"]["head"]["repo"] = None
        self.assertEqual(rules(pr_body.check(e, []))["pr-verified"], "warning")

    def test_bot_is_skipped(self):
        for login, kind in (("dependabot[bot]", "Bot"), ("renovate", "Bot")):
            got = pr_body.check(event("", login=login, kind=kind), APP)
            self.assertEqual([r.level for r in got], ["notice"])


class Refs(unittest.TestCase):
    FOOTER = "\n🤖 Generated with [Claude Code](https://claude.com/claude-code)\n"

    def test_agent_closing_words_fail(self):
        for words in ("Fixes #12", "fixes: #12", "Closes #12", "closed #12", "Resolves #12",
                      "resolved owner/project#12", "Fix #12",
                      "fixes https://github.com/owner/project/issues/12"):
            with self.subTest(words=words):
                body = f"{GOOD}\n{words}\n{self.FOOTER}"
                self.assertEqual(rules(pr_body.check(event(body), [])), {"pr-refs": "error"})

    def test_agent_refs_and_prose_pass(self):
        for words in ("Refs #12", "the bug fixed in #12 came back", "a prefix #12",
                      "fixes the window (#12)", "Fixed: the title bar", "suffixes #12"):
            with self.subTest(words=words):
                body = f"{GOOD}\n{words}\n{self.FOOTER}"
                self.assertEqual(pr_body.check(event(body), []), [])

    def test_a_persons_pull_request_may_close_issues(self):
        self.assertEqual(pr_body.check(event(f"{GOOD}\nFixes #12\n"), []), [])


class Main(unittest.TestCase):
    def test_exit_codes(self):
        with tempfile.TemporaryDirectory() as d:
            ev, files = Path(d, "event.json"), Path(d, "files.txt")
            files.write_text("crates/app/src/a.rs\nROADMAP.md\n", encoding="utf-8")
            ev.write_text(json.dumps(event(GOOD)), encoding="utf-8")
            self.assertEqual(pr_body.main(["--event", str(ev), "--files-from", str(files)]), 0)
            ev.write_text(json.dumps(event("no lines")), encoding="utf-8")
            self.assertEqual(pr_body.main(["--event", str(ev), "--files-from", str(files)]), 1)
            ev.write_text(json.dumps(event("no lines", fork=True)), encoding="utf-8")
            self.assertEqual(pr_body.main(["--event", str(ev), "--files-from", str(files)]), 0)


if __name__ == "__main__":
    unittest.main()
