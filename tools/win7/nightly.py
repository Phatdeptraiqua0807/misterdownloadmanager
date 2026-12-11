#!/usr/bin/env python3
"""The newest Rust nightly, against the Windows 7 build's pin (tools/win7/toolchain.txt), for the
weekly Windows 7 toolchain workflow (.github/workflows/win7-toolchain.yml).

The newest nightly is the date in Rust's nightly channel manifest
(static.rust-lang.org/dist/channel-rust-nightly.toml), which rustup installs as nightly-<date>.
It counts only when the manifest has rust-src (the standard library's source, -Zbuild-std) and a
compiler for the runner (x86_64-pc-windows-msvc).

    python tools/win7/nightly.py                  # prints toolchain=, current=, newer=
    python tools/win7/nightly.py --github-output  # the same, also into $GITHUB_OUTPUT
    python tools/win7/nightly.py --manifest FILE  # a manifest read from a file (tests)
"""

import argparse
import os
import re
import sys
import tomllib
import urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
MANIFEST = "https://static.rust-lang.org/dist/channel-rust-nightly.toml"
HOST = "x86_64-pc-windows-msvc"
NAME = re.compile(r"^nightly-(\d{4}-\d{2}-\d{2})$")


def current():
    with open(os.path.join(HERE, "toolchain.txt"), encoding="utf-8") as f:
        line = f.readline().strip()
    if not NAME.match(line):
        raise SystemExit(f"toolchain.txt: {line!r} isn't nightly-YYYY-MM-DD")
    return line


def newest(manifest):
    """(toolchain, why not) from a channel manifest's text: toolchain None when it can't be used."""
    data = tomllib.loads(manifest)
    date = str(data.get("date", ""))
    toolchain = f"nightly-{date}"
    if not NAME.match(toolchain):
        return None, f"the manifest's date {date!r} isn't YYYY-MM-DD"
    pkg = data.get("pkg", {})
    if not pkg.get("rust-src", {}).get("target", {}).get("*", {}).get("available"):
        return None, f"{toolchain} has no rust-src"
    if not pkg.get("rustc", {}).get("target", {}).get(HOST, {}).get("available"):
        return None, f"{toolchain} has no compiler for {HOST}"
    return toolchain, None


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--github-output", action="store_true")
    ap.add_argument("--manifest")
    args = ap.parse_args()
    if args.manifest:
        with open(args.manifest, encoding="utf-8") as f:
            text = f.read()
    else:
        req = urllib.request.Request(MANIFEST, headers={"User-Agent": "mdm-ci-win7-toolchain"})
        with urllib.request.urlopen(req, timeout=60) as r:
            text = r.read().decode("utf-8")
    pin = current()
    toolchain, why = newest(text)
    if why:
        print(why, file=sys.stderr)
    # The dates sort as text; a newer nightly than the pin is worth a try.
    newer = bool(toolchain) and toolchain > pin
    lines = [f"toolchain={toolchain or ''}", f"current={pin}", f"newer={'true' if newer else 'false'}"]
    print("\n".join(lines))
    if args.github_output:
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as f:
            f.write("\n".join(lines) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
