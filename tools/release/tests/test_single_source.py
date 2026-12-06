"""One version source: Cargo.toml's `[workspace.package] version`, read through
tools/release/version.py (scripts) or env!("CARGO_PKG_VERSION") / mdm-version (Rust).

Fails when a script reads Cargo.toml's version with its own pattern, a file writes the running
version down by hand (an installer default, a manifest, the website's "upcoming"), or Rust code
outside tests spells it out. RELEASING.md says why: a release changes that one line.
"""

from __future__ import annotations

import json
import re
import shutil
import subprocess
import sys
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
sys.path.insert(0, str(HERE.parent))
import version  # noqa: E402

# A pattern that finds Cargo.toml's version line: a regex anchored on `version =` (Python, JS,
# PowerShell, sed) or Gradle's line scan.
READER = re.compile(r"""\^version(\\s|\s|\[|\*)|\(\?m\)\^version|startsWith\("version = "\)""")
# Readers that can't call version.py, each for its reason. Their value is the line as it is (the
# display form needs nothing derived), and the tests below check they agree with version.py.
ALLOWED = {
    "tools/release/version.py": "the one reader",
    "tools/release/tests/test_single_source.py": "this test's patterns",
    # Gradle can't count on Python on every machine that opens the project (Android Studio).
    "android/app/build.gradle.kts": "Gradle (its other startsWith reads Cargo.lock, not the version)",
    # The Android tools run with Node alone on the maintainer's machine and on CI.
    "tools/android/toolchain.mjs": "Node only",
}
SCRIPTS = (".py", ".ps1", ".sh", ".mjs", ".js", ".kts", ".yml", ".yaml", ".iss", ".cmd", ".bat")


def tracked() -> list[str]:
    out = subprocess.run(["git", "ls-files", "-z"], cwd=ROOT, capture_output=True, check=True)
    return [p for p in out.stdout.decode("utf-8").split("\0") if p]


def text(path: str) -> str:
    return (ROOT / path).read_text("utf-8", errors="replace").replace("\r\n", "\n")


def outside_tests(rs: str) -> str:
    """A Rust file without its comments and its test module(s) (`#[cfg(test)]` to the end of
    the item: the modules sit at the files' ends here, so to the end of the file)."""
    cut = rs.find("#[cfg(test)]")
    if cut >= 0:
        rs = rs[:cut]
    return re.sub(r"//[^\n]*", "", rs)


class OneSource(unittest.TestCase):
    def test_no_script_reads_the_version_itself(self):
        found = []
        for path in tracked():
            if path in ALLOWED or not path.endswith(SCRIPTS) or path.startswith("fuzz/"):
                continue
            for n, line in enumerate(text(path).splitlines(), 1):
                if READER.search(line):
                    found.append(f"{path}:{n}: {line.strip()}")
        self.assertEqual(found, [], "read the version with tools/release/version.py (get, json, shell)")

    def test_no_file_writes_it_down(self):
        cur = version.current()
        iss = text("tools/installer/mdm.iss")
        self.assertNotRegex(iss, r'#define\s+AppVersion\s+"', "mdm.iss: build.ps1 passes it")
        self.assertIn("VersionInfoVersion={#FileVersion}", iss)
        for m in ("manifest.json", "manifest.firefox.json", "manifest.safari.json"):
            manifest = json.loads(text(f"extension/{m}"))
            self.assertEqual(manifest["version"], "0.0.0", f"{m}: pack.ps1 writes it")
            self.assertNotIn("version_name", manifest, m)
        self.assertNotRegex(text("tools/website/build.py"), r'(?m)^UPCOMING\s*=\s*"', "derived from Cargo.toml")
        linux = text("tools/installer/build-linux.sh")
        self.assertIn("Version: $version_deb\n", linux)
        self.assertIn("Version: $version_rpm\n", linux)
        self.assertIn("/DFileVersion=$($forms.win4)", text("tools/installer/build.ps1"))
        # Rust: the running version only through env!("CARGO_PKG_VERSION") or mdm-version.
        spelled = []
        for path in tracked():
            if not re.match(r"crates/[^/]+/(src|build\.rs)", path) or not path.endswith(".rs"):
                continue
            code = outside_tests(text(path))
            for v in {cur.display, cur.base}:
                if f'"{v}"' in code or f'"v{v}"' in code:
                    spelled.append(f"{path}: {v}")
        self.assertEqual(spelled, [], "use mdm_version::VERSION (or env!(\"CARGO_PKG_VERSION\"))")

    def test_the_other_readers_agree(self):
        display = version.current().display
        # Gradle's line scan, as build.gradle.kts does it: the first line starting "version = ".
        gradle = next(line for line in text("Cargo.toml").splitlines() if line.strip().startswith("version = "))
        self.assertEqual(gradle.split('"')[1], display, "build.gradle.kts would read another line")
        self.assertIn('.first { it.trim().startsWith("version = ") }', text("android/app/build.gradle.kts"))
        node = shutil.which("node")
        self.assertIsNotNone(node, "Node is needed to check tools/android/toolchain.mjs")
        script = (ROOT / "tools" / "android" / "toolchain.mjs").as_uri()
        out = subprocess.run([node, "--input-type=module", "-e",
                              f"import {{ workspaceVersion }} from {json.dumps(script)}; console.log(workspaceVersion())"],
                             capture_output=True, text=True, check=True)
        self.assertEqual(out.stdout.strip(), display, "toolchain.mjs workspaceVersion()")


if __name__ == "__main__":
    unittest.main()
