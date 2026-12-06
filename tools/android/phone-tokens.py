"""The phone's design tokens for Android's own views (the browser's chrome, the launch screen):
android/app/src/main/res/values{,-night}/mdm_tokens.xml, read from crates/app/src/phonekit.rs's
`LIGHT` and `DARK` palettes (its `Tones`, MDM's fixed palette) and its sizes. Run after changing
either:  python -I tools/android/phone-tokens.py  (--check: compare only, as CI does)
"""
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
PHONEKIT = ROOT / "crates/app/src/phonekit.rs"


def palette(name):
    """phonekit.rs's `pub const <name>: Tones = Tones { role: hex(0xRRGGBB), ... };` as
    {role: (r, g, b)}, in the order written."""
    src = PHONEKIT.read_text(encoding="utf-8")
    block = re.search(r"pub const " + name + r": Tones = Tones \{(.*?)\n\};", src, re.S)
    if not block:
        raise SystemExit(f"phonekit.rs has no `pub const {name}: Tones`")
    roles = {}
    for role, v in re.findall(r"(\w+): hex\(0x([0-9A-Fa-f]{6})\)", block.group(1)):
        n = int(v, 16)
        roles[role] = (n >> 16, (n >> 8) & 0xFF, n & 0xFF)
    return roles


def tones(dark):
    t = palette("DARK" if dark else "LIGHT")
    # The browser's Kotlin side reads text in the accent as `mdm_primary_text`: MDM's blue reads
    # at 4.5:1 on every container itself now, so it is `primary`.
    t["primary_text"] = t["primary"]
    return t


# phonekit.rs `dp` and `Type`: sizes in dp and sp.
DIMENS = {
    "touch": 48, "margin": 16, "row_one": 56, "row_two": 72, "app_bar": 64, "nav": 80,
    "icon": 24, "switch_w": 52, "switch_h": 32, "corner_sheet": 28, "corner_card": 16,
    "corner_chip": 8, "button_h": 40, "snackbar": 48,
}
TYPE = {
    "headline_small": 24, "title_large": 22, "title_medium": 16, "title_small": 14,
    "body_large": 16, "body_medium": 14, "body_small": 12, "label_large": 14,
    "label_medium": 12, "label_small": 11,
}


def write(dark):
    t = tones(dark)
    lines = [
        '<?xml version="1.0" encoding="utf-8"?>',
        "<!-- Written by tools/android/phone-tokens.py from phonekit.rs (its LIGHT and DARK",
        "     palettes, its sizes): the phone's design tokens for Android's own views. Don't edit",
        "     by hand. -->",
        "<resources>",
    ]
    lines += [f'    <color name="mdm_{k}">#{r:02X}{g:02X}{b:02X}</color>' for k, (r, g, b) in t.items()]
    if not dark:
        lines += [f'    <dimen name="mdm_{k}">{v}dp</dimen>' for k, v in DIMENS.items()]
        lines += [f'    <dimen name="mdm_type_{k}">{v}sp</dimen>' for k, v in TYPE.items()]
    lines.append("</resources>")
    folder = "values-night" if dark else "values"
    out = ROOT / "android/app/src/main/res" / folder / "mdm_tokens.xml"
    text = "\n".join(lines) + "\n"
    if CHECK:
        if out.read_text(encoding="utf-8") != text:
            print(f"{out} differs from phonekit.rs: run python -I tools/android/phone-tokens.py")
            return False
        return True
    out.write_text(text, encoding="utf-8", newline="\n")
    print(out)
    return True


# --check: only compare (CI, .github/workflows/android.yml); exit 1 when a file differs.
CHECK = "--check" in sys.argv[1:]
if not all([write(False), write(True)]):
    sys.exit(1)
