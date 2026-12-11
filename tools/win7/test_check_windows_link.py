#!/usr/bin/env python3
"""tools/win7/check_windows_link.py's checks of the pins and of a fork's tree, against small
texts (no network).

    python -I tools/win7/test_check_windows_link.py
"""

import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import check_windows_link as c  # noqa: E402

OLD, NEW = c.PINS
REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"


def toml(*pins, extra=""):
    lines = ["[patch.crates-io]"]
    for p in pins:
        package = '' if p["key"] == "windows-link" else ', package = "windows-link"'
        lines.append(f'{p["key"]} = {{ git = "{c.FORK}", rev = "{p["rev"]}"{package} }}')
    return "\n".join(lines) + "\n" + extra


def forked(pin):
    return (f'[[package]]\nname = "windows-link"\nversion = "{pin["version"]}"\n'
            f'source = "git+{c.FORK}?rev={pin["rev"]}#{pin["rev"]}"\n\n')


def published(version):
    return (f'[[package]]\nname = "windows-link"\nversion = "{version}"\n'
            f'source = "{REGISTRY}"\nchecksum = "{"ab" * 32}"\n\n')


class Pins(unittest.TestCase):
    def test_both_versions_from_the_fork(self):
        self.assertEqual(c.check_pins(toml(OLD, NEW), forked(OLD) + forked(NEW)), [])

    def test_a_version_from_crates_io_beside_the_fork(self):
        # windows-sys 0.101 unpatched: its windows-link links combase.dll on Windows 7's build.
        self.assertTrue(c.check_pins(toml(OLD), forked(OLD) + published("0.101.0"), [OLD]))
        self.assertTrue(c.check_pins(toml(OLD, NEW), forked(OLD) + published("0.101.0")))

    def test_a_pin_missing_from_cargo_toml(self):
        self.assertTrue(c.check_pins(toml(OLD), forked(OLD) + forked(NEW)))

    def test_the_renamed_entry_without_its_package(self):
        text = toml(OLD, NEW).replace(', package = "windows-link"', "")
        self.assertTrue(c.check_pins(text, forked(OLD) + forked(NEW)))

    def test_another_commit(self):
        text = toml(OLD, NEW).replace(NEW["rev"], "0" * 40)
        self.assertTrue(c.check_pins(text, forked(OLD) + forked(NEW)))

    def test_another_windows_link_patch(self):
        extra = 'windows-link-x = { git = "https://example.invalid/w.git", package = "windows-link" }\n'
        self.assertTrue(c.check_pins(toml(OLD, NEW, extra=extra), forked(OLD) + forked(NEW)))


# A published lib.rs shaped as windows-link 0.101's: two Windows macros and one for the rest.
LIB = """#![doc = include_str!("../readme.md")]
#![no_std]

#[cfg(all(windows, target_arch = "x86"))]
#[macro_export]
macro_rules! link {
    (x86) => ();
}

#[cfg(all(windows, not(target_arch = "x86")))]
#[macro_export]
macro_rules! link {
    (other) => ();
}

#[cfg(not(windows))]
#[macro_export]
macro_rules! link {
    (rest) => ();
}
"""
X86_ARM = c.ARM_0101.format(attrs=', import_name_type = "undecorated"')
ARM = c.ARM_0101.format(attrs="")


def patched(x86_arm=X86_ARM, arm=ARM):
    text = LIB.replace("    (x86)", x86_arm + "    (x86)").replace("    (other)", arm + "    (other)")
    return "// MDM's copy.\n\n" + text


def tree(lib):
    return {f"{c.CRATE_DIR}/src/lib.rs": lib.encode(), f"{c.CRATE_DIR}/Cargo.toml": b"[package]\n",
            "README.md": b"fork\n"}


PUBLISHED = {"src/lib.rs": LIB.encode(), "Cargo.toml": b"[package]\n", "Cargo.toml.orig": b"x"}


class Tree(unittest.TestCase):
    def test_the_patch_as_written(self):
        self.assertEqual(c.check_tree(tree(patched()), PUBLISHED, NEW["arms"]), [])

    def test_0_2s_arm_in_0_101(self):
        old = c.ARM_02.format(attrs="", abi="$abi")
        self.assertTrue(c.check_tree(tree(patched(arm=old)), PUBLISHED, NEW["arms"]))

    def test_an_arm_that_links_elsewhere(self):
        arm = ARM.replace('"ole32.dll"', '"evil.dll"')
        self.assertTrue(c.check_tree(tree(patched(arm=arm)), PUBLISHED, NEW["arms"]))

    def test_one_arm_missing(self):
        self.assertTrue(c.check_tree(tree(patched(arm="")), PUBLISHED, NEW["arms"]))

    def test_another_change(self):
        lib = patched().replace("(rest) => ();", "(rest) => (compile_error!(\"\"));")
        self.assertTrue(c.check_tree(tree(lib), PUBLISHED, NEW["arms"]))

    def test_a_file_beside_the_crate(self):
        files = tree(patched()) | {"build.rs": b"fn main() {}"}
        self.assertTrue(c.check_tree(files, PUBLISHED, NEW["arms"]))


if __name__ == "__main__":
    unittest.main()
