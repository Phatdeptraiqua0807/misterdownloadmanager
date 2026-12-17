#!/usr/bin/env python3
"""Whether a failed `web-ext sign` only found its version on addons.mozilla.org already.

    python3 tools/release/amo_result.py <version> <log file>

release.yml's extension job sends each release's Firefox add-on to addons.mozilla.org (AMO).
When that version was sent before (a re-run, or the version submitted by hand before the tag),
AMO refuses it with "Version X.Y.Z already exists." (web-ext prints the server's answer): the
add-on is there, so the step is done. Exit 0 only when the log says that of this exact version;
1 for anything else (another version, a version deleted before, an ID already taken, a
validation error, a network failure), which fails the release as before.
Standard library only. Tests: tools/release/tests/test_store_steps.py.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path


def already_there(version: str, log: str) -> bool:
    """AMO's answer for a version it has: `Version <version> already exists.`"""
    if not version:
        return False
    pattern = rf"(?<![\w.])Version {re.escape(version)} already exists\."
    return re.search(pattern, log) is not None


def main(argv: list[str]) -> int:
    if len(argv) != 3:
        print(__doc__, file=sys.stderr)
        return 2
    version, path = argv[1], Path(argv[2])
    log = path.read_text("utf-8", errors="replace").replace("﻿", "")
    if already_there(version, log):
        print(f"Version {version} is on addons.mozilla.org already: nothing more to send.")
        return 0
    print(f"web-ext sign failed, and not because version {version} is on addons.mozilla.org already.",
          file=sys.stderr)
    return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
