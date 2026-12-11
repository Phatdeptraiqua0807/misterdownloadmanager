#!/usr/bin/env python3
"""windows-link for Windows 7's build comes from the owner's fork, anefzaoui/windows-link, one
pinned commit per version in the tree (PINS below), patched in through Cargo.toml's
[patch.crates-io], which can't be limited to one target: it is compiled into every build. A patch
reaches only the versions semver-compatible with its own, so each version has its own entry (the
second renamed: `windows-link-0101 = { ..., package = "windows-link" }`). Cargo.lock carries no
checksum for a git source, so CI checks each pinned commit instead:

- Cargo.toml's patch entries and Cargo.lock's windows-link entries name the fork and the commits
  below, and no windows-link comes from anywhere else;
- each published crate (its .crate file from static.crates.io) has the SHA-256 Cargo.lock had for
  it before the patch;
- each commit's tree (GitHub's archive of it) holds the crate in crates/libs/link, every file the
  published crate's byte for byte but src/lib.rs, and nothing else beside it but the README;
- src/lib.rs differs from the published one only by its header comment (the `//` lines before
  `#![doc`) and the `"combase.dll"` arm at the top of each Windows `link!` macro, exactly as
  written below for that version.

Moving a pin to another commit (a new windows-link version) changes it here and in Cargo.toml
together.

    python tools/win7/check_windows_link.py
"""

import hashlib
import io
import os
import sys
import tarfile
import tomllib
import urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
FORK = "https://github.com/anefzaoui/windows-link.git"
# Where the fork keeps the crate (windows-rs's own path for it), and the one file beside it.
CRATE_DIR = "crates/libs/link"
BESIDE = {"README.md"}
# What crates.io adds to a published crate, which the fork leaves out.
PACKAGING = {".cargo_vcs_info.json", "Cargo.lock", "Cargo.toml.orig"}

# 0.2's arm: windows-link 0.2's macro takes the rest of the declaration as tokens.
ARM_02 = '''    // Windows 7's build: combase.dll's functions from ole32.dll (see the top of the file).
    ("combase.dll" $abi:literal $($link_name:literal)? fn $($function:tt)*) => (
        #[cfg_attr(target_vendor = "win7", link(name = "ole32.dll", kind = "raw-dylib", modifiers = "+verbatim"{attrs}))]
        #[cfg_attr(not(target_vendor = "win7"), link(name = "combase.dll", kind = "raw-dylib", modifiers = "+verbatim"{attrs}))]
        extern {abi} {{
            $(#[link_name=$link_name])?
            pub fn $($function)*;
        }}
    );
'''
# 0.101's arm: as windows-link 0.101's own, the function and its type alias.
ARM_0101 = '''    // Windows 7's build: combase.dll's functions from ole32.dll (see the top of the file).
    ("combase.dll" $abi:literal $($link_name:literal)? fn $name:ident($($params:tt)*) $(-> $ret:ty)?) => (
        #[cfg_attr(target_vendor = "win7", link(name = "ole32.dll", kind = "raw-dylib", modifiers = "+verbatim"{attrs}))]
        #[cfg_attr(not(target_vendor = "win7"), link(name = "combase.dll", kind = "raw-dylib", modifiers = "+verbatim"{attrs}))]
        unsafe extern $abi {{
            $(#[link_name=$link_name])?
            pub fn $name($($params)*) $(-> $ret)?;
        }}
        #[allow(non_camel_case_types)]
        pub type $name = unsafe extern $abi fn($($params)*) $(-> $ret)?;
    );
'''
X86 = ('', ', import_name_type = "undecorated"')

# Each pinned version: its key in [patch.crates-io], the fork's commit, Cargo.lock's checksum for
# the published crate (main before the patch), and the arms its `link!` macros may have (x86's
# import_name_type; for 0.2, the extern ABI the version writes).
PINS = [
    {
        "key": "windows-link",
        "version": "0.2.1",
        "rev": "e2d5bea2b4d391d0a430a4fd69c07441c6535126",
        "sha256": "f0805222e57f7521d6a62e36fa9163bc891acd422f971defe97d64e70d0a4fe5",
        "arms": {ARM_02.format(attrs=a, abi=abi) for a in X86 for abi in ("$abi", '"C"')},
    },
    {
        "key": "windows-link-0101",
        "version": "0.101.0",
        "rev": "0897c4e949e92f18c1419238f69b33a4b3250190",
        "sha256": "f4e57b2aae53a240c62b65069a63eaf8d5fa747f5d0d8e670c5210a98847bce4",
        "arms": {ARM_0101.format(attrs=a) for a in X86},
    },
]


def fetch(url):
    req = urllib.request.Request(url, headers={"User-Agent": "mdm-ci-check"})
    with urllib.request.urlopen(req, timeout=60) as r:
        return r.read()


def files_of(data, prefix):
    """A .tar.gz's regular files under `prefix`, by their path below it; other entries refused."""
    files, problems = {}, []
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as tar:
        for m in tar.getmembers():
            if m.isdir() and m.name + "/" == prefix:
                continue
            if not m.name.startswith(prefix):
                problems.append(f"{m.name}: outside {prefix}")
            elif m.isfile():
                files[m.name[len(prefix):]] = tar.extractfile(m).read()
            elif not m.isdir():
                problems.append(f"{m.name}: neither a file nor a folder")
        comment = tar.pax_headers.get("comment")
    return files, problems, comment


def without_changes(text):
    """lib.rs without MDM's header comment and arms; the arms taken out, in order."""
    lines = text.splitlines(keepends=True)
    i = 0
    while i < len(lines) and lines[i].startswith("//"):
        i += 1
    if i and i < len(lines) and lines[i].strip() == "":
        i += 1
    body = "".join(lines[i:])
    taken = []
    marker = "    // Windows 7's build: combase.dll's functions from ole32.dll"
    while marker in body:
        start = body.index(marker)
        end = body.index("    );\n", start) + len("    );\n")
        taken.append(body[start:end])
        body = body[:start] + body[end:]
    return body, taken


def patch_entry(pin):
    """What Cargo.toml's [patch.crates-io] says for a pin."""
    entry = {"git": FORK, "rev": pin["rev"]}
    if pin["key"] != "windows-link":
        entry["package"] = "windows-link"
    return entry


def check_pins(cargo_toml, cargo_lock, pins=PINS):
    """Cargo.toml's patch and Cargo.lock's entries against FORK and each pin."""
    problems = []
    patches = tomllib.loads(cargo_toml).get("patch", {}).get("crates-io", {})
    for pin in pins:
        if patches.get(pin["key"]) != patch_entry(pin):
            problems.append(f"Cargo.toml: [patch.crates-io] {pin['key']} is "
                            f"{patches.get(pin['key'])!r}, want {patch_entry(pin)!r}")
    for key, entry in patches.items():
        named = entry.get("package", key) if isinstance(entry, dict) else key
        if named == "windows-link" and key not in {p["key"] for p in pins}:
            problems.append(f"Cargo.toml: [patch.crates-io] {key} isn't one of the pins here")
    entries = [p for p in tomllib.loads(cargo_lock).get("package", [])
               if p.get("name") == "windows-link"]
    want = [{"name": "windows-link", "version": p["version"],
             "source": f"git+{FORK}?rev={p['rev']}#{p['rev']}"} for p in pins]
    key = lambda e: e.get("version", "")  # noqa: E731
    if sorted(entries, key=key) != sorted(want, key=key):
        problems.append(f"Cargo.lock: windows-link is {entries!r}, want only {want!r}")
    return problems


def check_tree(tree, published, arms_allowed):
    """The fork's files (path -> bytes, from the repository's root) against the published crate's."""
    problems = []
    want = {k: v for k, v in published.items() if k not in PACKAGING}
    crate = {}
    for path, data in tree.items():
        if path.startswith(CRATE_DIR + "/"):
            crate[path[len(CRATE_DIR) + 1:]] = data
        elif path not in BESIDE:
            problems.append(f"{path}: the fork's commit holds a file beside the crate")
    for rel in sorted(set(want) - set(crate)):
        problems.append(f"{CRATE_DIR}/{rel}: in the published crate, not in the fork's")
    for rel, ours in sorted(crate.items()):
        if rel not in want:
            problems.append(f"{CRATE_DIR}/{rel}: isn't in the published crate")
        elif rel == "src/lib.rs":
            theirs = want[rel].decode("utf-8")
            body, arms = without_changes(ours.decode("utf-8"))
            if body != theirs:
                problems.append("src/lib.rs differs from the crate's beyond the header comment "
                                "and the combase.dll arms")
            if len(arms) != theirs.count("macro_rules! link") - 1:
                problems.append(f"src/lib.rs has {len(arms)} combase.dll arm(s), want one per "
                                "Windows link! macro")
            for arm in arms:
                if arm not in arms_allowed:
                    problems.append("a combase.dll arm isn't the one tools/win7 checks for")
        elif ours != want[rel]:
            problems.append(f"{CRATE_DIR}/{rel} differs from the published crate's")
    return problems


def check_pin(pin):
    """One pinned commit against its published crate."""
    problems = []
    version, rev = pin["version"], pin["rev"]
    data = fetch(f"https://static.crates.io/crates/windows-link/windows-link-{version}.crate")
    got = hashlib.sha256(data).hexdigest()
    if got != pin["sha256"]:
        return [f"windows-link-{version}.crate's SHA-256 is {got}, Cargo.lock had {pin['sha256']}"]
    published, refused, _ = files_of(data, f"windows-link-{version}/")
    problems += refused
    repo = FORK.removesuffix(".git").removeprefix("https://github.com/")
    archive = fetch(f"https://codeload.github.com/{repo}/tar.gz/{rev}")
    tree, refused, comment = files_of(archive, f"windows-link-{rev}/")
    problems += refused
    # GitHub writes the archived commit in the archive's header.
    if comment != rev:
        problems.append(f"the fork's archive is of commit {comment!r}, not {rev}")
    problems += check_tree(tree, published, pin["arms"])
    return [f"windows-link {version}: {p}" for p in problems]


def main():
    def read(name):
        with open(os.path.join(ROOT, name), encoding="utf-8") as f:
            return f.read()

    problems = check_pins(read("Cargo.toml"), read("Cargo.lock"))
    for pin in PINS:
        problems += check_pin(pin)

    for p in problems:
        print(p)
    if problems:
        return 1
    for pin in PINS:
        print(f"windows-link {pin['version']} from {FORK} at {pin['rev']}: the published crate, "
              "with only the Windows 7 change")
    return 0


if __name__ == "__main__":
    sys.exit(main())
