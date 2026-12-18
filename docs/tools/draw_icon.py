#!/usr/bin/env python3
"""Draw the Couch Bonbon icon (our own drawing, D-010).

    python3 docs/tools/draw_icon.py --chosen <dir>       # couch_bonbon.ico + couch_bonbon.png
    python3 docs/tools/draw_icon.py <candidate> <out.png> [size]

Each candidate is drawn at 8x the size and scaled down, so edges are smooth.
Colours are the launcher's theme (`couch_core/src/ui.rs`).
"""
import math
import sys

from PIL import Image, ImageDraw

NAVY = (24, 27, 38)          # a little lighter than BG_PANEL, so it reads on a dark taskbar
NAVY_EDGE = (51, 59, 82)     # BG_ITEM_FOCUSED
AMBER = (255, 184, 64)       # ACCENT
AMBER_DARK = (214, 132, 28)
CREAM = (250, 246, 236)
PINK = (238, 96, 128)


def tile(d, s, fill=NAVY, edge=NAVY_EDGE):
    r = s * 0.22
    d.rounded_rectangle([s * 0.03, s * 0.03, s * 0.97, s * 0.97], radius=r, fill=edge)
    d.rounded_rectangle([s * 0.06, s * 0.06, s * 0.94, s * 0.94], radius=r * 0.86, fill=fill)


def candy(d, cx, cy, w, h, s, body=AMBER, wrap=AMBER_DARK, stripe=CREAM):
    """A wrapped sweet: an oval with a twisted wrapper end on each side."""
    ends = w * 0.42
    for side in (-1, 1):
        x0 = cx + side * w * 0.42
        x1 = cx + side * (w * 0.42 + ends)
        d.polygon([(x0, cy), (x1, cy - h * 0.62), (x1 - side * ends * 0.18, cy), (x1, cy + h * 0.62)], fill=wrap)
    d.ellipse([cx - w / 2, cy - h / 2, cx + w / 2, cy + h / 2], fill=body)
    # two diagonal stripes on the sweet
    for off in (-0.16, 0.16):
        x = cx + off * w
        d.line([(x - h * 0.18, cy + h * 0.36), (x + h * 0.18, cy - h * 0.36)], fill=stripe, width=max(1, int(s * 0.035)))


def draw_a(d, s):
    """A: the wrapped sweet on the dark tile."""
    tile(d, s)
    candy(d, s * 0.5, s * 0.5, s * 0.46, s * 0.34, s)


def draw_b(d, s):
    """B: a sofa with a sweet resting on it."""
    tile(d, s)
    a = AMBER
    # back, seat, arms, feet
    d.rounded_rectangle([s * 0.24, s * 0.36, s * 0.76, s * 0.60], radius=s * 0.06, fill=a)
    d.rounded_rectangle([s * 0.16, s * 0.50, s * 0.84, s * 0.70], radius=s * 0.06, fill=a)
    d.rounded_rectangle([s * 0.14, s * 0.44, s * 0.28, s * 0.70], radius=s * 0.06, fill=AMBER_DARK)
    d.rounded_rectangle([s * 0.72, s * 0.44, s * 0.86, s * 0.70], radius=s * 0.06, fill=AMBER_DARK)
    d.rectangle([s * 0.22, s * 0.70, s * 0.28, s * 0.78], fill=AMBER_DARK)
    d.rectangle([s * 0.72, s * 0.70, s * 0.78, s * 0.78], fill=AMBER_DARK)
    # a pink sweet on the seat
    candy(d, s * 0.5, s * 0.40, s * 0.20, s * 0.14, s, body=PINK, wrap=(196, 64, 98), stripe=CREAM)


def draw_b_small(d, s):
    """B for 16-24 px: the same sofa and sweet, fewer and bolder shapes."""
    tile(d, s)
    a = AMBER
    d.rounded_rectangle([s * 0.20, s * 0.40, s * 0.80, s * 0.62], radius=s * 0.05, fill=a)
    d.rounded_rectangle([s * 0.10, s * 0.54, s * 0.90, s * 0.80], radius=s * 0.06, fill=a)
    d.rounded_rectangle([s * 0.10, s * 0.46, s * 0.26, s * 0.80], radius=s * 0.06, fill=AMBER_DARK)
    d.rounded_rectangle([s * 0.74, s * 0.46, s * 0.90, s * 0.80], radius=s * 0.06, fill=AMBER_DARK)
    d.ellipse([s * 0.36, s * 0.24, s * 0.64, s * 0.48], fill=PINK)


def draw_c(d, s):
    """C: a round peppermint-style sweet filling an amber tile."""
    tile(d, s, fill=AMBER, edge=AMBER_DARK)
    cx = cy = s * 0.5
    r = s * 0.33
    d.ellipse([cx - r - s * 0.025, cy - r - s * 0.025, cx + r + s * 0.025, cy + r + s * 0.025], fill=AMBER_DARK)
    box = [cx - r, cy - r, cx + r, cy + r]
    for k in range(8):
        d.pieslice(box, k * 45 - 90, k * 45 - 45, fill=PINK if k % 2 == 0 else CREAM)
    q = r * 0.22
    d.ellipse([cx - q, cy - q, cx + q, cy + q], fill=CREAM)


DRAW = {"a": draw_a, "b": draw_b, "b_small": draw_b_small, "c": draw_c}

# The chosen icon (owner, 18 December 2026): B, with the simpler drawing below 32 px.
CHOSEN = "b"
SMALL_BELOW = 32
ICO_SIZES = (16, 20, 24, 32, 40, 48, 64, 128, 256)


def render(candidate, size):
    big = size * 8
    img = Image.new("RGBA", (big, big), (0, 0, 0, 0))
    DRAW[candidate](ImageDraw.Draw(img), big)
    return img.resize((size, size), Image.LANCZOS)


def chosen(size):
    return render(CHOSEN + "_small" if size < SMALL_BELOW and CHOSEN + "_small" in DRAW else CHOSEN, size)


def write_ico(path):
    """One drawing per size (not one image scaled), so the small sizes stay sharp."""
    imgs = [chosen(sz) for sz in ICO_SIZES]
    imgs[-1].save(path, format="ICO", sizes=[(sz, sz) for sz in ICO_SIZES], append_images=imgs[:-1])


def sheet(ico_path, out):
    """Every size stored in the .ico, at its real pixel size, on a light and a dark strip."""
    from PIL import ImageFont
    ico = Image.open(ico_path)
    sizes = sorted(ico.info["sizes"])
    font = ImageFont.truetype("/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf", 13)
    pad, label = 18, 22
    w = pad + sum(s[0] + pad for s in sizes)
    row = 256 + 2 * pad + label
    img = Image.new("RGB", (w, 2 * row), "white")
    d = ImageDraw.Draw(img)
    for r, (bg, ink) in enumerate([((243, 243, 243), (60, 60, 60)), ((32, 32, 32), (220, 220, 220))]):
        y0 = r * row
        d.rectangle([0, y0, w, y0 + row], fill=bg)
        x = pad
        for s in sizes:
            ico.size = s
            frame = ico.copy().convert("RGBA")
            y = y0 + pad + 256 - s[1]
            img.paste(frame, (x, y), frame)
            d.text((x, y0 + pad + 256 + 6), f"{s[0]}", fill=ink, font=font)
            x += s[0] + pad
    img.save(out)


if __name__ == "__main__":
    if sys.argv[1] == "--sheet":
        # python3 docs/tools/draw_icon.py --sheet <ico> <png>: every size at real pixels, light and dark
        sheet(sys.argv[2], sys.argv[3])
    elif sys.argv[1] == "--chosen":
        # python3 docs/tools/draw_icon.py --chosen <dir>: couch_bonbon.ico and couch_bonbon.png (256 px)
        out = sys.argv[2]
        write_ico(f"{out}/couch_bonbon.ico")
        chosen(256).save(f"{out}/couch_bonbon.png")
    else:
        cand, out = sys.argv[1], sys.argv[2]
        size = int(sys.argv[3]) if len(sys.argv) > 3 else 256
        render(cand, size).save(out)
