#!/usr/bin/env python3
"""A GitHub release's notes, from its section of CHANGELOG.md, within GitHub's size limit.

    python3 tools/release/notes.py <X.Y.Z> --repo <owner/name> --tag <vX.Y.Z> --out <notes.md>
                                   [--before <file>] [--after <file>] [--limit N]

release.yml's `publish` writes the release's notes with it: `--before` (the browser add-on's
store links), the version's section of CHANGELOG.md
(`## [X.Y.Z]` up to the next `## `), then `--after` (Thanks to). Links into the repository
(`docs/x.md`) point at the tagged files, as the release's page would resolve them elsewhere.

GitHub refuses a release whose notes pass 125,000 characters ("body is too long (maximum is
125000 characters)", HTTP 422). Notes that would pass `--limit` (110,000 by default, a margin
under it) are folded: the section's opening (its summary and `### Highlights`, everything above
its first Added / Changed / ... heading) stays as written, and every entry becomes one line, its
bold title or else its first sentence, inside one `<details>` fold per release, grouped under
its heading, followed by links to the full text (the website's news page, and CHANGELOG.md at
the tag). Notes still over the limit are an error: nothing is cut silently.

Prints one line: `notes: full|folded|none, <N> characters`; `none` is a version without a
section (release.yml then lets GitHub list the changes). Standard library only.
Tests: tools/release/tests/test_notes.py.
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
GITHUB_LIMIT = 125_000
LIMIT = 110_000
SITE = "https://misterdownloadmanager.com"
SECTIONS = ("Added", "Changed", "Deprecated", "Removed", "Fixed", "Security")
SECTION_HEADING = re.compile(rf"^### ({'|'.join(SECTIONS)})\s*$")


def section(changelog: str, version: str) -> str:
    """The version's section without its `## ` line, trimmed; "" when there is none."""
    text = changelog.replace("\r\n", "\n")
    m = re.search(rf"(?ms)^## \[{re.escape(version)}\][^\n]*\n(.*?)(?=^## |\Z)", text)
    return m.group(1).strip() if m else ""


def absolute_links(text: str, repo: str, tag: str) -> str:
    """`[x](docs/a.md)` → `[x](https://github.com/<repo>/blob/<tag>/docs/a.md)`; addresses with
    a scheme and `#anchors` stay."""
    return re.sub(r"\]\((?![a-z]+:|#)([^)\s]+)\)", rf"](https://github.com/{repo}/blob/{tag}/\1)", text)


def entries(body: str) -> tuple[str, list[tuple[str, list[str]]]]:
    """The section's opening (above its first Added/Changed/... heading), and each such
    heading with its top-level entries (`- ` lines, their wrapped lines joined)."""
    lines = body.split("\n")
    start = next((i for i, line in enumerate(lines) if SECTION_HEADING.match(line)), len(lines))
    groups: list[tuple[str, list[str]]] = []
    for line in lines[start:]:
        m = SECTION_HEADING.match(line)
        if m:
            groups.append((m.group(1), []))
        elif line.startswith("- "):
            groups[-1][1].append(line[2:].strip())
        elif line.startswith((" ", "\t")) and line.strip() and groups and groups[-1][1]:
            groups[-1][1][-1] += " " + line.strip()
    return "\n".join(lines[:start]).strip(), groups


def plain(text: str) -> str:
    """Markdown to plain words: links to their text, issue references dropped, no emphasis."""
    text = re.sub(r"\[([^\]]+)\]\([^)]*\)", r"\1", text)
    text = re.sub(r"\s*\((?:#\d+|[^()]*#\d+[^()]*)\)", "", text)
    text = re.sub(r"[*_`]", "", text)
    return re.sub(r"\s+", " ", text).strip()


def one_line(entry: str) -> str:
    """An entry in one line: its bold title, or else its first sentence (as
    tools/android/release-meta.mjs's entryTitle does for Play)."""
    bold = re.match(r"\*\*(.+?)\*\*", entry)
    if bold:
        title = plain(bold.group(1))
    else:
        title = re.split(r"(?<=[.!?])\s", plain(entry), maxsplit=1)[0]
    return title.rstrip(":. ").strip()


def folded(body: str, version: str, repo: str, tag: str, date_anchor: str) -> str:
    opening, groups = entries(body)
    count = sum(len(items) for _, items in groups)
    parts = [opening] if opening else []
    fold = [f"<details><summary>All {count:,} changes</summary>", ""]
    for heading, items in groups:
        if items:
            fold += [f"### {heading}", ""] + [f"- {one_line(e)}" for e in items] + [""]
    fold.append("</details>")
    parts.append("\n".join(fold))
    news = f"{SITE}/news.html#v{version}"
    log = f"https://github.com/{repo}/blob/{tag}/CHANGELOG.md#{date_anchor}"
    parts.append(f"Every change in full: [What's new in {version}]({news}) on the website, "
                 f"or [CHANGELOG.md]({log}).")
    return "\n\n".join(parts)


def heading_anchor(changelog: str, version: str) -> str:
    """GitHub's anchor for the version's `## ` heading (`## [0.6.0] - 2026-12-13` →
    `060---2026-12-13`)."""
    m = re.search(rf"(?m)^## (\[{re.escape(version)}\][^\n]*)$", changelog.replace("\r\n", "\n"))
    title = m.group(1).strip().lower() if m else ""
    return re.sub(r"[^\w\- ]", "", title).replace(" ", "-")


def build(changelog: str, version: str, repo: str, tag: str, before: str = "", after: str = "",
          limit: int = LIMIT) -> tuple[str, str]:
    """The notes and how they were made: full, folded or none (no section)."""
    body = section(changelog, version)
    if not body:
        return before + after.strip(), "none"
    body = absolute_links(body, repo, tag)
    full = before + body + after
    if len(full) <= limit:
        return full, "full"
    notes = before + folded(body, version, repo, tag, heading_anchor(changelog, version)) + after
    if len(notes) > limit:
        raise ValueError(f"the notes are {len(notes):,} characters even folded, over the limit of "
                         f"{limit:,} (GitHub's: {GITHUB_LIMIT:,}): shorten the highlights or the "
                         "entries' titles, or the Thanks to")
    return notes, "folded"


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("version")
    ap.add_argument("--repo", required=True)
    ap.add_argument("--tag", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--before", help="a file whose text comes first")
    ap.add_argument("--after", help="a file whose text comes last")
    ap.add_argument("--limit", type=int, default=LIMIT)
    ap.add_argument("--changelog", default=str(ROOT / "CHANGELOG.md"))
    a = ap.parse_args(argv)
    read = lambda p: Path(p).read_text("utf-8-sig") if p else ""  # noqa: E731
    try:
        notes, how = build(read(a.changelog), a.version, a.repo, a.tag, read(a.before), read(a.after), a.limit)
    except ValueError as e:
        print(f"error: {e}", file=sys.stderr)
        return 1
    Path(a.out).write_text(notes, "utf-8", newline="\n")
    print(f"notes: {how}, {len(notes)} characters")
    return 0


if __name__ == "__main__":
    sys.exit(main())
