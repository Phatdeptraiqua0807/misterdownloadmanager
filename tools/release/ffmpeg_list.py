"""MDM's list of the ffmpeg builds it installs (crates/tools/src/ffmpeg.rs), of Mesa's
software renderer it offers where no graphics card draws (crates/tools/src/mesa.rs, #476), and
of the yt-dlp (with QuickJS) its Windows 7 build installs (crates/tools/src/win7.rs).

MDM installs its own ffmpeg build (#2316, the list's `own` lines: built from FFmpeg's signed
release source with only what MDM uses, and published, by github.com/anefzaoui/mdm-ffmpeg), and
MDMs from before it BtbN's builds (github.com/BtbN/FFmpeg-Builds, the `build` lines), but only
when the zip's SHA-256 is in this list, signed with MDM's release key. Nothing a release says is
trusted on its own: the list is made from builds downloaded (or built) and hashed here. Mesa's llvmpipe the
same way, from MDM's own build of it (github.com/anefzaoui/mesa-dist-win: pal1000's mesa-dist-win,
MIT, made to build llvmpipe alone, one archive per processor): each archive's SHA-256 and size,
and the SHA-256 of each file MDM takes from it. Windows 7's yt-dlp the same way, from the
maintainer's own builds for Windows 7 (github.com/anefzaoui/mdm-win7-helpers): yt-dlp's own
Windows builds no longer start there, and those aren't signed by yt-dlp's key, so MDM takes them
only as this list names them.

    python tools/release/ffmpeg_list.py make autobuild-2026-10-31-12-59
    python tools/release/ffmpeg_list.py mesa mdm-26.3.1-1
    python tools/release/ffmpeg_list.py ytdlp-win7 yt-dlp-2026.12.06
    python tools/release/ffmpeg_list.py own 9.1-20261207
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
mesa TAG   Downloads, from MDM's Mesa build's release TAG (mdm-<Mesa version>-<build>,
           mdm-26.3.1-1), each processor's archive (mesa-llvmpipe-<version>-<x64|x86>.7z),
           checks it against GitHub's own digest of it and against the release's SHA256SUMS.txt
           (any difference, or no digest, stops here), takes its OpenGL files out with 7-Zip (7z
           on PATH, or 7-Zip's own folder), hashes them (and checks them against SHA256SUMS.txt
           too), and writes the list's Mesa lines, one per processor, with a new sequence number
           (its ffmpeg lines kept). MDM offers what these lines name: a new Mesa is a new list,
           nothing in MDM itself.
ytdlp-win7 TAG
           Downloads anefzaoui/mdm-win7-helpers' release TAG (yt-dlp-<version>; a nightly,
           yt-dlp-nightly-<version>, only with --pre-release): each program file it has (.exe,
           .dll; `<name>_x86.<ext>` is 32-bit Windows' `<name>.<ext>`, the others 64-bit's), each
           checked against the release's SHA256SUMS.txt, GitHub's own digest and size, and GitHub's
           build attestation (gh attestation verify, when gh is installed; --no-attestation to
           skip it): any difference stops here, as does a file of a kind it doesn't know. Writes
           the list's `helper` lines, one per file, for each processor (yt-dlp.exe required,
           qjs.exe, QuickJS-NG for YouTube, and whatever else the release brings, all installed
           side by side), with a new sequence number (the other lines kept). A new release of it
           is a new list, nothing in MDM itself: run it again.
own TAG    The list's `own` lines, for MDM's own ffmpeg: anefzaoui/mdm-ffmpeg's release TAG
           (<ffmpeg major.minor>-<build>, 9.1-20261207), each of its archives (Windows' zips,
           mdm-ffmpeg-<version>-<build>-<win64|winarm64|win32>.zip, and Linux's and macOS's
           tar.xz, ...-<linux-x86_64|linux-aarch64|macos-x86_64|macos-arm64>.tar.xz) downloaded and checked
           against the release's SHA256SUMS.txt, GitHub's own digest, and GitHub's build
           attestation (gh attestation verify, when gh is installed; --no-attestation to skip it):
           any difference stops here. Writes one line per processor with a new sequence number
           (the `build`, Mesa and `helper` lines kept). A new release there is a new list,
           nothing in MDM itself: run it again, review, commit.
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
# Windows 7's yt-dlp: the maintainer's builds (PyInstaller on a Python patched for Windows 7, and
# QuickJS-NG), the `helper` lines: `helper <tool> <os> <arch> <version> <name> <sha256> <size>
# <address>`, one per file, every file of a tool, system and processor installed side by side
# under its `name`. `windows7` is the system MDM's Windows 7 build takes helpers for
# (crates/tools/src/lib.rs's OS). A kind of line MDMs from before it pass over: the list's format
# stays `mdm-ffmpeg-builds 1`, which every MDM that reads the list reads.
WIN7_REPO = "anefzaoui/mdm-win7-helpers"
WIN7_TOOL = "yt-dlp"
WIN7_OS = "windows7"
# The files of a release that aren't programs: checked by SHA256SUMS.txt, not installed.
WIN7_DOCS = (".txt", ".md", ".json")
# (system, processor) as Rust names them, and BtbN's name for that build.
BUILDS = [("windows", "x86_64", "win64"), ("windows", "aarch64", "winarm64")]
# (system, processor) as Rust names them, and the name of MDM's own build for it: a zip for
# Windows, a tar.xz for Linux (static, any distribution) and macOS 11 and later. An MDM from
# before the Linux and macOS lines passes over them (it looks up its own system's line only).
OWN_BUILDS = [("windows", "x86_64", "win64"), ("windows", "aarch64", "winarm64"),
              ("windows", "x86", "win32"), ("linux", "x86_64", "linux-x86_64"),
              ("linux", "aarch64", "linux-aarch64"), ("macos", "x86_64", "macos-x86_64"),
              ("macos", "aarch64", "macos-arm64")]
MDM_REPO = "anefzaoui/misterdownloadmanager"
# MDM's own ffmpeg builds (`own` lines): built and published there.
OWN_REPO = "anefzaoui/mdm-ffmpeg"
AGENT = "mdm-ffmpeg-list"
# MDM's own build of Mesa's llvmpipe: pal1000's mesa-dist-win (MIT, its credit kept), made to
# build llvmpipe alone, for Windows 7 and later, one archive per processor
# (mesa-llvmpipe-<version>-<x64|x86>.7z, with Mesa's, LLVM's and mesa-dist-win's licences in it).
MESA_REPO = "anefzaoui/mesa-dist-win"
# (system, processor) as Rust names them, the archive's name for it, and the files MDM takes from
# that archive, opengl32.dll first (the one MDM loads; the other sits beside it). No ARM64 build.
# The 32-bit one is for the 32-bit builds, Windows 7's above all (#2651: OpenGL is its only way to
# draw, so llvmpipe is its only way out).
MESA_BUILDS = [
    ("windows", "x86_64", "x64", ["x64/opengl32.dll", "x64/libgallium_wgl.dll"]),
    ("windows", "x86", "x86", ["x86/opengl32.dll", "x86/libgallium_wgl.dll"]),
]
HEADER = (
    "# The ffmpeg builds Mister Download Manager installs: its own (`own` lines, built by\n"
    "# github.com/anefzaoui/mdm-ffmpeg), else BtbN's LGPL shared builds (`build` lines, what\n"
    "# MDMs from before their own take), each hashed by tools/release/ffmpeg_list.py. MDM installs one\n"
    "# only when this list carries MDM's release key's signature (ffmpeg-builds.txt.sig) and\n"
    "# the zip's SHA-256 is the one below, and never takes a list older than one it has seen.\n"
    "# The `mesa` lines: Mesa's software renderer (llvmpipe), which MDM offers where no graphics\n"
    "# card draws, checked the same way, archive and files (ffmpeg_list.py mesa).\n"
    "# The `helper` lines: the yt-dlp (and QuickJS) MDM's Windows 7 build installs, one line per\n"
    "# file, each file's SHA-256 and size (ffmpeg_list.py ytdlp-win7).\n"
)


def existing(path):
    """The list at `path`'s lines by kind (`build`, `own`, `mesa`, `helper`) and its "From" notes,
    if it exists."""
    kinds = {"build": [], "own": [], "mesa": [], "helper": [], "from-ffmpeg": [], "from-own": [],
             "from-mesa": [], "from-helper": []}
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
        elif line.startswith("# Windows 7's yt-dlp from "):
            kinds["from-helper"].append(line)
        elif line.split(" ", 1)[0] in ("build", "own", "mesa", "helper"):
            kinds[line.split(" ", 1)[0]].append(line)
    return kinds


def write_list(out, kinds, sequence):
    text = (
        HEADER
        + "".join(
            n + "\n"
            for n in kinds["from-ffmpeg"] + kinds["from-own"] + kinds["from-mesa"]
            + kinds["from-helper"]
        )
        + f"{FORMAT}\n"
        + f"sequence {sequence}\n"
        + "".join(
            line + "\n"
            for line in kinds["build"] + kinds["own"] + kinds["mesa"] + kinds["helper"]
        )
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


def own_archive(build):
    """The archive MDM's own build for `build` comes in: a zip on Windows, else a tar.xz."""
    return ".zip" if build.startswith("win") else ".tar.xz"


def own_version(name, build):
    """The version MDM gives its own build named `name` for `build`
    (mdm-ffmpeg-9.1-20261203-win64.zip -> 9.1.20261203, mdm-ffmpeg-9.1-20261203-linux-x86_64.tar.xz
    -> 9.1.20261203), or None: the rule crates/tools/src/ffmpeg.rs applies."""
    m = re.fullmatch(r"mdm-ffmpeg-(\d+)\.(\d+)(?:\.\d+)?-(\d{8})-" + re.escape(build + own_archive(build)), name)
    return f"{m[1]}.{m[2]}.{m[3]}" if m else None


def own(args):
    tag = args.tag
    if not re.fullmatch(r"\d+\.\d+-\d{8}", tag):
        sys.exit(f"{tag}: not a release of {OWN_REPO} (<ffmpeg major.minor>-<YYYYMMDD>)")
    token = os.environ.get("GH_TOKEN") or os.environ.get("GITHUB_TOKEN")
    with get(f"https://api.github.com/repos/{OWN_REPO}/releases/tags/{tag}", token) as resp:
        release = json.load(resp)
    if release.get("draft") or release.get("prerelease"):
        sys.exit(f"{OWN_REPO} {tag} is a draft or a pre-release")
    assets = {a["name"]: a for a in release["assets"]}
    if "SHA256SUMS.txt" not in assets:
        sys.exit(f"{OWN_REPO} {tag} has no SHA256SUMS.txt")
    with get(assets["SHA256SUMS.txt"]["browser_download_url"]) as resp:
        published = {}
        for line in resp.read().decode().splitlines():
            parts = line.split()
            if len(parts) == 2:
                published[parts[1].lstrip("*")] = parts[0].lower()
    work = Path(args.work) if args.work else Path(tempfile.mkdtemp(prefix="ffmpeg-own-"))
    work.mkdir(parents=True, exist_ok=True)
    lines = []
    try:
        for os_name, arch, build in OWN_BUILDS:
            name = f"mdm-ffmpeg-{tag}-{build}{own_archive(build)}"
            version = own_version(name, build)
            if name not in assets or not version:
                sys.exit(f"{OWN_REPO} {tag} has no {name}")
            asset = assets[name]
            print(f"{os_name} {arch}: {name} ({asset['size'] / 1e6:.1f} MB)")
            got = work / name
            sha = download(asset["browser_download_url"], got)
            if published.get(name) != sha:
                sys.exit(f"{name}: SHA-256 {sha}, its release's SHA256SUMS.txt says {published.get(name)}")
            digest = (asset.get("digest") or "").removeprefix("sha256:")
            if digest != sha:
                sys.exit(f"{name}: SHA-256 {sha}, GitHub's digest says {digest or 'nothing'}")
            if got.stat().st_size != asset["size"]:
                sys.exit(f"{name}: {got.stat().st_size} bytes, GitHub says {asset['size']}")
            if args.attestation:
                ok = attested(got, OWN_REPO)
                if ok is None:
                    sys.exit("gh isn't installed: it checks GitHub's build attestation (--no-attestation to skip)")
                if not ok:
                    sys.exit(f"{name}: GitHub's attestation doesn't say {OWN_REPO}'s workflow built it")
            lines.append(f"own {os_name} {arch} {version} {sha} {asset['browser_download_url']}")
    finally:
        if not args.work:
            shutil.rmtree(work, ignore_errors=True)
    sequence = args.sequence or int(datetime.datetime.now(datetime.UTC).strftime("%Y%m%d%H%M"))
    out = Path(args.list)
    kinds = existing(out)
    if not kinds["build"]:
        sys.exit(f"{out} has no BtbN builds (what MDMs from before their own take): make it first")
    kinds["own"] = lines
    kinds["from-own"] = [f"# MDM's own from {OWN_REPO}, release {tag}."]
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


def sha256sums(text):
    """A SHA256SUMS.txt's names (paths as written, `/` or `\\`, a leading `*` dropped) and their
    SHA-256s."""
    sums = {}
    for line in text.splitlines():
        parts = line.split()
        if len(parts) == 2 and re.fullmatch(r"[0-9a-fA-F]{64}", parts[0]):
            sums[parts[1].lstrip("*").replace("\\", "/")] = parts[0].lower()
    return sums


def mesa(args):
    tag = args.tag
    m = re.fullmatch(r"mdm-(?P<version>\d+(?:\.\d+)+)-(?P<build>[1-9]\d*)", tag)
    if not m:
        sys.exit(f"{tag}: not one of MDM's Mesa releases (mdm-<Mesa version>-<build>: mdm-26.3.1-1)")
    version = m["version"]
    if m["build"] != "1":
        # The list's version is Mesa's: an MDM that has this version keeps the one it has.
        print(
            f"warning: {tag} rebuilds Mesa {version}; MDMs that installed {version} already keep "
            "theirs, only new installs take this one",
            file=sys.stderr,
        )
    token = os.environ.get("GH_TOKEN") or os.environ.get("GITHUB_TOKEN")
    with get(f"https://api.github.com/repos/{MESA_REPO}/releases/tags/{tag}", token) as resp:
        release = json.load(resp)
    assets = {a["name"]: a for a in release["assets"]}
    if "SHA256SUMS.txt" not in assets:
        sys.exit(f"{MESA_REPO} {tag} has no SHA256SUMS.txt")
    with get(assets["SHA256SUMS.txt"]["browser_download_url"]) as resp:
        published = sha256sums(resp.read().decode("utf-8"))
    work = Path(args.work) if args.work else Path(tempfile.mkdtemp(prefix="mesa-list-"))
    work.mkdir(parents=True, exist_ok=True)
    lines = []
    try:
        for os_name, arch, build, files in MESA_BUILDS:
            name = f"mesa-llvmpipe-{version}-{build}.7z"
            asset = assets.get(name)
            if asset is None:
                sys.exit(f"{MESA_REPO} {tag} has no {name}")
            digest = (asset.get("digest") or "").removeprefix("sha256:")
            if not re.fullmatch(r"[0-9a-f]{64}", digest):
                sys.exit(f"{name}: GitHub gives no SHA-256 digest for it, nothing to check it against")
            url = asset["browser_download_url"]
            print(f"{os_name} {arch}: {name} ({asset['size'] / 1e6:.1f} MB)")
            archive = work / name
            sha = download(url, archive)
            if sha != digest:
                sys.exit(f"{name}: SHA-256 {sha}, GitHub's digest says {digest}")
            if published.get(name) != sha:
                sys.exit(f"{name}: SHA-256 {sha}, its release's SHA256SUMS.txt says {published.get(name)}")
            size = archive.stat().st_size
            if size != asset["size"]:
                sys.exit(f"{name}: {size} bytes, GitHub says {asset['size']}")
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
                file_sha = hashlib.sha256(got.read_bytes()).hexdigest()
                if f in published and published[f] != file_sha:
                    sys.exit(f"{name}: {f}'s SHA-256 is {file_sha}, SHA256SUMS.txt says {published[f]}")
                sums.append(f"{f}={file_sha}")
                print(f"  {f}: {got.stat().st_size / 1e6:.1f} MB")
            lines.append(f"mesa {os_name} {arch} {version} {sha} {size} {url} " + " ".join(sums))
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


def win7_file(asset):
    """What a program file of a mdm-win7-helpers release is: (processor, the name it is installed
    under), `yt-dlp_x86.exe` -> ("x86", "yt-dlp.exe"), `qjs.exe` -> ("x86_64", "qjs.exe"); None for
    a document (checked, not installed). Anything else stops the script: a file of a new kind is
    looked at before MDM installs it."""
    if asset.lower().endswith(WIN7_DOCS):
        return None
    m = re.fullmatch(r"(?P<stem>[A-Za-z0-9][A-Za-z0-9._-]*?)(?P<x86>_x86)?(?P<ext>\.exe|\.dll)",
                     asset, re.IGNORECASE)
    if not m:
        sys.exit(f"{asset}: neither a program (.exe, .dll) nor a document: teach this script what it is")
    # Windows' device names stay devices whatever their extension (con.exe is CON).
    devices = {"CON", "PRN", "AUX", "NUL"} | {f"{d}{n}" for d in ("COM", "LPT") for n in range(10)}
    if m["stem"].split(".")[0].upper() in devices:
        sys.exit(f"{asset}: a name Windows keeps for a device")
    return ("x86" if m["x86"] else "x86_64"), m["stem"] + m["ext"]


def attested(path, repo):
    """Whether GitHub's attestation says `repo`'s own workflow built the file at `path` (gh
    attestation verify, which checks it with Sigstore). None: gh isn't installed."""
    gh = shutil.which("gh")
    if not gh:
        return None
    done = subprocess.run([gh, "attestation", "verify", str(path), "-R", repo],
                          stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
    if done.returncode:
        print(done.stderr.strip(), file=sys.stderr)
    return done.returncode == 0


def ytdlp_win7(args):
    tag = args.tag
    m = re.fullmatch(r"yt-dlp-(?P<nightly>nightly-)?(?P<version>\d+(\.\d+)+)", tag)
    if not m:
        sys.exit(f"{tag}: not a yt-dlp release of {WIN7_REPO} (yt-dlp-<version>)")
    if m["nightly"] and not args.pre_release:
        sys.exit(f"{tag} is a nightly: name it with --pre-release to list it all the same")
    version = m["version"]
    token = os.environ.get("GH_TOKEN") or os.environ.get("GITHUB_TOKEN")
    with get(f"https://api.github.com/repos/{WIN7_REPO}/releases/tags/{tag}", token) as resp:
        release = json.load(resp)
    if release.get("draft") or (release.get("prerelease") and not args.pre_release):
        sys.exit(f"{tag} is a draft or a pre-release: --pre-release to list it all the same")
    assets = {a["name"]: a for a in release["assets"]}
    if "SHA256SUMS.txt" not in assets:
        sys.exit(f"{tag} has no SHA256SUMS.txt")
    with get(assets["SHA256SUMS.txt"]["browser_download_url"]) as resp:
        published = {}
        for line in resp.read().decode().splitlines():
            parts = line.split()
            if len(parts) == 2:
                published[parts[1].lstrip("*")] = parts[0].lower()
    work = Path(args.work) if args.work else Path(tempfile.mkdtemp(prefix="win7-list-"))
    work.mkdir(parents=True, exist_ok=True)
    lines = {}
    try:
        for name in sorted(assets):
            if name == "SHA256SUMS.txt":
                continue
            asset = assets[name]
            what = win7_file(name)
            got = work / name
            sha = download(asset["browser_download_url"], got)
            size = got.stat().st_size
            print(f"{name}: {size / 1e6:.1f} MB" + ("" if what else " (a document, not installed)"))
            if published.get(name) != sha:
                sys.exit(f"{name}: SHA-256 {sha}, the release's SHA256SUMS.txt says {published.get(name)}")
            digest = (asset.get("digest") or "").removeprefix("sha256:")
            if digest != sha:
                sys.exit(f"{name}: SHA-256 {sha}, GitHub's digest says {digest or 'nothing'}")
            if size != asset["size"]:
                sys.exit(f"{name}: {size} bytes, GitHub says {asset['size']}")
            if name == "BUILD-INPUTS.json":
                said = json.loads(got.read_text(encoding="utf-8")).get("yt_dlp", {}).get("version")
                if said and said != version:
                    sys.exit(f"{name} says yt-dlp {said}, the release's tag {version}")
            if not what:
                continue
            if args.attestation:
                ok = attested(got, WIN7_REPO)
                if ok is None:
                    sys.exit("gh isn't installed: it checks GitHub's build attestation (--no-attestation to skip)")
                if not ok:
                    sys.exit(f"{name}: GitHub's attestation doesn't say {WIN7_REPO}'s workflow built it")
            arch, installed = what
            mine = lines.setdefault(arch, {})
            if installed.lower() in (n.lower() for n in mine):
                sys.exit(f"{name}: two files installed as {installed} for {arch}")
            mine[installed] = (
                f"helper {WIN7_TOOL} {WIN7_OS} {arch} {version} {installed} {sha} {size} "
                + asset["browser_download_url"]
            )
    finally:
        if not args.work:
            shutil.rmtree(work, ignore_errors=True)
    for arch in ("x86_64", "x86"):
        names = lines.get(arch, {})
        if "yt-dlp.exe" not in names:
            sys.exit(f"{tag} has no yt-dlp for {arch}")
        if "qjs.exe" not in names:
            print(f"warning: {tag} has no QuickJS for {arch}: YouTube needs one", file=sys.stderr)
    sequence = args.sequence or int(datetime.datetime.now(datetime.UTC).strftime("%Y%m%d%H%M"))
    out = Path(args.out) if args.out else LIST
    kinds = existing(out)
    if not kinds["build"]:
        sys.exit(f"{out} has no ffmpeg builds: make it first (ffmpeg_list.py make)")
    # yt-dlp first, then the rest by name: a stable order, so a new list's diff shows what changed.
    order = lambda n: (n != "yt-dlp.exe", n.lower())  # noqa: E731
    kinds["helper"] = [lines[a][n] for a in ("x86_64", "x86") for n in sorted(lines[a], key=order)]
    kinds["from-helper"] = [f"# Windows 7's yt-dlp from {WIN7_REPO}, release {tag}."]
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
    me = sub.add_parser("mesa", help="the list's Mesa lines from one of MDM's Mesa releases")
    me.add_argument("tag", help=f"{MESA_REPO}'s release, mdm-<Mesa version>-<build> (mdm-26.3.1-1)")
    me.add_argument("--sequence", type=int, help="its sequence number (default: now, UTC)")
    me.add_argument("--out", help=f"the list to write them in (default: {LIST.relative_to(ROOT)})")
    me.add_argument("--work", help="keep the downloaded archives and files in this folder")
    me.set_defaults(run=mesa)
    w = sub.add_parser("ytdlp-win7", help=f"the list's lines for Windows 7's yt-dlp ({WIN7_REPO})")
    w.add_argument("tag", help=f"{WIN7_REPO}'s release, yt-dlp-<version>")
    w.add_argument("--pre-release", action="store_true", help="list a nightly (a pre-release) too")
    w.add_argument("--no-attestation", dest="attestation", action="store_false",
                   help="don't check GitHub's build attestation (gh attestation verify)")
    w.add_argument("--sequence", type=int, help="its sequence number (default: now, UTC)")
    w.add_argument("--out", help=f"the list to write them in (default: {LIST.relative_to(ROOT)})")
    w.add_argument("--work", help="keep the downloaded files in this folder")
    w.set_defaults(run=ytdlp_win7)
    o = sub.add_parser("own", help=f"the list's lines for MDM's own ffmpeg, from {OWN_REPO}")
    o.add_argument("tag", help=f"{OWN_REPO}'s release, <ffmpeg major.minor>-<YYYYMMDD>")
    o.add_argument("--list", default=str(LIST), help="the list to write them in")
    o.add_argument("--sequence", type=int, help="its sequence number (default: now, UTC)")
    o.add_argument("--work", help="keep the downloaded zips in this folder")
    o.add_argument("--no-attestation", dest="attestation", action="store_false",
                   help="don't check GitHub's build attestation (gh)")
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
