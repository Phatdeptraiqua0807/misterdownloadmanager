"""The fonts for the scripts Archivo doesn't write (Arabic, Cyrillic, Devanagari, Bengali, Thai,
Chinese, Japanese, Korean), self-hosted in website/vendor/fonts/ and loaded only on the pages of
the languages that use them (sitei18n.localize puts the language's stylesheet in its pages' heads).

    python tools/website/fonts.py fetch     # download them again from Google Fonts (by hand, rarely)
    python tools/website/fonts.py css       # write the stylesheets again (after changing SCRIPTS)
    python tools/website/fonts.py sizes     # what a page in each language may download

All of them are under the SIL Open Font License 1.1; each family's OFL.txt (from google/fonts)
sits beside its files. Each script's faces share one family name, "MDM Script", told apart by
weight: a reading weight (up to 749: text, bold in text, buttons) and a title weight (750 and up:
headings, field names, the big figures). styles.css puts "MDM Script" right after Archivo, so
Latin letters and digits stay Archivo's in every language and only the script's own letters come
from here. Each file is Google's own slice of the font (`unicode-range`): a browser downloads a
file only when the page has a character in it, so a Chinese, Japanese or Korean page loads only
the few slices its text uses, never the whole font.

build.py never fetches: the site builds from what is committed here.
"""
from __future__ import annotations

import json
import re
import sys
import urllib.parse
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DIR = ROOT / "website" / "vendor" / "fonts"
UA = ("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) "
      "Chrome/131.0.0.0 Safari/537.36")

# A face: (Google Fonts family, the axis request, the slices kept ("cjk": Google's numbered
# slices), the weights it answers for here, whether it is the title face, its size-adjust: how big
# its letters are set against Archivo's at the same font size, tuned by eye per script). One file
# may be two faces: the reading weights at their size, the title weights smaller (Devanagari,
# Bengali and Thai titles stand much taller than Archivo's condensed ones at the same size).
Face = tuple[str, str, tuple[str, ...], str, bool, str]

# The owner's choices (website plan for 0.6, 2026-12-05).
SCRIPTS: dict[str, dict] = {
    "arabic": {"langs": ("ar", "fa"), "faces": [
        ("IBM Plex Sans Arabic", "wght@400", ("arabic",), "100 549", False, "104%"),
        ("IBM Plex Sans Arabic", "wght@600", ("arabic",), "550 749", False, "104%"),
        ("Noto Kufi Arabic", "wght@700..900", ("arabic",), "750 1000", True, "80%"),
    ]},
    "cyrillic": {"langs": ("ru", "uk"), "faces": [
        ("Inter", "wght@400..600", ("cyrillic", "cyrillic-ext"), "100 749", False, "100%"),
        ("Oswald", "wght@600..700", ("cyrillic", "cyrillic-ext"), "750 1000", True, "100%"),
    ]},
    "devanagari": {"langs": ("hi",), "faces": [
        ("Noto Sans Devanagari", "wght@400..700", ("devanagari",), "100 749", False, "100%"),
        ("Noto Sans Devanagari", "wght@400..700", ("devanagari",), "750 1000", True, "86%"),
    ]},
    "bengali": {"langs": ("bn",), "faces": [
        ("Noto Sans Bengali", "wght@400..700", ("bengali",), "100 749", False, "100%"),
        ("Noto Sans Bengali", "wght@400..700", ("bengali",), "750 1000", True, "84%"),
    ]},
    "thai": {"langs": ("th",), "faces": [
        ("Noto Sans Thai", "wght@400..700", ("thai",), "100 749", False, "100%"),
        ("Noto Sans Thai", "wght@400..700", ("thai",), "750 1000", True, "88%"),
    ]},
    "sc": {"langs": ("zh-hans",), "faces": [
        ("Noto Sans SC", "wght@400..700", ("cjk",), "100 1000", False, "100%"),
    ]},
    "jp": {"langs": ("ja",), "faces": [
        ("Noto Sans JP", "wght@400..700", ("cjk",), "100 1000", False, "100%"),
    ]},
    "kr": {"langs": ("ko",), "faces": [
        ("Noto Sans KR", "wght@400..700", ("cjk",), "100 1000", False, "100%"),
    ]},
}

# The title face's file a page asks for before its stylesheet finds it (the page's headings),
# per script; none for Chinese, Japanese and Korean (which slices a page needs depends on its text).
PRELOAD_SUBSET = {"arabic": "arabic", "cyrillic": "cyrillic", "devanagari": "devanagari",
                  "bengali": "bengali", "thai": "thai"}


def slug(family: str) -> str:
    return family.lower().replace(" ", "")


def css_name(script: str) -> str:
    return f"/vendor/fonts/{script}.css"


def script_of(lang: str) -> str | None:
    for script, s in SCRIPTS.items():
        if lang in s["langs"]:
            return script
    return None


def get(url: str) -> bytes:
    req = urllib.request.Request(url, headers={"User-Agent": UA})
    with urllib.request.urlopen(req, timeout=60) as r:
        return r.read()


# A face in Google's stylesheet: its slice's name in a comment before it (latin, arabic, ...), or,
# for Chinese, Japanese and Korean, no comment and the slice's number in the file's name.
BLOCK = re.compile(r"(?:/\*\s*([^*]+?)\s*\*/\s*)?@font-face\s*\{(.*?)\}", re.S)


def google_faces(family: str, axes: str) -> list[tuple[str, str, str]]:
    """(slice, file URL, unicode-range) for each of Google's slices of `family`."""
    q = urllib.parse.quote_plus(family) + ":" + axes
    css = get(f"https://fonts.googleapis.com/css2?family={q}&display=swap").decode("utf-8")
    out = []
    for name, body in BLOCK.findall(css):
        url = re.search(r"url\((https://fonts\.gstatic\.com/[^)]+\.woff2)\)", body)
        rng = re.search(r"unicode-range:\s*([^;]+);", body)
        if url and rng:
            num = re.search(r"\.(\d+)\.woff2$", url.group(1))
            out.append((name or (num.group(1) if num else ""), url.group(1), rng.group(1).strip()))
    return out


def tag_of(axes: str) -> str:
    return axes.split("@", 1)[1].replace("..", "-").replace(";", "+")


def fetch() -> None:
    """Google's files for every face of SCRIPTS, their slices' ranges in faces.json, the OFL texts;
    then the stylesheets (css())."""
    DIR.mkdir(parents=True, exist_ok=True)
    manifest: dict[str, list[list[str]]] = {}
    licences = set()
    for script, s in SCRIPTS.items():
        for family, axes, keep, *_ in s["faces"]:
            fdir = DIR / slug(family)
            fdir.mkdir(exist_ok=True)
            licences.add(family)
            if f"{family}:{axes}" in manifest:
                continue  # the same file, a second face (another weight range, another size)
            got = manifest.setdefault(f"{family}:{axes}", [])
            for name, url, rng in google_faces(family, axes):
                if not ((name.isdigit() and "cjk" in keep) or name in keep):
                    continue
                file = f"{name}-{tag_of(axes)}.woff2"
                data = get(url)
                if data[:4] != b"wOF2":
                    sys.exit(f"{family} {name}: not a WOFF2 file ({url})")
                (fdir / file).write_bytes(data)
                got.append([file, rng])
            if not got:
                sys.exit(f"{family} ({axes}): Google sent none of the slices {keep}; try again")
            print(f"{script}: {family} ({axes}): {len(got)} file(s)")
    (DIR / "faces.json").write_text(json.dumps(manifest, indent=1) + "\n", "utf-8", newline="\n")
    for family in sorted(licences):
        text = get(f"https://raw.githubusercontent.com/google/fonts/main/ofl/{slug(family)}/OFL.txt")
        (DIR / slug(family) / "OFL.txt").write_bytes(text.replace(b"\r\n", b"\n"))
    css()


def css() -> None:
    """website/vendor/fonts/<script>.css from faces.json and SCRIPTS (weights, size-adjust)."""
    manifest = json.loads((DIR / "faces.json").read_text("utf-8"))
    for script, s in SCRIPTS.items():
        rules = [f"/* {', '.join(s['langs'])}: written by tools/website/fonts.py; don't edit. */"]
        for family, axes, _keep, weights, _title, adjust in s["faces"]:
            for file, rng in manifest[f"{family}:{axes}"]:
                rules.append(
                    '@font-face { font-family: "MDM Script"; '
                    f'src: url("/vendor/fonts/{slug(family)}/{file}") format("woff2"); '
                    f"font-weight: {weights}; font-style: normal; font-display: swap; "
                    + (f"size-adjust: {adjust}; " if adjust != "100%" else "")
                    + f"unicode-range: {rng}; }}")
        (DIR / f"{script}.css").write_text("\n".join(rules) + "\n", "utf-8", newline="\n")


def preload(script: str) -> str:
    """The title face's file for `script`'s pages (`PRELOAD_SUBSET`), or ""."""
    want = PRELOAD_SUBSET.get(script)
    if not want:
        return ""
    for family, axes, _keep, _w, title, _adjust in SCRIPTS[script]["faces"]:
        if title:
            return f"/vendor/fonts/{slug(family)}/{want}-{tag_of(axes)}.woff2"
    return ""


def head_links(lang: str) -> str:
    """What a page in `lang` adds to its head: its script's stylesheet and the title face."""
    script = script_of(lang)
    if not script or not (DIR / f"{script}.css").is_file():
        return ""
    pre = preload(script)
    pre_tag = (f'<link rel="preload" href="{pre}" as="font" type="font/woff2" crossorigin>\n  '
               if pre and (ROOT / "website" / pre.lstrip("/")).is_file() else "")
    return f'{pre_tag}<link rel="stylesheet" href="{css_name(script)}">\n  '


def sizes() -> None:
    for script, s in SCRIPTS.items():
        total, n = 0, 0
        for family in dict.fromkeys(f[0] for f in s["faces"]):
            for f in (DIR / slug(family)).glob("*.woff2"):
                total += f.stat().st_size
                n += 1
        print(f"{script:11} {', '.join(s['langs']):8} {n:4} files {total / 1024:9.0f} KiB")


if __name__ == "__main__":
    cmd = sys.argv[1] if len(sys.argv) > 1 else ""
    if cmd == "fetch":
        fetch()
    elif cmd == "css":
        css()
    elif cmd == "sizes":
        sizes()
    else:
        sys.exit(__doc__)
