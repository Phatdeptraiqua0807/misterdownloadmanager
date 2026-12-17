"""Checks, before a release is published, that every Windows program in it carries a code signature.

    python3 tools/release/check_signed.py <dist folder>
    python3 tools/release/check_signed.py --unsigned-ok

release.yml runs it in `publish` when the Windows files were signed through SignPath: every
MisterDownloadManager-*.exe in the folder, and every .exe inside its MisterDownloadManager-*.zip
files, must have an Authenticode signature (a PKCS#7 entry in the PE file's certificate table). SignPath's jobs
check the signatures themselves on Windows (.github/actions/signpath); this is the last check on
the files that are actually published, so an unsigned file that got there by any other way
(a stale or leftover artifact) stops the release. Whether the signature is valid is not checked
here (no Windows on this runner); a file without one fails. MDM's own ffmpeg builds
(mdm-ffmpeg-*.zip, ffmpeg.yml) aren't MDM's programs and aren't sent to SignPath: not checked.
That holds for the one the installers and zips bring too (ffmpeg/ffmpeg.zip inside them, #2350):
a zip, byte for byte the build the signed ffmpeg-builds.txt names, so its programs are signed
where it is built (anefzaoui/mdm-ffmpeg) or not at all; signing them here would make it another
file than the list names.

`--unsigned-ok` is `publish`'s check when the Windows files were built without SignPath: on MDM's
own repository (GITHUB_REPOSITORY) they are published only when the maintainer chose an unsigned
release, the repository variable RELEASE_SIGNING set to `off` (in the step's environment); a
fork or a copy of the repository publishes them as before. Tests: tools/release/tests.
"""

import os
import pathlib
import struct
import sys
import zipfile

WIN_CERT_TYPE_PKCS_SIGNED_DATA = 0x0002
MDM_REPOSITORY = "anefzaoui/misterdownloadmanager"


def unsigned_ok(repository: str, release_signing: str) -> tuple[bool, str]:
    """Whether Windows files built without SignPath may be published, and why."""
    if repository != MDM_REPOSITORY:
        return True, f"{repository or 'this repository'} isn't MDM's own: built without SignPath, as before"
    if release_signing == "off":
        return True, "the repository variable RELEASE_SIGNING is off: an unsigned release, as chosen"
    return False, ("the Windows files were built without SignPath, and the repository variable "
                   "RELEASE_SIGNING isn't off: nothing unsigned is published from MDM's repository "
                   "(set the SIGNPATH_API_TOKEN secret, or RELEASE_SIGNING=off for an unsigned release)")


def signed(data: bytes) -> bool:
    """Whether a PE file's certificate table holds a PKCS#7 signature."""
    if len(data) < 0x40 or data[:2] != b"MZ":
        raise ValueError("not a PE file")
    pe = struct.unpack_from("<I", data, 0x3C)[0]
    if data[pe : pe + 4] != b"PE\0\0":
        raise ValueError("not a PE file")
    optional = pe + 24
    magic = struct.unpack_from("<H", data, optional)[0]
    directories = optional + {0x10B: 96, 0x20B: 112}[magic]
    # The certificate table is data directory 4; its address is a file offset.
    offset, size = struct.unpack_from("<II", data, directories + 4 * 8)
    if not offset or size < 8 or offset + size > len(data):
        return False
    length, _revision, kind = struct.unpack_from("<IHH", data, offset)
    return kind == WIN_CERT_TYPE_PKCS_SIGNED_DATA and 8 < length <= size


def main() -> int:
    if sys.argv[1:] == ["--unsigned-ok"]:
        ok, why = unsigned_ok(os.environ.get("GITHUB_REPOSITORY", ""), os.environ.get("RELEASE_SIGNING", ""))
        if ok:
            print(f"::warning::Unsigned Windows files are published: {why}.")
            return 0
        print(f"error: {why}", file=sys.stderr)
        return 1
    dist = pathlib.Path(sys.argv[1])
    checked, unsigned = 0, []
    for path in sorted(dist.iterdir()):
        if path.suffix.lower() == ".exe" and path.name.startswith("MisterDownloadManager-"):
            checked += 1
            if not signed(path.read_bytes()):
                unsigned.append(path.name)
        elif path.suffix.lower() == ".zip" and path.name.startswith("MisterDownloadManager-"):
            with zipfile.ZipFile(path) as z:
                for entry in z.namelist():
                    if entry.lower().endswith(".exe"):
                        checked += 1
                        if not signed(z.read(entry)):
                            unsigned.append(f"{path.name}: {entry}")
    for name in unsigned:
        print(f"not signed: {name}", file=sys.stderr)
    print(f"{checked} Windows programs checked, {len(unsigned)} without a signature")
    if not checked:
        print("no Windows program found", file=sys.stderr)
        return 1
    return 1 if unsigned else 0


if __name__ == "__main__":
    sys.exit(main())
