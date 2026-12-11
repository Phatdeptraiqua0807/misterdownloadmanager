"""The theme matrix: every theme's window chrome, light and dark, in each system and renderer, as
contact sheets, and what changed against another build (`make.py matrix`, tools/shots/README.md).

A change to a theme, a caption style or a window frame shows in one look here: for each system
("os": `host`, this Windows, off the screens; or one whose pictures come in with `--import`, a
virtual machine's), each renderer (`MDM_RENDERER`) and each display scale, one sheet with a row
per theme and mode: the main window's top left, its caption buttons and its bottom left corner,
and a dialog's (About) caption buttons, 4x. With a base (`--base-bin`, a build of origin/main, or
`--base`, an earlier run), a second sheet sets each crop beside the base's with the pixels that
differ in magenta and a box round them; `summary.txt` lists every crop that changed.

    python tools/shots/make.py matrix --bin target/release --base-bin ../main/target/release
    python tools/shots/make.py matrix --themes luna,aero --renderer opengl,llvmpipe --zoom 1,1.25
    python tools/shots/make.py matrix --import win7-classic=C:/lab/win7-classic --base target/shots/matrix-main
    python tools/shots/make.py matrix --no-shoot          # the sheets again from the raw pictures
    python tools/shots/make.py matrix --states rest,hover:close,pressed:close --lang en,de,ar

Each `--states` entry other than `rest` (`hover:close`, `pressed:maximize`, ...) is a run with
MDM_TEST_CAPTION_STATE set: the buttons painted as under the pointer or pressed, which no pointer
can show off the screens. Each `--lang` other than English is a run in that language (ar and he
right to left: the crops mirrored, the buttons at the window's left); the sheet adds the dialog's
whole title bar at 1x, so a long title that gets cut shows.

Raw pictures: <out>/<os>-<renderer>-z<zoom>/<mode>[-<lang>][-<state>]/m-<theme>.png (the main window) and
d-<theme>.png (About), as tools/lab/docs-shots.ps1 takes them on the host: MDM's own instance with
its own data folder, off the screens (MDM_OFFSCREEN=1), nothing clicked or typed. An imported
system's folder has the same <mode>/m-<theme>.png and d-<theme>.png, each the window as that
system shows it (its frame included).

What the host's pictures hold: the window as MDM paints it. Windows 10's and 11's border,
rounded corners and shadow are drawn by the system on the screen and aren't in a picture of a
window off the screens; Windows 7 without composition, where MDM paints the frame, and the
desktops of Linux show theirs only in their own pictures (--import).
"""
from __future__ import annotations

import os
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
THEMES_DIR = ROOT / "crates" / "app" / "assets" / "themes"
SCALE = 4
# The crops, in the window's own pixels at 100 % (times the zoom): (name, which window, box
# from its corners: x0, y0, x1, y1, negative from the right or the bottom).
CROPS = [
    ("top left", "m", (0, 0, 64, 40), SCALE),
    ("buttons", "m", (-168, 0, 0, 40), SCALE),
    ("bottom left", "m", (0, -28, 64, 0), SCALE),
    ("dialog buttons", "d", (-120, 0, 0, 40), SCALE),
    # The whole bar at 1x: the title's place, and nothing cut in a long language.
    ("dialog bar", "d", (0, 0, 0, 34), 1),
]
# Right-to-left languages: the window mirrored, so are the crops.
RTL = ("ar", "he", "fa", "ur")
MAGENTA = (255, 0, 255)
# MDM_RENDERER's names for Mesa's llvmpipe (renderer.rs).
LLVMPIPE = ("llvmpipe", "mesa")


def themes() -> list[str]:
    """Every theme MDM has: the built-in looks, then each theme file's."""
    files = sorted(p.stem for p in THEMES_DIR.glob("*.toml"))
    return ["classic", "native"] + [t for t in files if t not in ("classic", "native")]


def variant(lang: str, state: str) -> str:
    """The folder suffix of a language and a caption state ("" for English at rest)."""
    parts = ([lang] if lang != "en" else []) + ([state.replace(":", "-")] if state != "rest" else [])
    return "".join("-" + p for p in parts)


def shoot_host(raw: Path, exe: Path, server: Path, names: list[str], renderer: str, zoom: float,
               modes: list[str], work: str, port: int, lang: str = "en", state: str = "rest",
               mesa: str = "") -> None:
    """The host's pictures: one docs-shots run per mode, every theme's main window and About.
    `mesa`: the folder of Mesa's opengl32.dll, for the llvmpipe renderer (the run's data folder
    is a new one, without the Mesa MDM downloads: without it, llvmpipe would be WARP)."""
    show = ",".join([f"m-{t}=theme:{t}+@main" for t in names] + [f"d-{t}=theme:{t}+about" for t in names])
    env = dict(os.environ)
    if renderer != "default":
        env["MDM_RENDERER"] = renderer
    else:
        env.pop("MDM_RENDERER", None)
    if state != "rest":
        env["MDM_TEST_CAPTION_STATE"] = state
    else:
        env.pop("MDM_TEST_CAPTION_STATE", None)
    for mode in modes:
        out = raw / (mode + variant(lang, state))
        out.mkdir(parents=True, exist_ok=True)
        args = ["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File",
                str(ROOT / "tools" / "lab" / "docs-shots.ps1"), "-Exe", str(exe), "-Server", str(server),
                "-OutDir", str(out), "-Show", show, "-Zoom", str(zoom), "-Port", str(port),
                "-Lang", lang]
        if mode == "dark":
            args.append("-Dark")
        if renderer in LLVMPIPE:
            args += ["-Mesa", mesa]
        if work:
            args += ["-Work", work]
        print(f"  shoot {raw.name} {out.name}: {len(names)} themes")
        r = subprocess.run(args, cwd=ROOT, env=env)
        if r.returncode:
            sys.exit(f"docs-shots.ps1 failed ({r.returncode})")


def box_in(size: tuple[int, int], box: tuple[int, int, int, int], zoom: float,
           mirror: bool = False) -> tuple[int, int, int, int]:
    W, H = size
    x0, y0, x1, y1 = (round(v * zoom) for v in box)
    x0 = x0 if x0 >= 0 else W + x0
    x1 = x1 if x1 > 0 else W + x1
    y0 = y0 if y0 >= 0 else H + y0
    y1 = y1 if y1 > 0 else H + y1
    if mirror:
        x0, x1 = W - x1, W - x0
    return max(0, x0), max(0, y0), min(W, x1), min(H, y1)


def crops_of(raw: Path, mode: str, theme: str, zoom: float, mirror: bool = False):
    """The crops of one theme in one mode folder (None where its picture is missing), each
    enlarged by its scale; mirrored for a right-to-left language."""
    from PIL import Image
    out = []
    for _, win, box, scale in CROPS:
        p = raw / mode / f"{win}-{theme}.png"
        if not p.is_file():
            out.append(None)
            continue
        im = Image.open(p).convert("RGB")
        c = im.crop(box_in(im.size, box, zoom, mirror))
        out.append(c.resize((c.size[0] * scale, c.size[1] * scale), Image.NEAREST))
    return out


def label_font():
    from PIL import ImageFont
    for f in ("segoeui.ttf", "arial.ttf", "DejaVuSans.ttf"):
        for d in (Path(os.environ.get("WINDIR", "C:/Windows")) / "Fonts", Path("/usr/share/fonts/truetype/dejavu")):
            if (d / f).is_file():
                return ImageFont.truetype(str(d / f), 14)
    return ImageFont.load_default()


def diff_box(a, b):
    """The pixels of b that differ from a: a mask image and the box round them (None: same)."""
    mask, bbox, _ = diff_stats(a, b)
    return mask, bbox


def diff_stats(a, b, scale: int = 1, bar: int = 0):
    """diff_box, and how much differs: (pixels, the largest difference in any channel, the
    pixels of those in the crop's first `bar` rows, the title bar, and their largest difference),
    counted in the window's own pixels (`scale`: the crop's enlargement; `bar` in its rows)."""
    from PIL import Image, ImageChops
    if a is None or b is None:
        return None, None, (0, 0, 0, 0)
    if a.size != b.size:
        w, h = max(a.size[0], b.size[0]), max(a.size[1], b.size[1])
        pa, pb = Image.new("RGB", (w, h), MAGENTA), Image.new("RGB", (w, h), MAGENTA)
        pa.paste(a, (0, 0))
        pb.paste(b, (0, 0))
        a, b = pa, pb
    diff = ImageChops.difference(a, b)
    most = max(hi for _, hi in diff.getextrema())
    d = diff.convert("L").point(lambda v: 255 if v else 0)
    count = d.histogram()[255] // (scale * scale)
    rows = min(bar * scale, d.size[1])
    in_bar, most_bar = 0, 0
    if rows > 0:
        top = (0, 0, d.size[0], rows)
        in_bar = d.crop(top).histogram()[255] // (scale * scale)
        most_bar = max(hi for _, hi in diff.crop(top).getextrema())
    return d, d.getbbox(), (count, most, in_bar, most_bar)


def sheet(raw: Path, names: list[str], modes: list[str], zoom: float, out: Path, base: Path | None,
          variants=(("en", "rest"),)) -> list[str]:
    """The contact sheet of one system/renderer/zoom, and with a base its diff sheet; returns
    the crops that changed."""
    from PIL import Image, ImageDraw
    font = label_font()
    rows = []
    changed = []
    for t in names:
        for mode in modes:
            for lang, state in variants:
                folder = mode + variant(lang, state)
                mirror = lang in RTL
                head = crops_of(raw, folder, t, zoom, mirror)
                old = crops_of(base, folder, t, zoom, mirror) if base else [None] * len(CROPS)
                if all(c is None for c in head):
                    continue
                rows.append((f"{t} {folder}", head, old))
    if not rows:
        return changed
    widths = [max((r[1][i].size[0] for r in rows if r[1][i] is not None), default=0) for i in range(len(CROPS))]
    heights = [max((c.size[1] for c in r[1] if c is not None), default=0) for r in rows]
    label_w, gap, title_h = 170, 8, 22
    W = label_w + sum(widths) + gap * len(CROPS)
    H = title_h + sum(h + gap for h in heights)
    page = Image.new("RGB", (W, H), (60, 60, 60))
    d = ImageDraw.Draw(page)
    x = label_w
    for i, (name, _, _, _) in enumerate(CROPS):
        d.text((x + 2, 3), name, fill=(255, 255, 255), font=font)
        x += widths[i] + gap
    y = title_h
    diff_rows = []
    for (label, head, old), h in zip(rows, heights):
        d.text((6, y + 4), label, fill=(255, 255, 255), font=font)
        x = label_w
        row_diff = []
        for i, c in enumerate(head):
            if c is not None:
                page.paste(c, (x, y))
                # The title bar: the first rows of a crop from the window's top (MDM's bar is
                # 32 points; a system's about as high).
                bar = round(32 * zoom) if CROPS[i][2][1] == 0 else 0
                mask, bbox, (count, most, in_bar, most_bar) = diff_stats(old[i], c, CROPS[i][3], bar)
                if bbox:
                    where = f" ({in_bar} in the title bar, up to {most_bar})" if bar else " (none in the title bar)"
                    changed.append(f"{raw.name} {label} {CROPS[i][0]}: {count} px, up to {most}{where}")
                    d.rectangle((x + bbox[0] - 2, y + bbox[1] - 2, x + bbox[2] + 1, y + bbox[3] + 1), outline=MAGENTA, width=2)
                row_diff.append((old[i], c, mask, bbox))
            else:
                d.text((x + 4, y + 4), "missing", fill=(255, 120, 120), font=font)
                row_diff.append((old[i], None, None, None))
            x += widths[i] + gap
        diff_rows.append((label, row_diff, h))
        y += h + gap
    out.parent.mkdir(parents=True, exist_ok=True)
    page.save(out)
    print(f"  {out}")
    if base:
        diff_sheet(diff_rows, widths, out.with_name(out.stem + "-diff.png"), font)
    return changed


def diff_sheet(rows, widths, out: Path, font) -> None:
    """Only the rows that changed: each crop as base | head | the differing pixels in magenta."""
    from PIL import Image, ImageDraw
    rows = [r for r in rows if any(c[3] for c in r[1])]
    if not rows:
        print("  no change against the base")
        if out.is_file():
            out.unlink()
        return
    label_w, gap = 170, 8
    col = [3 * w + 2 * 4 for w in widths]
    W = label_w + sum(col) + gap * len(col)
    H = 22 + sum(h + gap for _, _, h in rows)
    page = Image.new("RGB", (W, H), (60, 60, 60))
    d = ImageDraw.Draw(page)
    x = label_w
    for i, (name, _, _, _) in enumerate(CROPS):
        d.text((x + 2, 3), f"{name}: base | head | changed", fill=(255, 255, 255), font=font)
        x += col[i] + gap
    y = 22
    for label, cells, h in rows:
        d.text((6, y + 4), label, fill=(255, 255, 255), font=font)
        x = label_w
        for i, (old, head, mask, bbox) in enumerate(cells):
            w = widths[i]
            if old is not None:
                page.paste(old, (x, y))
            if head is not None:
                page.paste(head, (x + w + 4, y))
                if mask is not None:
                    shown = head.convert("L").convert("RGB")
                    shown.paste(Image.new("RGB", head.size, MAGENTA), (0, 0), mask.crop((0, 0) + head.size))
                    page.paste(shown, (x + 2 * (w + 4), y))
                    if bbox:
                        d.rectangle((x + w + 4 + bbox[0] - 2, y + bbox[1] - 2, x + w + 4 + bbox[2] + 1, y + bbox[3] + 1),
                                    outline=MAGENTA, width=2)
            x += col[i] + gap
        y += h + gap
    page.save(out)
    print(f"  {out}")


def run(a) -> int:
    names = [t for t in (a.themes.split(",") if a.themes else themes()) if t]
    modes = [m for m in a.modes.split(",") if m]
    renderers = [r for r in a.renderer.split(",") if r]
    zooms = [float(z) for z in a.zoom.split(",") if z]
    langs = [x for x in a.lang.split(",") if x]
    states = [x for x in a.states.split(",") if x]
    for st in states:
        kind, _, button = st.partition(":")
        if st != "rest" and (kind not in ("hover", "pressed")
                             or button not in ("close", "maximize", "minimize", "tray")):
            sys.exit(f"--states {st}: rest, or hover|pressed:close|maximize|minimize|tray")
    variants = [(lang, st) for lang in langs for st in states]
    mesa = getattr(a, "mesa", "") or ""
    if any(r in LLVMPIPE for r in renderers) and not a.no_shoot and not a.no_host:
        if not (Path(mesa) / "opengl32.dll").is_file():
            sys.exit("--renderer llvmpipe needs --mesa <folder with Mesa's opengl32.dll>: "
                     "each run's data folder is new, and without Mesa MDM draws with WARP instead")
        mesa = str(Path(mesa).resolve())
    compare = getattr(a, "compare_renderers", False)
    if compare and len(renderers) < 2:
        sys.exit("--compare-renderers needs two renderers or more (--renderer default,opengl,llvmpipe)")
    out = Path(a.out) if a.out else Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")) / "shots" / "matrix"
    systems: list[tuple[str, Path | None]] = []
    if not a.no_host:
        systems.append(("host", None))
    for spec in a.import_:
        name, _, folder = spec.partition("=")
        if not name or not folder:
            sys.exit(f"--import {spec}: name=folder (win7-classic=C:/lab/win7-classic)")
        systems.append((name, Path(folder)))
    base_out = Path(a.base) if a.base else (out / "base" if a.base_bin else None)
    out.mkdir(parents=True, exist_ok=True)
    (out / "summary.txt").write_text("", encoding="utf-8")
    for system, folder in systems:
        for renderer in renderers if system == "host" else ["default"]:
            for zoom in zooms if system == "host" else [1.0]:
                tag = f"{system}-{renderer}-z{round(zoom * 100)}"
                raw = out / "raw" / tag
                if folder:
                    # A system's own pictures, kept with the run (a later --base finds them).
                    if folder.resolve() != raw.resolve():
                        shutil.copytree(folder, raw, dirs_exist_ok=True)
                if system == "host" and not a.no_shoot:
                    if os.name != "nt":
                        sys.exit("the host's pictures are taken on Windows; --no-host --import <os>=<folder> elsewhere")
                    for b, where, port in ((a.bin, raw, a.port), (a.base_bin, (base_out / "raw" / tag) if base_out else None, a.port + 1)):
                        if b is None or where is None:
                            continue
                        exe, server = b / "misterdownloadmanager.exe", b / "labserver.exe"
                        for p in (exe, server):
                            if not p.is_file():
                                sys.exit(f"{p} missing: cargo build --release -p mdm-app -p mdm-labserver")
                        for lang, st in variants:
                            shoot_host(where, exe, server, names, renderer, zoom, modes, a.work, port, lang, st,
                                       mesa)
                base_raw = None
                if base_out:
                    base_raw = base_out / "raw" / tag
                    if not base_raw.is_dir():
                        print(f"  {tag}: no base pictures in {base_raw}")
                        base_raw = None
                changed = sheet(raw, names, modes, zoom, out / f"{tag}.png", base_raw, variants)
                with open(out / "summary.txt", "a", encoding="utf-8") as f:
                    f.write(f"{tag}: {len(changed)} crops changed\n" + "".join(f"  {c}\n" for c in changed))
                print(f"  {tag}: {len(changed)} crops changed against the base" if base_raw else f"  {tag}: no base")
    if compare and not a.no_host:
        compare_renderers(out, names, modes, renderers, zooms, variants)
    return 0


def compare_renderers(out: Path, names: list[str], modes: list[str], renderers: list[str],
                      zooms: list[float], variants) -> None:
    """The same build's pictures from each renderer against the first one's, at each scale
    (`--compare-renderers`): the theme API's renderer half says they are the same pixels
    (docs/themes.md). `<out>/host-<renderer>-vs-<first>-z<zoom>.png` and its -diff sheet, and
    each crop that differs in summary.txt, with how many pixels and by how much."""
    first = renderers[0]
    for zoom in zooms:
        base_raw = out / "raw" / f"host-{first}-z{round(zoom * 100)}"
        for renderer in renderers[1:]:
            raw = out / "raw" / f"host-{renderer}-z{round(zoom * 100)}"
            if not raw.is_dir() or not base_raw.is_dir():
                print(f"  {raw.name}: no pictures to compare")
                continue
            tag = f"host-{renderer}-vs-{first}-z{round(zoom * 100)}"
            changed = sheet(raw, names, modes, zoom, out / f"{tag}.png", base_raw, variants)
            with open(out / "summary.txt", "a", encoding="utf-8") as f:
                f.write(f"{tag}: {len(changed)} crops differ\n" + "".join(f"  {c}\n" for c in changed))
            print(f"  {tag}: {len(changed)} crops differ")
