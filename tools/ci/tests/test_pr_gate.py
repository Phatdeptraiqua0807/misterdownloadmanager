"""tools/ci/pr_gate.py: the description check through GitHub's API, and the draft, label and one
comment on an outside author's pull request without screenshots. GitHub is a fake here: every
`gh api` call is recorded, and nothing leaves the machine.
Run: python3 -m unittest discover -s tools/ci/tests -v
"""

from __future__ import annotations

import io
import json
import subprocess
import sys
import unittest
from contextlib import redirect_stdout
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools" / "ci"))

import pr_body  # noqa: E402
import pr_gate  # noqa: E402

REPO = "anefzaoui/misterdownloadmanager"
GOOD = "What it does.\n\nVerified: real window\nNot verified: macOS\n"
SHOT = "![after](https://github.com/user-attachments/assets/1234-abcd)"
LOOPHOLE = GOOD + "No screenshots: the window's only change is the status text.\n"
VISIBLE = [["crates/app/src/dialogs.rs", "modified", None], ["ROADMAP.md", "modified", None],
           ["changes/x.md", "added", None]]


def pull(body=LOOPHOLE, *, login="someone", association="CONTRIBUTOR", draft=False, labels=(),
         fork=True, state="open", kind="User"):
    return {"number": 7, "node_id": "PR_node", "state": state, "draft": draft, "body": body,
            "author_association": association, "user": {"login": login, "type": kind},
            "labels": [{"name": n} for n in labels], "head": {
                "sha": "abc123", "repo": {"full_name": "someone/misterdownloadmanager" if fork else REPO}}}


class FakeGh:
    """Answers `gh api` like GitHub would, from a pull request, its files and its comments."""

    def __init__(self, pr, files=VISIBLE, comments=(), fragments=None, label_exists=True,
                 fail=()):
        self.pr, self.files, self.comments = pr, files, list(comments)
        self.fragments = fragments or {"changes/x.md": "### Fixed\n\n- A crash.\n"}
        self.label_exists, self.fail = label_exists, set(fail)
        self.calls: list[tuple[str, str, dict | None]] = []

    def __call__(self, cmd, input=None, **_):
        assert cmd[:3] == ["gh", "api", "-X"], cmd
        method, path = cmd[3], cmd[4]
        data = json.loads(input) if input else None
        self.calls.append((method, path, data))

        def answer(out="", code=0, err=""):
            return subprocess.CompletedProcess(cmd, code, out, err)
        if (method, path.split("?")[0]) in self.fail:
            return answer(code=1, err="gh: Resource not accessible by integration (HTTP 403)")
        if method == "GET" and path == f"repos/{REPO}/pulls/7":
            return answer(json.dumps(self.pr))
        if method == "GET" and path.startswith(f"repos/{REPO}/pulls/7/files"):
            return answer("".join(json.dumps(f) + "\n" for f in self.files))
        if method == "GET" and path.startswith(f"repos/{REPO}/contents/"):
            name = path.split("/contents/", 1)[1].split("?")[0]
            assert path.endswith("?ref=abc123"), path
            return answer(self.fragments.get(name, ""))
        if method == "GET" and path.startswith(f"repos/{REPO}/issues/7/comments"):
            return answer("".join(json.dumps(c) + "\n" for c in self.comments))
        if method == "GET" and path == f"repos/{REPO}/labels/{pr_gate.LABEL}":
            return answer("{}") if self.label_exists else answer(code=1, err="gh: Not Found (HTTP 404)")
        if method == "POST" and path == "graphql":
            return answer(json.dumps({"data": {"convertPullRequestToDraft": {"pullRequest": {"isDraft": True}}}}))
        if method in ("POST", "PATCH", "DELETE"):
            return answer("{}")
        raise AssertionError(f"unexpected call {method} {path}")

    def writes(self):
        return [(m, p) for m, p, _ in self.calls if m != "GET"]

    def sent(self, method, path_end):
        return [d for m, p, d in self.calls if m == method and p.endswith(path_end)]


def run(fake, *extra, apply=True):
    args = ["--pr", "7", "--repo", REPO, *extra] + (["--apply"] if apply else [])
    original = pr_gate.subprocess.run
    pr_gate.subprocess.run = fake
    out = io.StringIO()
    try:
        with redirect_stdout(out):
            code = pr_gate.main(args)
    finally:
        pr_gate.subprocess.run = original
    return code, out.getvalue()


class OutsideAuthor(unittest.TestCase):
    def test_missing_screenshots_comment_label_draft(self):
        fake = FakeGh(pull(), label_exists=False)
        code, out = run(fake)
        self.assertEqual(code, 1)
        self.assertIn("error: [pr-screenshots]", out)
        self.assertIn("`pr-screenshots` is required and fails", out)
        self.assertEqual(fake.writes(), [
            ("POST", f"repos/{REPO}/issues/7/comments"),
            ("POST", f"repos/{REPO}/labels"),
            ("POST", f"repos/{REPO}/issues/7/labels"),
            ("POST", "graphql")])
        body = fake.sent("POST", "issues/7/comments")[0]["body"]
        for words in (pr_gate.MARKER, "`crates/app/src/dialogs.rs` (a window of the app)",
                      "changed status text is a visible change", "**Before** (main)",
                      "**Light and dark**", "`de`", "`ar`", "whole window", "is not merged",
                      "isn't aligned with the project's requirements", "rebuilt by the maintainers (with credit)",
                      "tools/ci/pr_body.py --body-file"):
            self.assertIn(words, body)
        self.assertEqual(fake.sent("POST", "issues/7/labels")[0], {"labels": ["needs-screenshots"]})
        self.assertEqual(fake.sent("POST", "graphql")[0]["variables"], {"id": "PR_node"})

    def test_second_run_updates_the_comment_once_and_adds_nothing_twice(self):
        first = FakeGh(pull())
        run(first)
        body = first.sent("POST", "issues/7/comments")[0]["body"]
        mine = {"id": 55, "login": "github-actions[bot]", "body": body}
        # Same failure, already drafted and labelled: nothing is written.
        again = FakeGh(pull(draft=True, labels=["needs-screenshots"]), comments=[mine])
        self.assertEqual(run(again)[0], 1)
        self.assertEqual(again.writes(), [])
        # A different failure (more files): the same comment is edited, never a second one.
        more = VISIBLE + [["website/index.html", "modified", None]]
        changed = FakeGh(pull(draft=True, labels=["needs-screenshots"]), files=more, comments=[mine])
        run(changed)
        self.assertEqual(changed.writes(), [("PATCH", f"repos/{REPO}/issues/comments/55")])
        self.assertIn("desktop and phone width", changed.sent("PATCH", "comments/55")[0]["body"])

    def test_someone_elses_comment_with_the_marker_is_never_edited(self):
        planted = {"id": 9, "login": "someone", "body": pr_gate.MARKER + " hi"}
        fake = FakeGh(pull(draft=True, labels=["needs-screenshots"]), comments=[planted])
        run(fake)
        self.assertEqual(fake.writes(), [("POST", f"repos/{REPO}/issues/7/comments")])

    def test_passing_removes_the_label_and_leaves_the_draft(self):
        mine = {"id": 55, "login": "github-actions[bot]", "body": pr_gate.MARKER + " old"}
        fake = FakeGh(pull(GOOD + SHOT, draft=True, labels=["needs-screenshots"]), comments=[mine])
        code, _ = run(fake)
        self.assertEqual(code, 0)
        self.assertEqual(fake.writes(), [("DELETE", f"repos/{REPO}/issues/7/labels/needs-screenshots"),
                                         ("PATCH", f"repos/{REPO}/issues/comments/55")])
        self.assertIn("thank you", fake.sent("PATCH", "comments/55")[0]["body"])

    def test_passing_without_history_writes_nothing(self):
        fake = FakeGh(pull(GOOD + SHOT))
        self.assertEqual(run(fake)[0], 0)
        self.assertEqual(fake.writes(), [])

    def test_a_good_reason_passes(self):
        fake = FakeGh(pull(GOOD + "Screenshots: none (the change is in a log line only)\n"))
        self.assertEqual(run(fake)[0], 0)
        self.assertEqual(fake.writes(), [])

    def test_feature_without_issue_is_named_in_the_comment(self):
        fake = FakeGh(pull(), fragments={"changes/x.md": "### Added\n\n- A new thing.\n"})
        code, out = run(fake)
        self.assertEqual(code, 1)
        self.assertIn("`pr-screenshots` and `pr-feature-issue` are required and fail", out)
        body = fake.sent("POST", "issues/7/comments")[0]["body"]
        self.assertIn("without the issue where its design was agreed", body)
        self.assertIn("**every step**", body)

    def test_other_failures_alone_change_nothing(self):
        # A fork's pr-verified is a warning; without pr-screenshots failing nothing is written.
        fake = FakeGh(pull("no lines"), files=[["tools/ci/x.py", "modified", None]])
        self.assertEqual(run(fake)[0], 0)
        self.assertEqual(fake.writes(), [])

    def test_a_failed_write_is_a_warning_and_the_rest_still_happen(self):
        fake = FakeGh(pull(), fail={("POST", f"repos/{REPO}/issues/7/comments")})
        code, out = run(fake)
        self.assertEqual(code, 1)  # pr_body.py's verdict, not the write's
        self.assertIn("::warning title=PR description: comment::", out)
        self.assertIn(("POST", "graphql"), fake.writes())

    def test_closed_pull_request_is_left_alone(self):
        fake = FakeGh(pull(state="closed"))
        run(fake)
        self.assertEqual(fake.writes(), [])


class Internal(unittest.TestCase):
    def test_maintainer_agents_bots_and_collaborators_are_never_touched(self):
        for login, kind, association in (
                ("anefzaoui", "User", "OWNER"), ("mdm-fixer[bot]", "Bot", "NONE"),
                ("mdm-reviewer[bot]", "Bot", "NONE"), ("mdm-triager[bot]", "Bot", "NONE"),
                ("app/mdm-fixer", "Bot", "NONE"), ("dependabot[bot]", "Bot", "NONE"),
                ("someone", "User", "COLLABORATOR"), ("someone", "User", "MEMBER")):
            with self.subTest(login=login, association=association):
                fake = FakeGh(pull(login=login, kind=kind, association=association, fork=False))
                run(fake)
                self.assertEqual(fake.writes(), [])

    def test_own_agents_still_fail_the_check(self):
        fake = FakeGh(pull(login="mdm-fixer[bot]", kind="Bot", association="NONE", fork=False))
        code, out = run(fake)
        self.assertEqual(code, 1)
        self.assertIn("error: [pr-screenshots]", out)

    def test_outside_author(self):
        self.assertTrue(pr_gate.outside_author(pull()))
        self.assertTrue(pr_gate.outside_author(pull(association="FIRST_TIME_CONTRIBUTOR")))
        self.assertFalse(pr_gate.outside_author(pull(login="renovate[bot]", kind="Bot")))


class DryRun(unittest.TestCase):
    def test_dry_run_writes_nothing_and_prints_the_comment(self):
        fake = FakeGh(pull(), label_exists=False)
        code, out = run(fake, apply=False)
        self.assertEqual(code, 1)
        self.assertEqual(fake.writes(), [])
        self.assertIn("dry run: would POST repos/anefzaoui/misterdownloadmanager/issues/7/comments", out)
        self.assertIn(pr_gate.MARKER, out)

    def test_treat_as_outside_is_for_dry_runs_only(self):
        fake = FakeGh(pull(login="anefzaoui", association="OWNER", fork=False))
        code, out = run(fake, "--treat-as-outside", apply=False)
        self.assertIn("dry run: would POST", out)
        with self.assertRaises(SystemExit):
            run(fake, "--treat-as-outside", apply=True)


class Files(unittest.TestCase):
    def test_renames_list_both_paths_like_git_no_renames(self):
        got = pr_gate.changed_paths([["a/new.rs", "renamed", "a/old.rs"], ["b.rs", "removed", None]])
        self.assertEqual(got, ["a/old.rs", "a/new.rs", "b.rs"])

    def test_entry_paths_are_quoted_and_read_at_the_head(self):
        calls = []

        def fake(cmd, **_):
            calls.append(cmd)
            return subprocess.CompletedProcess(cmd, 0, "x" * (pr_gate.FRAGMENT_LIMIT + 10), "")
        gh = pr_gate.GitHub(REPO, False, run=fake)
        self.assertEqual(len(gh.text("changes/a b?#.md", "abc")), pr_gate.FRAGMENT_LIMIT)
        self.assertIn(f"repos/{REPO}/contents/changes/a%20b%3F%23.md?ref=abc", calls[0])
        self.assertIn("Accept: application/vnd.github.raw", calls[0])

    def test_kinds(self):
        self.assertEqual(pr_gate.kind("i18n/en.tsv"), "the interface's text")
        self.assertEqual(pr_gate.kind("extension/popup.html"), "the browser add-on's popup or options page")
        self.assertEqual(pr_gate.kind("website/index.html"), "a page of the website")
        self.assertEqual(pr_gate.kind("android/app/src/main/res/layout/x.xml"), "a screen of the Android app")
        self.assertEqual(pr_gate.kind("crates/app/src/x.rs"), "a window of the app")
        for f in ("i18n/en.tsv", "extension/popup.html", "website/index.html",
                  "android/app/src/main/res/layout/x.xml", "crates/app/src/x.rs"):
            self.assertEqual(pr_body.visible([f]), [f])


if __name__ == "__main__":
    unittest.main()
