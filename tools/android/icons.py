"""The Android app's launcher icon at each density, scaled from MDM's own 256 px icon.

    python tools/android/icons.py

Writes android/app/src/main/res/mipmap-<density>/ic_launcher.png (Pillow, Lanczos). Run it again
when crates/app/assets/icons/app/mdm-256.png changes.
"""

from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "crates/app/assets/icons/app/mdm-256.png"
SIZES = {"mdpi": 48, "hdpi": 72, "xhdpi": 96, "xxhdpi": 144, "xxxhdpi": 192}


def main() -> None:
    icon = Image.open(SOURCE).convert("RGBA")
    for density, px in SIZES.items():
        out = ROOT / f"android/app/src/main/res/mipmap-{density}/ic_launcher.png"
        out.parent.mkdir(parents=True, exist_ok=True)
        icon.resize((px, px), Image.Resampling.LANCZOS).save(out, optimize=True)
        print(out.relative_to(ROOT), px)


if __name__ == "__main__":
    main()
