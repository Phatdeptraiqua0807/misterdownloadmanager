#!/usr/bin/env python3
"""The pull request description check, run at once on every pull request (forks too), and what
it does about an outside author's missing screenshots.

    python3 -I tools/ci/pr_gate.py --event "$GITHUB_EVENT_PATH" --apply   # the workflow
    python3 tools/ci/pr_gate.py --pr <N>                                  # a dry run, by hand

.github/workflows/pr-description.yml runs it on `pull_request_target`, from the BASE branch's
checkout: nothing of the pull request runs. It reads the pull request through GitHub's API as
data: its description, its file list (`pulls/N/files`) and the text of the changelog entries it
adds (`changes/*.md`, for pr-feature-issue), then judges them with tools/ci/pr_body.py, exactly
as for a branch of this repository. It exits 1 when pr_body.py finds an error, so the check is
red on a fork's pull request right away, without waiting for a maintainer to approve its runs.

When pr-screenshots fails on an outside author's pull request (not the maintainer, MDM's own
agents, the dependency bots or the repository's members and collaborators), it:

  * posts ONE comment (marked with a hidden line, updated on later runs, never repeated) that
    lists the changed files people see and exactly what to capture;
  * adds the label `needs-screenshots` (created when missing);
  * turns the pull request into a draft.

When the check passes again, the label comes off and the comment says so; whether it is ready
for review stays the author's call. Without `--apply` nothing is written: each write is printed.
Standard library and the `gh` command only. Tests: tools/ci/tests/test_pr_gate.py.
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import urllib.parse

# pr_body.py (and its lint_rules.py) beside this file; `python -I` leaves this folder off the path.
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import pr_body  # noqa: E402

LABEL = "needs-screenshots"
LABEL_COLOR = "d93f0b"
LABEL_DESCRIPTION = "Changes what people see; its description needs screenshots before review"
MARKER = "<!-- mdm:pr-screenshots -->"
# The workflow's own token posts as this account; only its comments are ever edited.
COMMENTER = "github-actions[bot]"
# Never drafted or labelled: the maintainer, MDM's own agents and the dependency bots (any other
# bot is skipped by pr_body.py already), and whoever GitHub says belongs to the repository.
INTERNAL = {"anefzaoui", "dependabot[bot]", "mdm-fixer[bot]", "mdm-reviewer[bot]",
            "mdm-triager[bot]"}
TRUSTED_ASSOCIATIONS = {"OWNER", "MEMBER", "COLLABORATOR"}
# A changelog entry longer than this is read only this far (an entry is a few lines).
FRAGMENT_LIMIT = 64 * 1024
# GitHub's pulls/N/files lists at most this many.
FILES_LIMIT = 3000
SHOWN_FILES = 15

DRAFT_MUTATION = ("mutation($id: ID!) { convertPullRequestToDraft(input: {pullRequestId: $id}) "
                  "{ pullRequest { isDraft } } }")


class ApiError(Exception):
    pass


class GitHub:
    """`gh api` for one repository. GETs always run; writes only with `apply`, else printed."""

    def __init__(self, repo: str, apply: bool, run=None):
        self.repo, self.apply, self.run = repo, apply, run or subprocess.run
        self.writes: list[str] = []

    def request(self, method: str, path: str, data: dict | None = None, *,
                paginate: bool = False, jq: str | None = None, raw: bool = False) -> str:
        if method != "GET":
            self.writes.append(f"{method} {path}")
            if not self.apply:
                print(f"dry run: would {method} {path}")
                return ""
        cmd = ["gh", "api", "-X", method, path]
        if paginate:
            cmd.append("--paginate")
        if jq:
            cmd += ["--jq", jq]
        if raw:
            cmd += ["-H", "Accept: application/vnd.github.raw"]
        if data is not None:
            cmd += ["--input", "-"]
        r = self.run(cmd, input=None if data is None else json.dumps(data),
                     capture_output=True, text=True, encoding="utf-8")
        if r.returncode:
            raise ApiError(f"{method} {path}: {(r.stderr or r.stdout or '').strip()[:300]}")
        return r.stdout

    def lines(self, path: str, jq: str) -> list:
        out = self.request("GET", path, paginate=True, jq=jq)
        return [json.loads(ln) for ln in out.splitlines() if ln.strip()]

    # Reads.
    def pull(self, number: int) -> dict:
        return json.loads(self.request("GET", f"repos/{self.repo}/pulls/{number}"))

    def files(self, number: int) -> list[list]:
        """[filename, status, previous filename or None] for each changed file."""
        return self.lines(f"repos/{self.repo}/pulls/{number}/files?per_page=100",
                          ".[] | [.filename, .status, .previous_filename] | tojson")

    def text(self, path: str, ref: str) -> str:
        quoted = urllib.parse.quote(path, safe="/")
        ref = urllib.parse.quote(ref, safe="")
        return self.request("GET", f"repos/{self.repo}/contents/{quoted}?ref={ref}",
                            raw=True)[:FRAGMENT_LIMIT]

    def comments(self, number: int) -> list[dict]:
        return self.lines(f"repos/{self.repo}/issues/{number}/comments?per_page=100",
                          ".[] | {id, login: .user.login, body} | tojson")

    def has_label(self) -> bool:
        try:
            self.request("GET", f"repos/{self.repo}/labels/{LABEL}")
            return True
        except ApiError as e:
            if "404" in str(e) or "Not Found" in str(e):
                return False
            raise

    # Writes.
    def create_label(self) -> None:
        self.request("POST", f"repos/{self.repo}/labels",
                     {"name": LABEL, "color": LABEL_COLOR, "description": LABEL_DESCRIPTION})

    def add_label(self, number: int) -> None:
        self.request("POST", f"repos/{self.repo}/issues/{number}/labels", {"labels": [LABEL]})

    def remove_label(self, number: int) -> None:
        self.request("DELETE", f"repos/{self.repo}/issues/{number}/labels/{LABEL}")

    def comment(self, number: int, body: str) -> None:
        self.request("POST", f"repos/{self.repo}/issues/{number}/comments", {"body": body})

    def edit_comment(self, comment_id: int, body: str) -> None:
        self.request("PATCH", f"repos/{self.repo}/issues/comments/{comment_id}", {"body": body})

    def draft(self, node_id: str) -> None:
        out = self.request("POST", "graphql",
                           {"query": DRAFT_MUTATION, "variables": {"id": node_id}})
        if out and json.loads(out).get("errors"):
            raise ApiError(f"convertPullRequestToDraft: {json.loads(out)['errors']}")


def outside_author(pr: dict) -> bool:
    """Whether the pull request's author is from outside: never the maintainer, MDM's own agents
    (`mdm-*[bot]`, `app/mdm-*`), a bot, or a member or collaborator of the repository."""
    user = pr.get("user") or {}
    login = (user.get("login") or "").lower()
    if login in INTERNAL or login.startswith("app/mdm-"):
        return False
    if login.startswith("mdm-") and login.endswith("[bot]"):
        return False
    if user.get("type") == "Bot" or login.endswith("[bot]"):
        return False
    return (pr.get("author_association") or "") not in TRUSTED_ASSOCIATIONS


def changed_paths(files: list[list]) -> list[str]:
    """The file list as `git diff --name-only --no-renames` gives it: a rename is its old and its
    new path."""
    out: list[str] = []
    for name, status, previous in files:
        if status == "renamed" and previous:
            out.append(previous)
        out.append(name)
    return out


# What each kind of visible file is, for the comment.
def kind(path: str) -> str:
    if path == "i18n/en.tsv":
        return "the interface's text"
    if pr_body.EXTENSION_PAGES.match(path):
        return "the browser add-on's popup or options page"
    if pr_body.WEBSITE_PAGES.match(path):
        return "a page of the website"
    if pr_body.ANDROID_SCREENS.match(path):
        return "a screen of the Android app"
    return "a window of the app"


def screenshots_comment(repo: str, shown: list[str], feature: bool,
                        issue_missing: list[str]) -> str:
    """The one comment on an outside author's pull request whose screenshots are missing."""
    base = f"https://github.com/{repo}/blob/main"
    # A file name is the contributor's text: no backtick may end the code span it sits in.
    listed = [f"- `{f.replace('`', '')}` ({kind(f)})" for f in shown[:SHOWN_FILES]]
    if len(shown) > SHOWN_FILES:
        listed.append(f"- and {len(shown) - SHOWN_FILES} more")
    kinds = {kind(f) for f in shown}
    capture = [
        "- **Every window, page or screen these files change, and every state of it** the change "
        "touches: a new message, a new state, a changed label or a changed status text is a "
        "visible change too, and needs its picture.",
        "- **Before** (main) **and after** (this branch), named so it's clear which is which.",
        "- **Light and dark** theme.",
        "- **German** (`de`, long words) **and Arabic** (`ar`, right to left).",
    ]
    if kinds & {"a window of the app", "the interface's text"}:
        capture.append("- **The whole window** at 1x (100 % scale), not a crop of the part that "
                       "changed; a close-up may come after it.")
    if "a page of the website" in kinds:
        capture.append("- The website at **desktop and phone width**.")
    if feature:
        capture.append("- A new feature: **every step**, from where it starts (the menu, the "
                       "button) to its result.")
    parts = [
        MARKER,
        "**Screenshots needed.** This pull request changes what people see, and its description "
        "shows no screenshots yet, so it isn't aligned with the project's requirements: "
        "before/after screenshots of every visible change. A pull request that doesn't meet "
        "these requirements is not merged; it is a draft until they are there. At best, it gets "
        "this note; otherwise it is ignored; at worst it is closed, and anything "
        "useful in it may be rebuilt by the maintainers (with credit).",
        "",
        "Changed on screen:",
        *listed,
        "",
        "What to capture:",
        *capture,
        "",
        f"How: [tools/shots/README.md]({base}/tools/shots/README.md) takes them off-screen with "
        f"your own build; [CONTRIBUTING.md]({base}/CONTRIBUTING.md#screenshots) says what to show. "
        "Then edit the description and drop the images into it. Only a change with nothing at "
        "all on screen may say `Screenshots: none (<why>)` instead.",
    ]
    if issue_missing:
        parts += [
            "",
            f"Also: this pull request adds a new feature ({', '.join('`' + f.replace('`', '') + '`' for f in issue_missing)}, "
            "under `### Added`) without the issue where its design was agreed. Link it as a full "
            f"address, `https://github.com/{repo}/issues/<N>`, in the entry or in the description.",
        ]
    parts += [
        "",
        "To check a description the way CI does before you post it: `python "
        "tools/ci/pr_body.py --body-file <description.md>` in your branch. This check runs again on "
        "every edit; when it passes, the label comes off and you can mark the pull request ready "
        "for review.",
    ]
    return "\n".join(parts) + "\n"


def passed_comment() -> str:
    return (f"{MARKER}\n**Screenshots: thank you, they are there now** (or the description says "
            "why there's nothing to see). The `needs-screenshots` label is off; mark the pull "
            "request ready for review when it's done.\n")


def gate(gh: GitHub, pr: dict, files: list[str], results: list[pr_body.Result], read,
         outside: bool) -> None:
    """Draft, label and comment on an outside author's pull request without its screenshots;
    take the label off when they are there. Each failed write is a warning, not the check's
    result (that is pr_body.py's)."""
    number = pr["number"]
    if not outside:
        print(f"{(pr.get('user') or {}).get('login')}: not an outside author, nothing to do")
        return
    if pr.get("state") != "open":
        print(f"pull request #{number} is {pr.get('state')}: nothing to do")
        return
    failing = {r.rule for r in results if r.level == "error"}
    labels = {(lb or {}).get("name") for lb in pr.get("labels") or []}
    ours = [c for c in gh.comments(number) if c.get("login") == COMMENTER
            and MARKER in (c.get("body") or "")]

    def attempt(what: str, step) -> None:
        try:
            step()
            print(f"{'done' if gh.apply else 'dry run'}: {what}")
        except ApiError as e:
            print(f"::warning title=PR description: {what}::{e}")

    if "pr-screenshots" in failing:
        shown = pr_body.visible(files)
        feature = any(pr_body.FRAGMENT.match(f) and pr_body.ADDED.search(read(f)) for f in files)
        missing_issue = []
        if "pr-feature-issue" in failing:
            missing_issue = [f for f in files if pr_body.FRAGMENT.match(f)
                             and pr_body.ADDED.search(read(f))
                             and not pr_body.ISSUE_LINK.search(read(f))]
        body = screenshots_comment(gh.repo, shown, feature, missing_issue)
        if not gh.apply:
            print("the comment:\n" + body)
        if not ours:
            attempt("comment", lambda: gh.comment(number, body))
        elif ours[0].get("body") != body:
            attempt("comment updated", lambda: gh.edit_comment(ours[0]["id"], body))
        if LABEL not in labels:
            def label() -> None:
                if not gh.has_label():
                    gh.create_label()
                gh.add_label(number)
            attempt(f"label {LABEL}", label)
        if not pr.get("draft"):
            attempt("draft", lambda: gh.draft(pr["node_id"]))
        return
    if LABEL in labels:
        attempt(f"label {LABEL} removed", lambda: gh.remove_label(number))
    if ours and ours[0].get("body") != passed_comment():
        attempt("comment updated (passed)", lambda: gh.edit_comment(ours[0]["id"], passed_comment()))


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--event", default=os.environ.get("GITHUB_EVENT_PATH"),
                    help="the pull_request_target event's JSON (GITHUB_EVENT_PATH)")
    ap.add_argument("--pr", type=int, help="the pull request's number (by hand, instead of an event)")
    ap.add_argument("--repo", default=None, help=f"owner/name (default: the event's, or {pr_body.THIS_REPO})")
    ap.add_argument("--apply", action="store_true", help="write (comment, label, draft); else print")
    ap.add_argument("--treat-as-outside", action="store_true",
                    help="dry runs by hand: judge the author as an outside one")
    args = ap.parse_args(argv)
    if args.treat_as_outside and args.apply:
        ap.error("--treat-as-outside is for dry runs only")
    number, repo = args.pr, args.repo
    if number is None:
        if not args.event:
            ap.error("--event or --pr is required")
        with open(args.event, encoding="utf-8") as f:
            event = json.load(f)
        number = (event.get("pull_request") or {}).get("number")
        repo = repo or (event.get("repository") or {}).get("full_name")
    repo = repo or pr_body.THIS_REPO
    gh = GitHub(repo, args.apply)
    # The pull request as it is now (a later edit may have come since the event).
    pr = gh.pull(number)
    listed = gh.files(number)
    if len(listed) >= FILES_LIMIT:
        print(f"::warning title=PR description::GitHub lists only the first {FILES_LIMIT} files")
    files = changed_paths(listed)
    head = (pr.get("head") or {}).get("sha") or ""
    fragments: dict[str, str] = {}
    for name, status, _ in listed:
        if pr_body.FRAGMENT.match(name) and status != "removed":
            try:
                fragments[name] = gh.text(name, head)
            except ApiError as e:
                print(f"::warning title=PR description::{name} unreadable: {e}")

    def read(path: str) -> str:
        return fragments.get(path, "")

    event = {"repository": {"full_name": repo}, "pull_request": pr}
    results = pr_body.check(event, files, read)
    code = pr_body.report(results, files)
    gate(gh, pr, files, results, read, args.treat_as_outside or outside_author(pr))
    return code


if __name__ == "__main__":
    sys.exit(main())
