#!/usr/bin/env python3
"""tools/win7/nightly.py against small channel manifests (no network).

    python -I tools/win7/test_nightly.py
"""

import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import nightly  # noqa: E402


def manifest(date="2026-12-06", src=True, rustc=True):
    return f'''manifest-version = "2"
date = "{date}"
[pkg.rust-src.target."*"]
available = {"true" if src else "false"}
[pkg.rustc.target.x86_64-pc-windows-msvc]
available = {"true" if rustc else "false"}
'''


class Newest(unittest.TestCase):
    def test_a_complete_nightly(self):
        self.assertEqual(nightly.newest(manifest()), ("nightly-2026-12-06", None))

    def test_without_rust_src(self):
        toolchain, why = nightly.newest(manifest(src=False))
        self.assertIsNone(toolchain)
        self.assertIn("rust-src", why)

    def test_without_a_windows_compiler(self):
        toolchain, why = nightly.newest(manifest(rustc=False))
        self.assertIsNone(toolchain)
        self.assertIn("x86_64-pc-windows-msvc", why)

    def test_a_date_that_isnt_one(self):
        for date in ("2026-12-6", "latest", "2026-12-06; rm -rf /", ""):
            toolchain, why = nightly.newest(manifest(date=date))
            self.assertIsNone(toolchain, date)
            self.assertIn("date", why)

    def test_the_pin_is_a_nightly(self):
        self.assertRegex(nightly.current(), nightly.NAME)

    def test_dates_sort_as_text(self):
        self.assertGreater("nightly-2026-12-06", "nightly-2026-11-12")
        self.assertGreater("nightly-2027-01-01", "nightly-2026-12-31")


if __name__ == "__main__":
    unittest.main()
