"""tools/android/smoke.sh: an edition is installed only once Android has let go of the last one's files.

Both editions share a package name, and a file in the phone's shared Download folder belongs to a
package name. After an uninstall, MediaProvider clears the owner of that name's files in a job of
its own queue, seconds later at times; an edition installed meanwhile lost its fresh download's
.mdm.part with them, and its rename at the end was refused ("disk: Operation not permitted",
android-release.yml run 47590443878). smoke.sh's `uninstall_app` waits for that job
(media-forgot.awk). These tests read that check against MediaProvider's own lines from CI's
emulators (API 34 and 36), and keep `uninstall_app` waiting. Needs awk (Git Bash's on Windows).
Run: python3 -m unittest discover -s tools/ci/tests -v
"""

from __future__ import annotations

import re
import shutil
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
AWK = ROOT / "tools" / "android" / "media-forgot.awk"
SMOKE = ROOT / "tools" / "android" / "smoke.sh"

RELEASE = "com.misterdownloadmanager.android"
DEBUG = "com.misterdownloadmanager.android.debug"
DB = "/data/user/0/com.google.android.providers.media.module/databases/external.db"
BEGIN = ("I MediaProvider: Begin Intent { act=android.intent.action.PACKAGE_FULLY_REMOVED "
         "dat=package: flg=0x5000010 cmp=com.google.android.providers.media.module/"
         "com.android.providers.media.MediaService (has extras) }")
END = ("I MediaProvider: End Intent { act=android.intent.action.PACKAGE_FULLY_REMOVED "
       "dat=package: flg=0x5000010 cmp=com.google.android.providers.media.module/"
       "com.android.providers.media.MediaService (has extras) }")


def orphaned(pkg: str, n: int = 1) -> str:
    return f"D MediaProvider: Orphaned {n} items belonging to {pkg} on {DB}"


def line(t: str, text: str) -> str:
    return f"12-06 {t}  1589  2418 {text}"


# The failed run's lines (run 47590443878), the release build's full edition uninstalled at
# 01:25:10.5; MediaProvider got to it at 01:25:21, after the Play edition's download had started.
FAILED_RUN = "\n".join([
    line("01:25:18.629", "I MediaProvider: End Intent { act=com.android.providers.media.action.SCAN_VOLUME (has extras) }"),
    line("01:25:21.254", f"I MediaProvider: Invalidating LocalCallingIdentity cache for package {RELEASE}. Reason: package android.intent.action.PACKAGE_REMOVED"),
    line("01:25:21.272", BEGIN),
    line("01:25:21.273", f"D MediaProvider: Deleted 0 Android/media items belonging to {RELEASE} on {DB}"),
    line("01:25:21.282", orphaned(RELEASE)),
    line("01:25:21.369", END),
])

# A debug run's (android.yml run 47585560710, API 36): the debug build's package.
DEBUG_RUN = "\n".join([
    line("00:52:13.873", BEGIN),
    line("00:52:13.892", orphaned(DEBUG, 6)),
    line("00:52:13.893", END),
])


def forgot(log: str, pkg: str) -> bool:
    awk = shutil.which("awk")
    if awk is None:
        raise unittest.SkipTest("no awk on the PATH")
    r = subprocess.run([awk, "-v", f"pkg={pkg}", "-f", str(AWK)], input=log + "\n",
                       capture_output=True, text=True, encoding="utf-8")
    if r.returncode not in (0, 1):
        raise AssertionError(f"awk failed ({r.returncode}): {r.stderr}")
    return r.returncode == 0


class MediaForgot(unittest.TestCase):
    def test_the_failed_runs_lines_end_the_wait(self) -> None:
        self.assertTrue(forgot(FAILED_RUN, RELEASE))

    def test_the_debug_builds_lines_end_its_wait(self) -> None:
        self.assertTrue(forgot(DEBUG_RUN, DEBUG))

    def test_one_build_never_takes_the_others_line(self) -> None:
        self.assertFalse(forgot(DEBUG_RUN, RELEASE))
        self.assertFalse(forgot(FAILED_RUN, DEBUG))

    def test_not_before_the_job_ends(self) -> None:
        # Orphaned, its transaction not yet over: the next install still waits.
        self.assertFalse(forgot("\n".join(FAILED_RUN.splitlines()[:-1]), RELEASE))

    def test_not_before_mediaprovider_gets_to_it(self) -> None:
        # The run's state when the Play edition was installed: the scan over, the uninstall's
        # job not started.
        self.assertFalse(forgot(FAILED_RUN.splitlines()[0], RELEASE))
        self.assertFalse(forgot("", RELEASE))

    def test_an_earlier_jobs_end_doesnt_count(self) -> None:
        # Another package's job ended before this one's line: only an end after it counts.
        log = "\n".join([line("01:00:00.000", BEGIN), line("01:00:00.100", END),
                         line("01:00:01.000", orphaned(RELEASE))])
        self.assertFalse(forgot(log, RELEASE))


class UninstallWaits(unittest.TestCase):
    def test_uninstall_app_waits_for_mediaprovider(self) -> None:
        text = SMOKE.read_text(encoding="utf-8")
        body = re.search(r"^uninstall_app\(\) \{\n(.*?)^\}", text, re.S | re.M)
        self.assertIsNotNone(body, "smoke.sh has no uninstall_app")
        body = body.group(1)
        uninstall = body.find('adb uninstall "$PKG"')
        wait = body.find("media_forgot")
        self.assertGreaterEqual(uninstall, 0, "uninstall_app doesn't uninstall")
        self.assertGreater(wait, uninstall, "uninstall_app doesn't wait for MediaProvider after the uninstall")
        self.assertIn("media-forgot.awk", text)

    def test_every_edition_after_the_first_follows_an_uninstall(self) -> None:
        # Each `adb install` of an edition, but the first of a flow, comes after uninstall_app.
        text = SMOKE.read_text(encoding="utf-8")
        release = text[text.index("release_edition() {"):]
        release = release[:release.index("\n}\n")]
        self.assertIn("uninstall_app", release[release.index("adb install"):])
        debug = text[text.index('echo "== the full edition"'):]
        installs = [m.start() for m in re.finditer(r"^adb install ", debug, re.M)]
        self.assertGreaterEqual(len(installs), 2)
        for before, at in zip(installs, installs[1:]):
            self.assertIn("uninstall_app", debug[before:at])


if __name__ == "__main__":
    unittest.main()
