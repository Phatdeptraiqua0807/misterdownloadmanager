"""tools/release/ffmpeg_list.py's Windows 7 yt-dlp lines (ytdlp-win7): which files of a
mdm-win7-helpers release become `helper` lines, and that every other command keeps them.

    python -I -m unittest discover -s tools/release/tests -v
"""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
import ffmpeg_list  # noqa: E402


class Win7Files(unittest.TestCase):
    def test_programs_by_processor_documents_aside(self):
        f = ffmpeg_list.win7_file
        self.assertEqual(f("yt-dlp.exe"), ("x86_64", "yt-dlp.exe"))
        self.assertEqual(f("yt-dlp_x86.exe"), ("x86", "yt-dlp.exe"))
        self.assertEqual(f("qjs.exe"), ("x86_64", "qjs.exe"))
        self.assertEqual(f("qjs_x86.exe"), ("x86", "qjs.exe"))
        # A C runtime a later release may bring beside yt-dlp: installed with it.
        self.assertEqual(f("vcruntime140_x86.dll"), ("x86", "vcruntime140.dll"))
        self.assertEqual(f("api-ms-win-core-path-l1-1-0.dll"), ("x86_64", "api-ms-win-core-path-l1-1-0.dll"))
        for doc in ("SHA256SUMS.txt", "BUILD-INPUTS.json", "THIRD_PARTY_NOTICES.md",
                    "yt-dlp-THIRD_PARTY_LICENSES.txt", "LICENSE-mdm-win7-helpers.txt"):
            self.assertIsNone(f(doc), doc)

    def test_files_of_unknown_kinds_or_names_stop_it(self):
        for bad in ("yt-dlp.zip", "yt-dlp.7z", "setup.msi", "con.exe", "NUL_x86.dll", "lpt1.dll",
                    "../yt-dlp.exe", ".hidden.exe", "a b.exe"):
            with self.assertRaises(SystemExit, msg=bad):
                ffmpeg_list.win7_file(bad)


class KeptLines(unittest.TestCase):
    def test_helper_lines_survive_another_commands_rewrite(self):
        text = (
            "# header\n"
            "# From BtbN/FFmpeg-Builds, release autobuild-2026-10-31-12-59.\n"
            "# Windows 7's yt-dlp from anefzaoui/mdm-win7-helpers, release yt-dlp-2026.12.06.\n"
            "mdm-ffmpeg-builds 1\n"
            "sequence 1\n"
            "build windows x86_64 9.0.20261031 aa https://x/a.zip\n"
            "helper yt-dlp windows7 x86_64 2026.12.06 yt-dlp.exe bb 5 https://x/yt-dlp.exe\n"
            "helper yt-dlp windows7 x86 2026.12.06 qjs.exe cc 6 https://x/qjs_x86.exe\n"
        )
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "list.txt"
            path.write_text(text, encoding="ascii")
            kinds = ffmpeg_list.existing(path)
            self.assertEqual(len(kinds["helper"]), 2)
            # As `make`, `mesa` and `own` write it: the helper lines kept.
            ffmpeg_list.write_list(path, kinds, 2)
            again = path.read_text(encoding="ascii")
            self.assertIn("sequence 2\n", again)
            self.assertIn("helper yt-dlp windows7 x86 2026.12.06 qjs.exe cc 6 https://x/qjs_x86.exe\n", again)
            self.assertIn("# Windows 7's yt-dlp from anefzaoui/mdm-win7-helpers", again)
            self.assertTrue(again.index("sequence 2") < again.index("helper yt-dlp"))

    def test_the_committed_list_names_windows_7s_ytdlp(self):
        kinds = ffmpeg_list.existing(ffmpeg_list.LIST)
        for arch in ("x86_64", "x86"):
            names = [l.split()[5] for l in kinds["helper"] if l.split()[3] == arch]
            self.assertIn("yt-dlp.exe", names, arch)
            self.assertIn("qjs.exe", names, arch)



class OwnBuilds(unittest.TestCase):
    """MDM's own ffmpeg: a zip for Windows, a tar.xz for Linux and macOS, versioned alike."""

    def test_each_system_its_archive_and_version(self):
        v = ffmpeg_list.own_version
        self.assertEqual(v("mdm-ffmpeg-9.1-20261207-win64.zip", "win64"), "9.1.20261207")
        self.assertEqual(v("mdm-ffmpeg-9.1-20261207-linux-x86_64.tar.xz", "linux-x86_64"), "9.1.20261207")
        self.assertEqual(v("mdm-ffmpeg-9.1.2-20261207-macos-arm64.tar.xz", "macos-arm64"), "9.1.20261207")
        self.assertIsNone(v("mdm-ffmpeg-9.1-20261207-linux-x86_64.zip", "linux-x86_64"))
        self.assertIsNone(v("mdm-ffmpeg-9.1-20261207-win64.tar.xz", "win64"))
        self.assertIsNone(v("mdm-ffmpeg-9.1-20261207-linux-aarch64.tar.xz", "linux-x86_64"))
        systems = {(o, a) for o, a, _ in ffmpeg_list.OWN_BUILDS}
        for want in [("linux", "x86_64"), ("linux", "aarch64"), ("macos", "x86_64"), ("macos", "aarch64")]:
            self.assertIn(want, systems)

    def test_the_committed_list_names_every_own_build(self):
        kinds = ffmpeg_list.existing(ffmpeg_list.LIST)
        named = {tuple(l.split()[1:3]) for l in kinds["own"]}
        self.assertEqual(named, {(o, a) for o, a, _ in ffmpeg_list.OWN_BUILDS})


if __name__ == "__main__":
    unittest.main()
