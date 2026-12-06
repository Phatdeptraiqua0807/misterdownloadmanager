"""MDM's list of the ffmpeg builds it installs (crates/tools/src/ffmpeg.rs), and of Mesa's
software renderer it offers where no graphics card draws (crates/tools/src/mesa.rs, #476).

MDM installs its own ffmpeg build (#2316: tools/ffmpeg/build.sh, built by
.github/workflows/ffmpeg.yml and published with each release of MDM, the list's `own` lines), and
MDMs from before it BtbN's builds (github.com/BtbN/FFmpeg-Builds, the `build` lines), but only
when the zip's SHA-256 is in this list, signed with MDM's release key. Nothing a release says is
trusted on its own: the list is made from builds downloaded (or built) and hashed here. Mesa's llvmpipe the
same way, from pal1000's builds (github.com/pal1000/mesa-dist-win, MIT): the archive's SHA-256
and size, and the SHA-256 of each file MDM takes from it.

    python tools/release/ffmpeg_list.py make autobuild-2026-10-31-12-59
    python tools/release/ffmpeg_list.py mesa 26.3.1
    python tools/release/ffmpeg_list.py own --dist <folder of mdm-ffmpeg-*.zip> --tag v0.6.0
    python tools/release/ffmpeg_list.py sign        # the maintainer, with MDM's release key
    python tools/release/ffmpeg_list.py verify

make TAG   Downloads, for each processor MDM installs ffmpeg on, the LGPL shared build of the
           newest stable line in BtbN's release TAG, hashes it, checks that hash against the
           release's checksums.sha256 and GitHub's own digest (any difference stops here), and
           writes tools/release/ffmpeg-builds.txt with a new sequence number (the time, UTC,
           YYYYMMDDHHMM; --sequence to choose one). Take a month's last build
           (autobuild-YYYY-MM-DD-… on the month's last day): BtbN keeps those for about two years
           and its daily builds for about two weeks, and the list names the build's own address.
           GH_TOKEN (or GITHUB_TOKEN), when set, is sent to GitHub's API. The list's Mesa line
           is kept as it is.
mesa TAG   Downloads pal1000's release TAG (a Mesa version, 26.3.1), its MSVC archive
           (mesa3d-TAG-release-msvc.7z), checks it against GitHub's own digest of it (any
           difference, or no digest, stops here), takes its x64 and x86 OpenGL files out with 7-Zip
           (7z on PATH, or 7-Zip's own folder), hashes them, and writes the list's Mesa line with
           a new sequence number (its ffmpeg lines kept). MDM offers what this line names: a
           new Mesa is a new list, nothing in MDM itself.
own        The list's `own` lines, for MDM's own builds: each mdm-ffmpeg-<ffmpeg version>-<MDM
           build>-<win64|winarm64|win32>.zip in --dist, hashed, at its address in MDM's release
           --tag, with a new sequence number (the `build` and Mesa lines kept). release.yml runs
           it on the zips ffmpeg.yml built and tested, as it publishes them. Between releases (a
           newer `make` or `mesa`), run it again on the latest release's zips
           (gh release download <tag> -p "mdm-ffmpeg-*"), or the new list names none of them.
sign       Signs the list with gpg as MDM's release key (--local-user, its fingerprint by
           default), from the keyring of whoever runs it, into ffmpeg-builds.txt.sig; then
           verify. This script never reads a key file.
verify     Checks the signature against the public key MDM pins (crates/tools/keys/
           mdm-release.asc, in a keyring of its own made for the check) and that the list reads.

release.yml signs and publishes the committed list with each release (ffmpeg-builds.txt and its
.sig beside SHA256SUMS.txt), where MDM fetches it from its latest release. To move ffmpeg on
between releases: make, review, commit the list (a pull request), then sign and upload both to
the latest release:

    gh release upload <latest tag> tools/release/ffmpeg-builds.txt tools/release/ffmpeg-builds.txt.sig --clobber

MDM refuses a list whose sequence number is lower than the newest it has seen, so the committed
list must be the newest one before the next release.
"""

import argparse
import datetime
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
LIST = ROOT / "tools" / "release" / "ffmpeg-builds.txt"
PINNED = ROOT / "crates" / "tools" / "keys" / "mdm-release.asc"
# MDM's release key (crates/tools/src/lib.rs, release.yml).
FINGERPRINT = "5826D399249DE856EA087D802E293C28E8A69D74"
REPO = "BtbN/FFmpeg-Builds"
FORMAT = "mdm-ffmpeg-builds 1"
# (system, processor) as Rust names them, and BtbN's name for that build.
BUILDS = [("windows", "x86_64", "win64"), ("windows", "aarch64", "winarm64")]
# (system, processor) as Rust names them, and the name of MDM's own build for it.
OWN_BUILDS = [("windows", "x86_64", "win64"), ("windows", "aarch64", "winarm64"),
              ("windows", "x86", "win32")]
MDM_REPO = "anefzaoui/misterdownloadmanager"
AGENT = "mdm-ffmpeg-list"
MESA_REPO = "pal1000/mesa-dist-win"
# (system, processor) as Rust names them, and the files MDM takes from pal1000's archive for it,
# opengl32.dll first (the one MDM loads; the other sits beside it). pal1000 builds no ARM64. Its
# 32-bit files (x86/, llvmpipe too since 26.x) are for the 32-bit builds, Windows 7's above all
# (#2651: OpenGL is its only way to draw, so llvmpipe is its only way out).
MESA_BUILDS = [
    ("windows", "x86_64", ["x64/opengl32.dll", "x64/libgallium_wgl.dll"]),
    ("windows", "x86", ["x86/opengl32.dll", "x86/libgallium_wgl.dll"]),
]
HEADER = (
    "# The ffmpeg builds Mister Download Manager installs: its own (`own` lines, built by\n"
    "# tools/ffmpeg/build.sh), else BtbN's LGPL shared builds (`build` lines, what MDMs from\n"
    "# before its own take), each hashed by tools/release/ffmpeg_list.py. MDM installs one\n"
    "# only when this list carries MDM's release key's signature (ffmpeg-builds.txt.sig) and\n"
    "# the zip's SHA-256 is the one below, and never takes a list older than one it has seen.\n"
    "# The `mesa` lines: Mesa's software renderer (llvmpipe), which MDM offers where no graphics\n"
    "# card draws, checked the same way, archive and files (ffmpeg_list.py mesa).\n"
)


def existing(path):
    """The list at `path`'s lines by kind (`build`, `mesa`) and its "From" notes, if it exists."""
    kinds = {"build": [], "own": [], "mesa": [], "from-ffmpeg": [], "from-own": [], "from-mesa": []}
    if not path.is_file():
        return kinds
    for line in path.read_text(encoding="ascii").splitlines():
        line = line.strip()
        if line.startswith("# From "):
            kinds["from-ffmpeg"].append(line)
        elif line.startswith("# Mesa from "):
            kinds["from-mesa"].append(line)
        elif line.startswith("# MDM's own from "):
            kinds["from-own"].append(line)
        elif line.split(" ", 1)[0] in ("build", "own", "mesa"):
            kinds[line.split(" ", 1)[0]].append(line)
    return kinds


def write_list(out, kinds, sequence):
    text = (
        HEADER
        + "".join(n + "\n" for n in kinds["from-ffmpeg"] + kinds["from-own"] + kinds["from-mesa"])
        + f"{FORMAT}\n"
        + f"sequence {sequence}\n"
        + "".join(line + "\n" for line in kinds["build"] + kinds["own"] + kinds["mesa"])
    )
    out.write_text(text, encoding="ascii", newline="\n")


def stable_line(name, build):
    """The stable line of an LGPL shared build for `build` (`9.0`), or None: the rule
    crates/tools/src/ffmpeg.rs applies (never a development build, nor another processor's)."""
    m = re.fullmatch(
        r"ffmpeg-n(?P<version>[0-9.]+)-(?P<build>latest|[0-9]+-g[0-9a-f]+)-"
        + re.escape(build)
        + r"-lgpl-shared-(?P<line>[0-9.]+)\.zip",
        name,
    )
    if not m:
        return None
    version, line = m["version"], m["line"]
    numeric = lambda v: v != "" and all(p.isdigit() for p in v.split("."))  # noqa: E731
    if not (numeric(version) and numeric(line)):
        return None
    if version != line and not version.startswith(line + "."):
        return None
    return line


def get(url, token=None):
    headers = {"User-Agent": AGENT}
    if token:
        headers["Authorization"] = f"Bearer {token}"
    return urllib.request.urlopen(urllib.request.Request(url, headers=headers), timeout=60)


def download(url, path):
    """`url` into `path`; its SHA-256."""
    sha = hashlib.sha256()
    with get(url) as resp, open(path, "wb") as out:
        while chunk := resp.read(1 << 20):
            sha.update(chunk)
            out.write(chunk)
    return sha.hexdigest()


def make(args):
    tag = args.tag
    m = re.fullmatch(r"autobuild-(\d{4})-(\d{2})-(\d{2})-\d{2}-\d{2}", tag)
    if not m:
        sys.exit(f"{tag}: not one of BtbN's dated releases (autobuild-YYYY-MM-DD-HH-MM)")
    day = datetime.date(int(m[1]), int(m[2]), int(m[3]))
    if (day + datetime.timedelta(days=1)).month == day.month:
        print(
            f"warning: {tag} isn't a month's last build; BtbN removes daily builds after about "
            "two weeks, and MDM can't install ffmpeg from this list after that",
            file=sys.stderr,
        )
    token = os.environ.get("GH_TOKEN") or os.environ.get("GITHUB_TOKEN")
    with get(f"https://api.github.com/repos/{REPO}/releases/tags/{tag}", token) as resp:
        release = json.load(resp)
    assets = {a["name"]: a for a in release["assets"]}
    if "checksums.sha256" not in assets:
        sys.exit(f"{tag} has no checksums.sha256")
    with get(assets["checksums.sha256"]["browser_download_url"]) as resp:
        published = {}
        for line in resp.read().decode().splitlines():
            parts = line.split()
            if len(parts) == 2:
                published[parts[1].lstrip("*")] = parts[0].lower()
    work = Path(args.work) if args.work else Path(tempfile.mkdtemp(prefix="ffmpeg-list-"))
    work.mkdir(parents=True, exist_ok=True)
    lines = []
    try:
        for os_name, arch, build in BUILDS:
            found = [(stable_line(n, build), n) for n in assets]
            found = [(tuple(int(p) for p in line.split(".")), n) for line, n in found if line]
            if not found:
                sys.exit(f"{tag} has no LGPL shared build for {build}")
            name = max(found)[1]
            asset = assets[name]
            url = asset["browser_download_url"]
            print(f"{os_name} {arch}: {name} ({asset['size'] / 1e6:.0f} MB)")
            sha = download(url, work / name)
            if published.get(name) != sha:
                sys.exit(f"{name}: SHA-256 {sha}, its release's checksums.sha256 says {published.get(name)}")
            digest = (asset.get("digest") or "").removeprefix("sha256:")
            if digest and digest != sha:
                sys.exit(f"{name}: SHA-256 {sha}, GitHub's digest says {digest}")
            version = f"{stable_line(name, build)}.{day:%Y%m%d}"
            lines.append(f"build {os_name} {arch} {version} {sha} {url}")
    finally:
        if not args.work:
            shutil.rmtree(work, ignore_errors=True)
    sequence = args.sequence or int(datetime.datetime.now(datetime.UTC).strftime("%Y%m%d%H%M"))
    out = Path(args.out) if args.out else LIST
    # The Mesa line stays as it was.
    kinds = existing(out)
    kinds["build"] = lines
    kinds["from-ffmpeg"] = [f"# From {REPO}, release {tag}."]
    write_list(out, kinds, sequence)
    print(f"wrote {out} (sequence {sequence}); review it, then sign it: ffmpeg_list.py sign")


def own_version(name, build):
    """The version MDM gives its own build named `name` for `build`
    (mdm-ffmpeg-9.1-20261203-win64.zip -> 9.1.20261203), or None: the rule
    crates/tools/src/ffmpeg.rs applies."""
    m = re.fullmatch(r"mdm-ffmpeg-(\d+)\.(\d+)(?:\.\d+)?-(\d{8})-" + re.escape(build) + r"\.zip", name)
    return f"{m[1]}.{m[2]}.{m[3]}" if m else None


def own(args):
    dist = Path(args.dist)
    lines = []
    for os_name, arch, build in OWN_BUILDS:
        found = [(own_version(p.name, build), p) for p in sorted(dist.glob(f"mdm-ffmpeg-*-{build}.zip"))]
        found = [(v, p) for v, p in found if v]
        if len(found) > 1:
            sys.exit(f"{dist}: more than one build for {build}: {', '.join(p.name for _, p in found)}")
        if not found:
            print(f"warning: {dist} has no build for {build}", file=sys.stderr)
            continue
        version, path = found[0]
        sha = hashlib.sha256(path.read_bytes()).hexdigest()
        url = f"https://github.com/{args.repo}/releases/download/{args.tag}/{path.name}"
        print(f"{os_name} {arch}: {path.name} ({path.stat().st_size / 1e6:.1f} MB)")
        lines.append(f"own {os_name} {arch} {version} {sha} {url}")
    if not lines:
        sys.exit(f"{dist} has no mdm-ffmpeg-*.zip")
    sequence = args.sequence or int(datetime.datetime.now(datetime.UTC).strftime("%Y%m%d%H%M"))
    out = Path(args.list)
    kinds = existing(out)
    if not kinds["build"]:
        sys.exit(f"{out} has no BtbN builds (what MDMs from before their own take): make it first")
    kinds["own"] = lines
    kinds["from-own"] = [f"# MDM's own from {args.repo}, release {args.tag}."]
    write_list(out, kinds, sequence)
    print(f"wrote {out} (sequence {sequence}); review it, then sign it: ffmpeg_list.py sign")


def seven_zip():
    """7-Zip's command-line program: on PATH, or in 7-Zip's own folder."""
    for name in ("7z", "7za"):
        found = shutil.which(name)
        if found:
            return found
    for base in (os.environ.get("ProgramFiles"), os.environ.get("ProgramFiles(x86)")):
        if base and (Path(base) / "7-Zip" / "7z.exe").is_file():
            return str(Path(base) / "7-Zip" / "7z.exe")
    sys.exit("7-Zip isn't installed (7z on PATH, or 7-Zip's folder): it unpacks Mesa's archive")


def mesa(args):
    tag = args.tag
    if not re.fullmatch(r"\d+(\.\d+)+", tag):
        sys.exit(f"{tag}: not a Mesa release of pal1000's (a version: 26.3.1; never a release candidate)")
    token = os.environ.get("GH_TOKEN") or os.environ.get("GITHUB_TOKEN")
    with get(f"https://api.github.com/repos/{MESA_REPO}/releases/tags/{tag}", token) as resp:
        release = json.load(resp)
    name = f"mesa3d-{tag}-release-msvc.7z"
    asset = next((a for a in release["assets"] if a["name"] == name), None)
    if asset is None:
        sys.exit(f"{MESA_REPO} {tag} has no {name}")
    digest = (asset.get("digest") or "").removeprefix("sha256:")
    if not re.fullmatch(r"[0-9a-f]{64}", digest):
        sys.exit(f"{name}: GitHub gives no SHA-256 digest for it, nothing to check it against")
    work = Path(args.work) if args.work else Path(tempfile.mkdtemp(prefix="mesa-list-"))
    work.mkdir(parents=True, exist_ok=True)
    lines = []
    try:
        url = asset["browser_download_url"]
        print(f"{name} ({asset['size'] / 1e6:.0f} MB)")
        archive = work / name
        sha = download(url, archive)
        if sha != digest:
            sys.exit(f"{name}: SHA-256 {sha}, GitHub's digest says {digest}")
        size = archive.stat().st_size
        if size != asset["size"]:
            sys.exit(f"{name}: {size} bytes, GitHub says {asset['size']}")
        for os_name, arch, files in MESA_BUILDS:
            out_dir = work / f"{os_name}-{arch}"
            out_dir.mkdir(exist_ok=True)
            members = [f.replace("/", "\\") for f in files]
            subprocess.run(
                [seven_zip(), "e", "-y", f"-o{out_dir}", str(archive), *members],
                check=True,
                stdout=subprocess.DEVNULL,
            )
            sums = []
            for f in files:
                got = out_dir / f.rsplit("/", 1)[-1]
                if not got.is_file():
                    sys.exit(f"{name} has no {f}")
                sums.append(f"{f}={hashlib.sha256(got.read_bytes()).hexdigest()}")
                print(f"  {f}: {got.stat().st_size / 1e6:.1f} MB")
            lines.append(f"mesa {os_name} {arch} {tag} {sha} {size} {url} " + " ".join(sums))
    finally:
        if not args.work:
            shutil.rmtree(work, ignore_errors=True)
    sequence = args.sequence or int(datetime.datetime.now(datetime.UTC).strftime("%Y%m%d%H%M"))
    out = Path(args.out) if args.out else LIST
    kinds = existing(out)
    if not kinds["build"]:
        sys.exit(f"{out} has no ffmpeg builds: make it first (ffmpeg_list.py make)")
    kinds["mesa"] = lines
    kinds["from-mesa"] = [f"# Mesa from {MESA_REPO}, release {tag}."]
    write_list(out, kinds, sequence)
    print(f"wrote {out} (sequence {sequence}); review it, then sign it: ffmpeg_list.py sign")


def gpg_path(path):
    """`path` as the gpg on PATH takes it: Git for Windows' gpg (MSYS) wants /c/... paths, which
    its own cygpath.exe beside it makes."""
    gpg = shutil.which("gpg")
    cygpath = Path(gpg).with_name("cygpath.exe") if gpg else None
    if os.name == "nt" and cygpath and cygpath.is_file():
        out = subprocess.run([str(cygpath), "-u", str(path)], capture_output=True, text=True, check=True)
        return out.stdout.strip()
    return str(path)


def sign(args):
    path = Path(args.list)
    sig = path.with_name(path.name + ".sig")
    subprocess.run(
        ["gpg", "--batch", "--yes", "--detach-sign", "--local-user", args.local_user,
         "--output", gpg_path(sig), gpg_path(path)],
        check=True,
    )
    print(f"signed: {sig}")
    verify(args)


def verify(args):
    path = Path(args.list)
    sig = path.with_name(path.name + ".sig")
    text = path.read_text(encoding="ascii")
    body = [l.strip() for l in text.splitlines() if l.strip() and not l.strip().startswith("#")]
    if not body or body[0].split() != FORMAT.split():
        sys.exit(f"{path}: not a list of ffmpeg builds ({FORMAT})")
    if not any(l.split()[0] == "sequence" for l in body):
        sys.exit(f"{path}: no sequence number")
    home = tempfile.mkdtemp(prefix="ffmpeg-list-gpg-")
    try:
        env = dict(os.environ, GNUPGHOME=gpg_path(home))
        subprocess.run(["gpg", "--batch", "--quiet", "--import", gpg_path(args.key)], env=env, check=True)
        ok = subprocess.run(["gpg", "--batch", "--verify", gpg_path(sig), gpg_path(path)], env=env)
    finally:
        shutil.rmtree(home, ignore_errors=True)
    if ok.returncode:
        sys.exit(f"{sig}: not a good signature by {args.key}")
    print(f"{path}: signed by {args.key}")


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = p.add_subparsers(dest="cmd", required=True)
    m = sub.add_parser("make", help="the list from one of BtbN's releases")
    m.add_argument("tag", help="BtbN's release, autobuild-YYYY-MM-DD-HH-MM")
    m.add_argument("--sequence", type=int, help="its sequence number (default: now, UTC)")
    m.add_argument("--out", help=f"where to write it (default: {LIST.relative_to(ROOT)})")
    m.add_argument("--work", help="keep the downloaded builds in this folder")
    m.set_defaults(run=make)
    me = sub.add_parser("mesa", help="the list's Mesa line from one of pal1000's releases")
    me.add_argument("tag", help="pal1000's release, a Mesa version (26.3.1)")
    me.add_argument("--sequence", type=int, help="its sequence number (default: now, UTC)")
    me.add_argument("--out", help=f"the list to write it in (default: {LIST.relative_to(ROOT)})")
    me.add_argument("--work", help="keep the downloaded archive and files in this folder")
    me.set_defaults(run=mesa)
    o = sub.add_parser("own", help="the list's lines for MDM's own builds (tools/ffmpeg)")
    o.add_argument("--dist", required=True, help="the folder holding the mdm-ffmpeg-*.zip")
    o.add_argument("--tag", required=True, help="MDM's release they are published with")
    o.add_argument("--repo", default=MDM_REPO, help=f"its repository (default: {MDM_REPO})")
    o.add_argument("--list", default=str(LIST), help="the list to write them in")
    o.add_argument("--sequence", type=int, help="its sequence number (default: now, UTC)")
    o.set_defaults(run=own)
    for name, run in (("sign", sign), ("verify", verify)):
        s = sub.add_parser(name)
        s.add_argument("--list", default=str(LIST))
        s.add_argument("--key", default=str(PINNED), help="the public key it must verify with")
        if name == "sign":
            s.add_argument("--local-user", default=FINGERPRINT, help="gpg's key to sign with")
        s.set_defaults(run=run)
    args = p.parse_args()
    args.run(args)


if __name__ == "__main__":
    main()
