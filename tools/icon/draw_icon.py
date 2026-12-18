#!/usr/bin/env python3
"""Draw the Couch Bonbon icon (our own drawing, D-010).

    python3 tools/icon/draw_icon.py <candidate a|b|c> <out.png> [size]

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


DRAW = {"a": draw_a, "b": draw_b, "c": draw_c}


def render(candidate, size):
    big = size * 8
    img = Image.new("RGBA", (big, big), (0, 0, 0, 0))
    DRAW[candidate](ImageDraw.Draw(img), big)
    return img.resize((size, size), Image.LANCZOS)


if __name__ == "__main__":
    cand, out = sys.argv[1], sys.argv[2]
    size = int(sys.argv[3]) if len(sys.argv) > 3 else 256
    render(cand, size).save(out)
