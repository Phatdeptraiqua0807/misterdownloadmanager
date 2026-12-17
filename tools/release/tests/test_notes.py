"""tools/release/notes.py (a release's notes within GitHub's limit) and the Thanks to section
tools/contributors.py adds to them.

    python -I -m unittest discover -s tools/release/tests -v
"""

from __future__ import annotations

import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
sys.path.insert(0, str(HERE.parent))
sys.path.insert(0, str(ROOT / "tools"))
import contributors  # noqa: E402
import notes  # noqa: E402

REPO = "anefzaoui/misterdownloadmanager"


def changelog(entries: int, extra: str = "") -> str:
    added = "\n".join(f"- **Feature {i}** ([#{i}](https://github.com/{REPO}/issues/{i})): what it does, "
                      f"at length. {'More words. ' * 20}See [the docs](docs/f{i}.md)." for i in range(entries))
    fixed = "\n".join(f"- A plain fix number {i}, said in one sentence. Then the details,\n"
                      f"  wrapped onto a second line ([#{i}](https://example.com/{i})).\n"
                      f"  - a sub-item {i}" for i in range(entries))
    return (f"# Changelog\n\n## [Unreleased]\n\nThese changes come in the next version.\n\n"
            f"## [0.6.0] - 2026-12-13\n\nA big release: everything.\n\n{extra}"
            f"### Added\n\n{added}\n\n### Fixed\n\n{fixed}\n\n"
            f"## [0.5.2] - 2026-11-09\n\nOlder.\n\n### Fixed\n\n- Old fix\n")


HIGHLIGHTS = "### Highlights\n\n- **One**: the first ([help](docs/one.md)).\n- **Two**: the second.\n\n"


class Notes(unittest.TestCase):
    def test_small_section_whole_with_absolute_links(self):
        text, how = notes.build(changelog(3), "0.6.0", REPO, "v0.6.0", "BEFORE\n\n", "\n\nAFTER")
        self.assertEqual(how, "full")
        self.assertTrue(text.startswith("BEFORE\n\nA big release: everything."))
        self.assertTrue(text.endswith("AFTER"))
        self.assertIn(f"(https://github.com/{REPO}/blob/v0.6.0/docs/f0.md)", text)
        self.assertNotIn("](docs/", text)
        self.assertIn(f"(https://github.com/{REPO}/issues/0)", text)
        self.assertNotIn("Old fix", text)
        self.assertNotIn("<details>", text)

    def test_large_section_folded(self):
        log = changelog(400, HIGHLIGHTS)
        self.assertGreater(len(notes.section(log, "0.6.0")), 200_000)
        text, how = notes.build(log, "0.6.0", REPO, "v0.6.0", "BEFORE\n\n", "\n\nAFTER")
        self.assertEqual(how, "folded")
        self.assertLessEqual(len(text), notes.LIMIT)
        # The opening and the highlights stay as written, links made absolute, before the fold.
        self.assertTrue(text.startswith("BEFORE\n\nA big release: everything.\n\n### Highlights\n\n- **One**"))
        self.assertIn(f"[help](https://github.com/{REPO}/blob/v0.6.0/docs/one.md)", text)
        self.assertLess(text.index("### Highlights"), text.index("<details><summary>All 800 changes</summary>"))
        # One line per entry, grouped, inside the one fold.
        fold = text[text.index("<details>"):text.index("</details>")]
        self.assertEqual(text.count("<details>"), 1)
        self.assertIn("\n### Added\n\n- Feature 0\n- Feature 1\n", fold)
        self.assertIn("\n### Fixed\n\n- A plain fix number 0, said in one sentence\n", fold)
        self.assertEqual(sum(1 for line in fold.splitlines() if line.startswith("- ")), 800)
        self.assertNotIn("sub-item", fold)
        self.assertNotIn("More words", fold)
        # The fold is closed before the links to the full text, and the after-text is last.
        self.assertIn("</details>\n\nEvery change in full: [What's new in 0.6.0]"
                      "(https://misterdownloadmanager.com/news.html#v0.6.0) on the website, or "
                      f"[CHANGELOG.md](https://github.com/{REPO}/blob/v0.6.0/CHANGELOG.md#060---2026-12-13).", text)
        self.assertTrue(text.endswith("\n\nAFTER"))

    def test_too_large_even_folded_fails(self):
        with self.assertRaises(ValueError) as e:
            notes.build(changelog(400, HIGHLIGHTS), "0.6.0", REPO, "v0.6.0", after="x" * 100_000)
        self.assertIn("over the limit", str(e.exception))

    def test_limit_is_under_githubs(self):
        self.assertLess(notes.LIMIT, notes.GITHUB_LIMIT)

    def test_no_section(self):
        text, how = notes.build(changelog(1), "0.7.0", REPO, "v0.7.0", "BEFORE\n\n", "\n\nAFTER")
        self.assertEqual((text, how), ("BEFORE\n\nAFTER", "none"))

    def test_one_line(self):
        self.assertEqual(notes.one_line("**Mirrors for a download** ([#1](x)): the rest."), "Mirrors for a download")
        self.assertEqual(notes.one_line("**Windows 7 SP1 (experimental):** a build"), "Windows 7 SP1 (experimental)")
        self.assertEqual(notes.one_line("A [fix](x) for `x` ([#2](y), [#3](z)). More."), "A fix for x")

    def test_anchor(self):
        self.assertEqual(notes.heading_anchor(changelog(1), "0.6.0"), "060---2026-12-13")

    def test_command(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            (tmp / "CHANGELOG.md").write_text(changelog(400, HIGHLIGHTS), "utf-8")
            (tmp / "before.md").write_text("﻿BEFORE\n\n", "utf-8")
            (tmp / "after.md").write_text("", "utf-8")
            cmd = [sys.executable, "-I", str(HERE.parent / "notes.py"), "0.6.0", "--repo", REPO, "--tag", "v0.6.0",
                   "--changelog", str(tmp / "CHANGELOG.md"), "--before", str(tmp / "before.md"),
                   "--after", str(tmp / "after.md"), "--out", str(tmp / "notes.md")]
            p = subprocess.run(cmd, capture_output=True, text=True)
            self.assertEqual(p.returncode, 0, p.stderr)
            self.assertRegex(p.stdout, r"^notes: folded, \d+ characters")
            self.assertTrue((tmp / "notes.md").read_text("utf-8").startswith("BEFORE\n\nA big release"))
            p = subprocess.run(cmd[:-2] + ["--limit", "1000", "--out", str(tmp / "notes.md")], capture_output=True, text=True)
            self.assertEqual(p.returncode, 1)

    def test_this_changelogs_releases_fit(self):
        """Every release in CHANGELOG.md makes notes under the limit with room left for the store
        links, the Mac invitation and a names-only Thanks to of 1,000 people (0.6.0 thanked 972)."""
        log = (ROOT / "CHANGELOG.md").read_text("utf-8")
        people = [{"login": f"person-{i:04d}", "avatar": "", "profile": ""} for i in range(1000)]
        after = "\n\n" + contributors.thanks_markdown(people, "v0.0.0")
        before = "s" * 1_000
        versions = re.findall(r"(?m)^## \[(\d+\.\d+\.\d+)\]", log)
        self.assertTrue(versions)
        for v in versions:
            with self.subTest(v):
                text, how = notes.build(log, v, REPO, f"v{v}", before, after)
                self.assertLessEqual(len(text), notes.LIMIT)


class Thanks(unittest.TestCase):
    def people(self, n):
        return [{"login": f"user{i}", "avatar": f"https://avatars.githubusercontent.com/u/{i}?v=4",
                 "profile": f"https://github.com/user{i}"} for i in range(n)]

    def test_faces_up_to_the_cap(self):
        text = contributors.thanks_markdown(self.people(contributors.MAX_FACES), "v0.6.0")
        self.assertEqual(text.count("<img "), contributors.MAX_FACES)
        self.assertIn("@user0, @user1", text)

    def test_names_only_past_the_cap(self):
        n = contributors.MAX_FACES + 1
        text = contributors.thanks_markdown(self.people(n), "v0.6.0")
        self.assertNotIn("<img", text)
        self.assertIn(f"all {n:,} of them", text)
        self.assertIn("(https://misterdownloadmanager.com/news.html#v0.6.0)", text)
        self.assertEqual(text.count("@user"), n)

    def test_972_people_fit(self):
        text = contributors.thanks_markdown(self.people(972), "v0.6.0")
        self.assertLess(len(text), 15_000)

    def test_nobody(self):
        self.assertEqual(contributors.thanks_markdown([], "v0.6.0"), "")


if __name__ == "__main__":
    unittest.main()
