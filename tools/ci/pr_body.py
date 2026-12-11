#!/usr/bin/env python3
"""A pull request's description and file list against what review kept asking for.

    python3 tools/ci/pr_body.py --event "$GITHUB_EVENT_PATH" --files-from <file>

  * pr-verified: the description has a `Verified:` line (how the change was run for real) and a
    `Not verified:` line (what wasn't: a system, a setup; "nothing left" is an answer).
  * pr-roadmap: a change users see (the app's crates, the browser add-on, the Android app; not
    their tests, examples or docs) moves its item in ROADMAP.md, or the description says why not
    in a line `Roadmap: none (<why>)`.
  * pr-changelog: the same for the changelog: an entry of its own in changes/ (`changes/<branch>.md`,
    tools/release/changelog.py; or a CHANGELOG.md edit, as a release's), or `Changelog: none
    (<why>)`; a warning only (many internal fixes have nothing to tell users).
  * pr-private-path: the description holds no local private path (the patterns of
    lint_rules.py's private-path rule, which reads the same file beside this one).
  * pr-refs: an agent's pull request (its description ends with Claude Code's footer) names
    issues with `Refs #N`, never GitHub's closing words (`Fixes #N`, `Closes #N`, `Resolves #N`
    and their forms), which close the issue at the merge, before the maintainer has checked the
    fix with the reporter; the maintainer closes issues himself after merging, with a note.

A pull request from this repository's own branches fails on the first two; one from a fork is
only warned, with a note (a maintainer finishes its description before merging); a bot's (the
dependency updates) is skipped. CI runs the BASE branch's copy of this file
(.github/workflows/pr-description.yml): a pull request can't loosen the check that judges it.
It reads the event's JSON and the file list only, never the pull request's code.
Standard library only. Tests: tools/ci/tests/test_pr_body.py.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import sys
from dataclasses import dataclass

# lint_rules.py beside this file (CI copies both from the base branch; `python -I` leaves the
# script's own folder off the path).
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from lint_rules import private_paths  # noqa: E402

VERIFIED = re.compile(r"(?mi)^\W*Verified:[ \t]*\S")
NOT_VERIFIED = re.compile(r"(?mi)^\W*Not verified:[ \t]*\S")
NO_ROADMAP = re.compile(r"(?mi)^\W*Roadmap:\s*none\s*\(\s*[^)\s][^)]*\)")
NO_CHANGELOG = re.compile(r"(?mi)^\W*Changelog:\s*none\s*\(\s*[^)\s][^)]*\)")

# The changelog's entries: one file per change directly in changes/ (its README.md isn't one).
FRAGMENT = re.compile(r"^changes/(?!README\.md$)[^/]+\.md$")

# GitHub's closing keywords, then an issue in any of the forms GitHub links: #N, owner/repo#N,
# or the issue's address.
CLOSING = re.compile(
    r"(?i)\b(?:close[sd]?|fix(?:e[sd])?|resolve[sd]?)\b:?[ \t]+"
    r"(?:[\w.-]+/[\w.-]+#\d+|#\d+|https://github\.com/[\w.-]+/[\w.-]+/issues/\d+)")
AGENT_FOOTER = re.compile(r"Generated with \[Claude Code\]")

USER_FACING = re.compile(r"^(?:crates|extension|android)/")
NOT_USER_FACING = re.compile(
    r"(?:^|/)(?:tests?|benches|examples|fixtures)/|(?:^|/)tests\.rs$|_tests?\.rs$|\.md$"
    r"|^crates/labserver/|^extension/_locales/|^android/gradle/|(?:^|/)Cargo\.toml$")


@dataclass(frozen=True)
class Result:
    rule: str
    level: str  # "error", "warning" or "notice"
    message: str


def user_facing(files: list[str]) -> list[str]:
    return [f for f in files if USER_FACING.match(f) and not NOT_USER_FACING.search(f)]


def has_changelog_entry(files: list[str]) -> bool:
    return "CHANGELOG.md" in files or any(FRAGMENT.match(f) for f in files)


def check(event: dict, files: list[str]) -> list[Result]:
    pr = event.get("pull_request") or {}
    body = pr.get("body") or ""
    user = pr.get("user") or {}
    login = user.get("login") or ""
    if user.get("type") == "Bot" or login.endswith("[bot]"):
        return [Result("pr-body", "notice", f"{login}'s pull request: not checked (a bot's)")]
    repo = (event.get("repository") or {}).get("full_name")
    head_repo = ((pr.get("head") or {}).get("repo") or {}).get("full_name")
    fork = head_repo != repo
    strict = "warning" if fork else "error"
    out: list[Result] = []

    missing = [w for w, rx in (("Verified:", VERIFIED), ("Not verified:", NOT_VERIFIED))
               if not rx.search(body)]
    if missing:
        out.append(Result(
            "pr-verified", strict,
            f"the description has no {' and no '.join(f'`{m}`' for m in missing)} line. Why: a "
            "change is merged on evidence, and the description says how it was run for real and "
            "what wasn't checked. Fix: add `Verified: <how: real window, browser e2e, Linux test "
            "machine, tests only>` and `Not verified: <what wasn't>` lines (\"nothing left\" is "
            "an answer)."))

    seen = user_facing(files)
    if seen:
        sample = ", ".join(seen[:3]) + (f" and {len(seen) - 3} more" if len(seen) > 3 else "")
        if "ROADMAP.md" not in files and not NO_ROADMAP.search(body):
            out.append(Result(
                "pr-roadmap", strict,
                f"a change users see ({sample}) leaves ROADMAP.md alone. Why: the roadmap is the "
                "public list of what is done and coming, and every such change moves its item. "
                "Fix: add or move its ROADMAP.md line, or say why not in a description line "
                "`Roadmap: none (<why>)`."))
        if not has_changelog_entry(files) and not NO_CHANGELOG.search(body):
            out.append(Result(
                "pr-changelog", "warning",
                f"a change users see ({sample}) adds no changelog entry. Why: the changelog "
                "tells users what changed in their release. Fix: add a file changes/<branch>.md "
                "with its section's heading and the entry in public-safe words (`python "
                "tools/release/changelog.py new <Section>`; CONTRIBUTING.md), or say why not in "
                "a description line `Changelog: none (<why>)`."))
    private = [(n, kinds) for n, line in enumerate(body.splitlines(), 1)
               if (kinds := private_paths(line))]
    if private:
        where = ", ".join(f"line {n} ({', '.join(k)})" for n, k in private[:5])
        out.append(Result(
            "pr-private-path", strict,
            f"the description holds a local private path: {where}. Why: a pull request is "
            "public, and a path from one computer says how it is set up. Fix: edit the "
            "description to write the path for anyone (%USERPROFILE%, <folder>, a made-up "
            "example user); GitHub keeps the old text in the edit history, so ask a maintainer "
            "if it held anything that must go."))
    if AGENT_FOOTER.search(body):
        closing = [m.group(0) for m in CLOSING.finditer(body)]
        if closing:
            shown = ", ".join(f"`{c}`" for c in closing[:5])
            out.append(Result(
                "pr-refs", strict,
                f"an agent's description uses GitHub's closing words: {shown}. Why: they close "
                "the issue at the merge, before the maintainer has checked the fix with its "
                "reporter. Fix: write `Refs #N` instead; the maintainer closes the issue after "
                "merging, with a note."))
    if fork and any(r.level == "warning" for r in out):
        out.append(Result("pr-body", "notice",
                          "from a fork: these are warnings; a maintainer completes the "
                          "description before merging, or you can edit it now."))
    return out


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--event", default=os.environ.get("GITHUB_EVENT_PATH"),
                    help="the pull_request event's JSON (GITHUB_EVENT_PATH)")
    ap.add_argument("--files-from", required=True, help="the changed files, one per line")
    args = ap.parse_args(argv)
    if not args.event:
        ap.error("--event is required outside GitHub Actions")
    with open(args.event, encoding="utf-8") as f:
        event = json.load(f)
    with open(args.files_from, encoding="utf-8") as f:
        files = [ln.strip() for ln in f if ln.strip()]
    results = check(event, files)
    annotate = os.environ.get("GITHUB_ACTIONS") == "true"
    for r in results:
        print(f"{r.level}: [{r.rule}] {r.message}")
        if annotate:
            print(f"::{r.level} title=PR description: {r.rule}::{r.message}")
    errors = sum(r.level == "error" for r in results)
    print(f"PR description: {len(files)} file(s), {len(user_facing(files))} users see; "
          f"{errors} error(s), {sum(r.level == 'warning' for r in results)} warning(s)")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
