"""release.yml's publish step makes the release's notes with tools/release/notes.py (within
GitHub's limit), and stops before publishing when it can't.

    python -I -m unittest discover -s tools/release/tests -v
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from test_signing_policy import step_block  # noqa: E402


class PublishNotes(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.block = step_block("Publish release")

    def test_notes_from_notes_py(self):
        self.assertIn("python3 tools/release/notes.py $v --repo", self.block)
        self.assertIn("--before $before --after $after --out $notes", self.block)
        # The section isn't cut out by a regular expression of its own any more.
        self.assertNotIn("[regex]::Match", self.block)

    def test_failure_stops_before_the_release(self):
        made = self.block.index("tools/release/notes.py")
        stop = self.block.index('if ($LASTEXITCODE) { throw "the release notes', made)
        self.assertLess(stop, self.block.index("gh release create", made))
        self.assertEqual(self.block.count("gh release create"), 2)
        for line in self.block.splitlines():
            if "gh release create" in line:
                self.assertIn("--notes-file $notes", line)

    def test_no_section_lets_github_list_the_changes(self):
        self.assertIn('if ("$made" -like "notes: none*")', self.block)
        none = self.block.index('-like "notes: none*"')
        self.assertIn("--generate-notes", self.block[none:self.block.index("} else {", none)])

    def test_no_mac_line(self):
        # Nothing about Macs in the notes (owner, 0.6.0): the add-on's stores come first, then
        # the changes; the .dmg files are only in the list of files.
        self.assertNotIn("$invite", self.block)
        self.assertNotIn("On a Mac", self.block)
        self.assertIn("Set-Content -NoNewline -Encoding utf8 $before $stores", self.block)
        notes = self.block[self.block.index("# Notes:"):self.block.index("gh release create")]
        for word in ("Mac", ".dmg", "-experimental"):
            self.assertNotIn(word, notes)


if __name__ == "__main__":
    unittest.main()
