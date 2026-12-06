#!/usr/bin/env python3
"""Toolbar pictures for the era icon sets (Luna, Aero, Aqua) that came after the sets were
drawn: the preview pane toggle (tb-preview) and "Delete entries whose file is gone"
(tb-delete-missing, #2574).

Each is MDM's own, drawn here or composed from the set's own pictures, so it sits with them:
- tb-preview: a window in the set's era (Windows XP's blue title bar, Windows 7's glass,
  Mac OS X's grey bar), a list on its leading side and a pane with a picture on the other, the
  picture the set's own landscape (its ft-image) drawn again in vectors.
- tb-delete-missing: the set's own blank page (ft-generic) faded, its edge dashed (the file is
  gone), and the set's own red cross (tb-delete) small at its corner (the entry goes).

Drawn 8 times larger, then scaled down to 16, 24, 32 and 48 pixels (assets/themes/<set>/icons/
<size>/). Needs Pillow and NumPy:

    python tools/icon/era_toolbar_icons.py            # write the pictures
    python tools/icon/era_toolbar_icons.py --sheet x.png  # and a contact sheet of them
"""
from __future__ import annotations

import argparse
from pathlib import Path

import numpy as np
from PIL import Image, ImageChops, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parents[2]
THEMES = ROOT / "crates" / "app" / "assets" / "themes"
SIZES = (16, 24, 32, 48)
SS = 8  # supersampling


# ---------------------------------------------------------------- drawing helpers (48-unit grid)

def canvas(px: int) -> Image.Image:
    return Image.new("RGBA", (px * SS, px * SS), (0, 0, 0, 0))


def u(px: int, v: float) -> float:
    """48-unit grid to supersampled pixels."""
    return v * px * SS / 48.0


def rrect(px: int, box, r: float, corners=None) -> Image.Image:
    """A rounded rectangle's mask, box in grid units."""
    m = Image.new("L", (px * SS, px * SS), 0)
    x0, y0, x1, y1 = (u(px, c) for c in box)
    ImageDraw.Draw(m).rounded_rectangle((x0, y0, x1 - 1, y1 - 1), radius=u(px, r), fill=255,
                                        corners=corners)
    return m


def ellipse(px: int, box) -> Image.Image:
    m = Image.new("L", (px * SS, px * SS), 0)
    x0, y0, x1, y1 = (u(px, c) for c in box)
    ImageDraw.Draw(m).ellipse((x0, y0, x1, y1), fill=255)
    return m


def poly(px: int, pts) -> Image.Image:
    m = Image.new("L", (px * SS, px * SS), 0)
    ImageDraw.Draw(m).polygon([(u(px, x), u(px, y)) for x, y in pts], fill=255)
    return m


def hexc(c: str) -> tuple[int, int, int]:
    c = c.lstrip("#")
    return tuple(int(c[i:i + 2], 16) for i in (0, 2, 4))


def vgrad(px: int, y0: float, y1: float, stops) -> np.ndarray:
    """A vertical gradient over the canvas (RGBA float), stops [(t, '#rrggbb', alpha)] from y0
    to y1 in grid units; smooth (float, no banding before the final rounding)."""
    n = px * SS
    ys = (np.arange(n) + 0.5) / n * 48.0
    t = np.clip((ys - y0) / max(y1 - y0, 1e-6), 0, 1)
    ts = [s[0] for s in stops]
    out = np.zeros((n, 4))
    for ch in range(3):
        out[:, ch] = np.interp(t, ts, [hexc(s[1])[ch] for s in stops])
    out[:, 3] = np.interp(t, ts, [s[2] if len(s) > 2 else 1.0 for s in stops])
    return np.repeat(out[:, None, :], n, axis=1)


def layer(mask: Image.Image, paint) -> Image.Image:
    """`paint` (a colour or a gradient array) through `mask`."""
    n = mask.size[0]
    if isinstance(paint, str):
        arr = np.zeros((n, n, 4))
        arr[..., :3] = hexc(paint)
        arr[..., 3] = 1.0
    else:
        arr = paint.copy()
    arr[..., 3] *= np.asarray(mask, dtype=float) / 255.0
    rgba = np.dstack([arr[..., :3], arr[..., 3:] * 255.0])
    return Image.fromarray(np.clip(rgba + 0.5, 0, 255).astype(np.uint8))


def over(base: Image.Image, top: Image.Image) -> Image.Image:
    base.alpha_composite(top)
    return base


def ring(mask: Image.Image, px: int, width: float) -> Image.Image:
    """The inside edge of a mask, `width` grid units wide."""
    k = max(3, int(round(u(px, width))) * 2 + 1)
    inner = mask.filter(ImageFilter.MinFilter(k))
    return ImageChops.subtract(mask, inner)


def shrink(mask: Image.Image, px: int, by: float) -> Image.Image:
    k = max(3, int(round(u(px, by))) * 2 + 1)
    return mask.filter(ImageFilter.MinFilter(k))


def shadow(mask: Image.Image, px: int, dx: float, dy: float, blur: float, alpha: float) -> Image.Image:
    m = mask.filter(ImageFilter.GaussianBlur(u(px, blur)))
    m = ImageChops.offset(m, int(u(px, dx)), int(u(px, dy)))
    m = m.point(lambda v: int(v * alpha))
    return layer(m, "#000000")


def down(img: Image.Image, px: int) -> Image.Image:
    """Scaled down to `px`, in premultiplied colour (no dark fringes)."""
    a = np.asarray(img, dtype=float) / 255.0
    pre = np.dstack([a[..., :3] * a[..., 3:], a[..., 3:]])
    # Pillow resizes float images one band at a time.
    bands = [Image.fromarray(pre[..., i].astype(np.float32)).resize((px, px), Image.LANCZOS)
             for i in range(4)]
    out = np.dstack([np.asarray(b) for b in bands])
    al = np.clip(out[..., 3:], 0, 1)
    rgb = np.where(al > 1e-4, out[..., :3] / np.maximum(al, 1e-4), 0)
    res = np.dstack([np.clip(rgb, 0, 1), al]) * 255.0
    return Image.fromarray(np.clip(res + 0.5, 0, 255).astype(np.uint8))


def sharpen_small(img: Image.Image, px: int) -> Image.Image:
    """At 16 and 24 pixels a light unsharp mask, as small icons are drawn crisper."""
    if px > 24:
        return img
    rgb = img.convert("RGB").filter(ImageFilter.UnsharpMask(radius=0.6, percent=60, threshold=0))
    out = rgb.convert("RGBA")
    out.putalpha(img.getchannel("A"))
    return out


# ---------------------------------------------------------------- the eras' windows

ERAS = {
    # Windows 7: a glass frame, light blue, its top brighter; a white pane inside.
    "aero": dict(
        frame=[(0, "#d9e8f8"), (0.45, "#b9d3f0"), (0.5, "#a7c6ea"), (1, "#c3d9f1")],
        edge="#3e5f86", inner_edge="#7f9dc0", bar_h=7.0, side=2.4, radius=3.2,
        body=[(0, "#ffffff"), (1, "#eef4fb")], list="#8597ad", list_hi="#3d7bc9",
        gloss=0.55, buttons="aero", square_bottom=False,
    ),
    # Windows XP: a deep blue title bar with a light band near its top, a blue frame.
    "luna": dict(
        frame=[(0, "#3a8cf7"), (0.12, "#7fb6ff"), (0.3, "#2a70e8"), (0.75, "#0a55d6"), (1, "#0846b8")],
        edge="#0a2f8c", inner_edge="#0b3ea8", bar_h=8.0, side=1.8, radius=3.6,
        body=[(0, "#ffffff"), (1, "#f5f4ee")], list="#7d8aa0", list_hi="#2a62d0",
        gloss=0.0, buttons="luna", square_bottom=True,
    ),
    # Mac OS X: a light grey bar and frame, a soft shadow below the window.
    "aqua": dict(
        frame=[(0, "#f2f2f2"), (0.5, "#d9d9d9"), (1, "#bcbcbc")],
        edge="#7c7c7c", inner_edge="#a5a5a5", bar_h=7.0, side=0.9, radius=3.0,
        body=[(0, "#ffffff"), (1, "#f4f6f9")], list="#98a2b0", list_hi="#3d86e0",
        gloss=0.0, buttons="aqua", square_bottom=False,
    ),
}


def landscape(px: int, box, era: str) -> Image.Image:
    """The sets' picture: a blue sky, a sun and green hills (as their ft-image), in `box`."""
    x0, y0, x1, y1 = box
    img = canvas(px)
    clip = rrect(px, box, 0.6)
    h = y1 - y0
    sky = vgrad(px, y0, y1, [(0, "#2a84e6"), (0.55, "#6cc0ff"), (1, "#bfe6ff")])
    over(img, layer(clip, sky))
    sun_r = max(h * 0.16, 1.6)
    sx, sy = x1 - (x1 - x0) * 0.3, y0 + h * 0.3
    sun = ImageChops.multiply(ellipse(px, (sx - sun_r, sy - sun_r, sx + sun_r, sy + sun_r)), clip)
    over(img, layer(sun, vgrad(px, sy - sun_r, sy + sun_r, [(0, "#fff7b0"), (1, "#f2b417")])))
    w = x1 - x0
    back = [(x0 - 1, y1 + 1), (x0 - 1, y0 + h * 0.66)]
    for i in range(13):
        t = i / 12
        back.append((x0 + w * t, y0 + h * (0.62 - 0.12 * np.sin(np.pi * (t * 0.9 + 0.1)))))
    back += [(x1 + 1, y0 + h * 0.6), (x1 + 1, y1 + 1)]
    hill = ImageChops.multiply(poly(px, back), clip)
    over(img, layer(hill, vgrad(px, y0 + h * 0.5, y1, [(0, "#8fd14a"), (1, "#3c8f12")])))
    front = [(x0 - 1, y1 + 1), (x0 - 1, y0 + h * 0.76)]
    for i in range(13):
        t = i / 12
        front.append((x0 + w * t, y0 + h * (0.92 - 0.2 * np.sin(np.pi * (1 - t) * 0.85))))
    front += [(x1 + 1, y1 + 1)]
    hill2 = ImageChops.multiply(poly(px, front), clip)
    over(img, layer(hill2, vgrad(px, y0 + h * 0.7, y1, [(0, "#5fb51d"), (1, "#2c7a08")])))
    return img


def caption_buttons(px: int, era: str, top: float, right: float, bar_h: float) -> Image.Image:
    img = canvas(px)
    if px < 24:
        return img  # too small to read: the bar alone says "window"
    if era == "luna":
        s = bar_h * 0.62
        y = top + (bar_h - s) / 2 + 0.2
        box = (right - s - 0.9, y, right - 0.9, y + s)
        m = rrect(px, box, 0.9)
        over(img, layer(ring(m, px, 0.5), "#ffffff"))
        over(img, layer(shrink(m, px, 0.5), vgrad(px, box[1], box[3], [(0, "#f08a6c"), (1, "#c3381a")])))
    elif era == "aero":
        w, h = bar_h * 1.05, bar_h * 0.62
        box = (right - w - 1.4, top + 0.2, right - 1.4, top + 0.2 + h)
        m = rrect(px, box, 0.9, corners=(False, False, True, True))
        over(img, layer(m, vgrad(px, box[1], box[3], [(0, "#e8a493"), (0.5, "#d0563d"), (1, "#c23b20")])))
        over(img, layer(ring(m, px, 0.4), "#7a1f10"))
    else:  # aqua: three graphite dots at the leading end
        r = bar_h * 0.2
        for i in range(3):
            cx = 4.2 + 1.2 + i * (r * 2 + 1.1) + r
            cy = top + bar_h / 2 + 0.2
            m = ellipse(px, (cx - r, cy - r, cx + r, cy + r))
            over(img, layer(m, vgrad(px, cy - r, cy + r, [(0, "#d6d9de"), (1, "#8c929c")])))
            over(img, layer(ring(m, px, 0.35), "#6b6f76"))
    return img


def preview(px: int, era: str) -> Image.Image:
    e = ERAS[era]
    img = canvas(px)
    small = px <= 16
    # The window, a little wider than tall.
    box = (1.5, 5.5, 46.5, 43.0) if not small else (1.0, 4.5, 47.0, 44.0)
    corners = (True, True, False, False) if e["square_bottom"] else None
    win = rrect(px, box, e["radius"], corners=corners)
    over(img, shadow(win, px, 0.6, 1.2, 1.2, 0.30 if era == "aqua" else 0.22))
    over(img, layer(win, vgrad(px, box[1], box[3], [(t, c) for t, c in e["frame"]])))
    if e["gloss"]:
        gl = ImageChops.multiply(win, rrect(px, (box[0], box[1], box[2], box[1] + e["bar_h"] * 0.55), e["radius"]))
        over(img, layer(gl, vgrad(px, box[1], box[1] + e["bar_h"] * 0.55,
                                    [(0, "#ffffff", e["gloss"]), (1, "#ffffff", 0.15)])))
    if era == "luna":
        # XP's bar is the window's own: the frame below it is the bar's blue, darker.
        lower = ImageChops.multiply(win, rrect(px, (box[0], box[1] + e["bar_h"], box[2], box[3]), 0))
        over(img, layer(lower, "#0a4fcc"))
    over(img, caption_buttons(px, era, box[1], box[2], e["bar_h"]))
    over(img, layer(ring(win, px, 1.0 if not small else 1.4), e["edge"]))
    # The pane inside.
    side = e["side"] * (1.4 if small else 1.0)
    inner = (box[0] + side, box[1] + e["bar_h"], box[2] - side, box[3] - side)
    body = rrect(px, inner, 0.6)
    over(img, layer(body, vgrad(px, inner[1], inner[3], e["body"])))
    over(img, layer(ring(body, px, 0.7 if not small else 1.0), e["inner_edge"]))
    # The list on the leading side, the preview pane on the other.
    split = inner[0] + (inner[2] - inner[0]) * 0.46
    lines = 3 if small else 4
    top, bottom = inner[1] + 3.2, inner[3] - 3.0
    step = (bottom - top) / (lines - 1) if lines > 1 else 0
    lh = 2.4 if small else 1.8
    for i in range(lines):
        y = top + i * step
        col = e["list_hi"] if i == 0 else e["list"]
        if i == 0 and not small:
            sel = rrect(px, (inner[0] + 1.2, y - 2.0, split - 1.0, y + 2.0), 0.6)
            over(img, layer(sel, {"aero": "#cfe5fb", "luna": "#d6e3fb", "aqua": "#d3e3f7"}[era]))
        over(img, layer(rrect(px, (inner[0] + 2.6, y - lh / 2, split - 2.4 - (i % 2) * 3, y + lh / 2), lh / 2), col))
    over(img, layer(rrect(px, (split, inner[1] + 0.5, split + (0.9 if not small else 1.3), inner[3] - 0.5), 0),
                    e["inner_edge"]))
    pane = (split + 2.6, inner[1] + 2.6, inner[2] - 2.4, inner[3] - 2.6)
    if small:
        pane = (split + 3.0, inner[1] + 3.0, inner[2] - 2.6, inner[3] - 3.0)
    pic = landscape(px, pane, era)
    over(img, layer(ring(rrect(px, (pane[0] - 0.7, pane[1] - 0.7, pane[2] + 0.7, pane[3] + 0.7), 0.8), px, 0.7),
                    "#5d7896" if era != "aqua" else "#8d949c"))
    over(img, pic)
    return img


# ---------------------------------------------------------------- composed from the set's own

def set_picture(era: str, need: str, px: int) -> Image.Image:
    return Image.open(THEMES / era / "icons" / str(px) / f"{need}.png").convert("RGBA")


def delete_missing(px: int, era: str) -> Image.Image:
    # The page: the set's ft-generic at this size, pale and see-through (the file is gone).
    page = set_picture(era, "ft-generic", px)
    a = np.asarray(page, dtype=float)
    grey = a[..., :3].mean(axis=2, keepdims=True)
    rgb = a[..., :3] * 0.4 + grey * 0.6
    rgb = rgb * 0.55 + 255 * 0.45
    alpha = a[..., 3] * 0.72
    # Its edge dashed: the outline kept in dashes, the rest of the edge left out.
    m = (a[..., 3] > 96).astype(np.uint8) * 255
    mi = np.asarray(Image.fromarray(m).filter(ImageFilter.MinFilter(3)))
    edge = (m > 0) & (mi == 0)
    period = max(3, px // 6)
    yy, xx = np.mgrid[0:px, 0:px]
    dash = ((xx + yy) // period) % 2 == 0
    out = np.dstack([rgb, alpha[..., None]])
    edge_col = np.array(hexc({"aero": "#4f6f93", "luna": "#3a5aa8", "aqua": "#6d737c"}[era]), dtype=float)
    out[edge & dash, :3] = edge_col
    out[edge & dash, 3] = 235
    out[edge & ~dash, 3] = 0
    img = Image.fromarray(np.clip(out + 0.5, 0, 255).astype(np.uint8))
    # The page shifted toward the top-left, the cross at the bottom-right.
    base = Image.new("RGBA", (px, px), (0, 0, 0, 0))
    base.alpha_composite(img, (-max(1, px // 16), 0))
    # The cross: the set's own tb-delete, scaled down from its largest picture.
    s = {16: 10, 24: 14, 32: 18, 48: 26}[px]
    cross = down(set_picture(era, "tb-delete", 48).resize((48 * SS // 2, 48 * SS // 2), Image.LANCZOS), s)
    # A light halo keeps the cross apart from the page.
    halo_m = cross.getchannel("A").filter(ImageFilter.MaxFilter(3)).filter(ImageFilter.GaussianBlur(0.6))
    halo = Image.new("RGBA", cross.size, (255, 255, 255, 0))
    halo.putalpha(halo_m.point(lambda v: int(v * 0.85)))
    at = (px - s, px - s)
    base.alpha_composite(halo, at)
    base.alpha_composite(cross, at)
    return base


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--sheet", help="also write a contact sheet here")
    ap.add_argument("--out", help="write the pictures under this folder instead of the sets'")
    args = ap.parse_args()
    made: dict[tuple[str, str, int], Image.Image] = {}
    for era in ("luna", "aero", "aqua"):
        for px in SIZES:
            made[(era, "tb-preview", px)] = sharpen_small(down(preview(px, era), px), px)
            made[(era, "tb-delete-missing", px)] = delete_missing(px, era)
    for (era, need, px), img in made.items():
        base = Path(args.out) / era if args.out else THEMES / era / "icons"
        d = base / str(px)
        d.mkdir(parents=True, exist_ok=True)
        img.save(d / f"{need}.png", optimize=True)
    if args.sheet:
        sheet(made, Path(args.sheet))


def sheet(made, path: Path) -> None:
    """Each set's row: its toolbar's pictures beside the new ones, at every size, on light and
    dark, zoomed 3 times (nearest), so the new ones can be judged among their neighbours."""
    needs = ["tb-delete", "tb-delete-completed", "tb-delete-missing", "tb-options", "tb-preview"]
    z = 3
    cell = 48 * z + 12
    bgs = [(240, 240, 240, 255), (32, 34, 38, 255)]
    w = len(needs) * len(SIZES) * cell
    h = 3 * len(bgs) * cell
    out = Image.new("RGBA", (w, h), (255, 255, 255, 255))
    for r, era in enumerate(("luna", "aero", "aqua")):
        for b, bg in enumerate(bgs):
            y = (r * len(bgs) + b) * cell
            for i, need in enumerate(needs):
                for j, px in enumerate(SIZES):
                    x = (i * len(SIZES) + j) * cell
                    tile = Image.new("RGBA", (cell, cell), bg)
                    img = made.get((era, need, px)) or set_picture(era, need, px)
                    img = img.resize((px * z, px * z), Image.NEAREST)
                    tile.alpha_composite(img, ((cell - px * z) // 2, (cell - px * z) // 2))
                    out.alpha_composite(tile, (x, y))
    out.save(path)


if __name__ == "__main__":
    main()
