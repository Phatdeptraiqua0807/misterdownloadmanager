"""The browser add-on's store steps in release.yml: a version already on addons.mozilla.org (sent
by hand before the tag, or by an earlier run) is done; any other failure fails the release.

    python -I -m unittest discover -s tools/release/tests -v
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parent))
import amo_result  # noqa: E402
from test_signing_policy import step_block  # noqa: E402

# web-ext 10's failure when AMO refuses the version (submit-addon.js: the message, the status, and
# the server's JSON answer), and AMO's other refusals.
DUPLICATE = """Applying config file: ./package.json
Validating add-on [.........................]
Validation results: https://addons.mozilla.org/api/v5/addons/upload/abc/
Submission failed (2): Bad Request
{
  "version": [
    "Version 0.6.0 already exists."
  ]
}
"""
OTHERS = {
    "another version": DUPLICATE.replace("0.6.0", "0.6.1"),
    "a longer version": DUPLICATE.replace("0.6.0 already", "0.6.0.1 already"),
    "a deleted version": DUPLICATE.replace("already exists.", "was uploaded before and deleted."),
    "an ID taken": 'Submission failed (1): Bad Request\n{"guid": ["Duplicate add-on ID found."]}\n'
                   "An add-on with this ID already exists.",
    "validation": 'Validation failed:\n{"errors": 1, "messages": [{"message": "Invalid manifest"}]}',
    "the network": "Submission failed (2): 503.",
    "nothing": "",
}


class AmoResult(unittest.TestCase):
    def test_this_version_already_there(self):
        self.assertTrue(amo_result.already_there("0.6.0", DUPLICATE))
        self.assertTrue(amo_result.already_there("0.6.0", DUPLICATE.replace("\n", "\r\n")))

    def test_anything_else_fails(self):
        for name, log in OTHERS.items():
            with self.subTest(name):
                self.assertFalse(amo_result.already_there("0.6.0", log))
        self.assertFalse(amo_result.already_there("", DUPLICATE))
        # A dot in the version is a dot, not any character.
        self.assertFalse(amo_result.already_there("0.6.0", DUPLICATE.replace("0.6.0", "0x6x0")))

    def run_command(self, version: str, log: str) -> int:
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "amo-sign.log"
            # pwsh's Set-Content -Encoding utf8 writes a byte order mark.
            path.write_text("﻿" + log, "utf-8")
            return subprocess.run([sys.executable, "-I", str(HERE.parent / "amo_result.py"), version, str(path)],
                                  capture_output=True, text=True).returncode

    def test_command(self):
        self.assertEqual(self.run_command("0.6.0", DUPLICATE), 0)
        for name, log in OTHERS.items():
            with self.subTest(name):
                self.assertEqual(self.run_command("0.6.0", log), 1)


class Workflow(unittest.TestCase):
    def test_amo_step_asks_amo_result_and_fails_otherwise(self):
        block = step_block("Send the Firefox add-on to addons.mozilla.org")
        self.assertIn("python3 tools/release/amo_result.py (python3 tools/release/version.py get) $file", block)
        self.assertNotIn('-match "already exists"', block)
        self.assertNotIn("continue-on-error", block)
        self.assertIn("exit 1", block)

    def test_chrome_web_store_never_fails_the_release(self):
        # A version the store has (sent by hand before the tag) or one still in review is refused
        # there; the release goes on and the zip is kept as an artifact.
        self.assertIn("continue-on-error: true", step_block("Send the extension to the Chrome Web Store"))


if __name__ == "__main__":
    unittest.main()
