#!/usr/bin/env python3
"""The foil on the sweets: a relief, and how it reflects a small photo studio.

build.js runs it between its two halves:  python3 foil.py <work dir>

Reads the outlines mask-body/fan/stripes.png. Writes
- foil-pink.png and foil-mint.png: the finished sweets for the logo;
- part-body.png and part-fan.png: the relief alone, for the splash, whose shader
  (crates/couch_core/src/shaders/splash.wgsl) has the same studio and lights it live;
- part-shadow.png, and foil.json with the box of each part.
Units are the ones of mark.js. Needs NumPy and Pillow.
"""
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image

work = Path(sys.argv[1])
K = 8  # pixels per unit here; must match build.js
X0, Y0, W, H = -152, -78, 304, 156
# How far the body's bumps go in the part's red and green; the shader has it too.
BUMP = 0.8

yy, xx = np.mgrid[0 : H * K, 0 : W * K].astype("f4")
xx, yy = (xx + 0.5) / K + X0, (yy + 0.5) / K + Y0


def outline(name):
    return np.asarray(Image.open(work / f"mask-{name}.png").convert("RGBA"), dtype="f4")[..., 3] / 255


def blur(a, units):
    f, px = np.fft.rfft2(a), units * K
    fy, fx = np.fft.fftfreq(a.shape[0])[:, None], np.fft.rfftfreq(a.shape[1])[None]
    return np.fft.irfft2(f * np.exp(-2 * (np.pi * px) ** 2 * (fx * fx + fy * fy)), a.shape).astype("f4")


def noise(seed, units):
    a = blur(np.random.default_rng(seed).standard_normal(xx.shape).astype("f4"), units)
    return a / a.std()


def smooth(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def slope(h):
    gy, gx = np.gradient(h, 1 / K)
    return gx, gy


def unit(x, y, z):
    n = np.sqrt(x * x + y * y + z * z) + 1e-9
    return x / n, y / n, z / n


def folds(p, sharp):
    """Rounded hills with tight valleys between them."""
    return np.abs(np.sin(p / 2)) ** sharp


# ------------------------------------------------------------------ the relief


def pillow():
    """The body without its creases. The shader works this out for itself."""
    u, v, e = xx / 79, yy / 63, 2.25
    r = np.clip((np.abs(u) ** e + np.abs(v) ** e) ** (1 / e), 1e-4, 1)
    gx, gy = np.sign(u) * np.abs(u) ** (e - 1) / 79, np.sign(v) * np.abs(v) ** (e - 1) / 63
    n = np.sqrt(gx * gx + gy * gy) + 1e-9
    s = np.clip(r**1.55, 0, 0.995)
    return gx / n * s, gy / n * s, np.sqrt(1 - s * s)


def body_bumps(stripes):
    """Folds that gather at the twists, a few soft dents, and the pressed-in stripes."""
    seed, crinkle, e = 43, 0.75, 2.25
    u, v = xx / 79, yy / 63
    prof = np.sqrt(np.clip(1 - np.abs(u) ** e, 1e-3, 1))
    phi = np.arcsin(np.clip(v / prof, -1, 1))
    end, w = smooth(0.42, 1.0, np.abs(u)), noise(seed, 9) * 0.5
    gathers = 2.6 * folds(phi * 9 + w * 1.1 + np.sign(u) * 1.3, 0.8) + 0.9 * folds(phi * 17 + w * 1.6 + 2, 0.8)
    h = blur(end**1.6 * gathers * crinkle * prof, 0.45)
    h += crinkle * (0.60 * noise(seed + 1, 11) + 0.07 * noise(seed + 2, 3.4))
    (hx, hy), (sx, sy), nz = slope(h), slope(blur(stripes, 0.5)), pillow()[2]
    return sx * 0.5 - hx * nz * 0.8, sy * 0.5 - hy * nz * 0.8


def fan_normals():
    """The right-hand wrapper end: pleats from the twist outwards, cupped towards us."""
    seed, crinkle = 16, 0.75
    t = np.clip((xx - 60) / 76, 0, 1)
    half = np.interp(xx, [60, 64, 80, 100, 118, 140], [12, 13, 17, 37, 51, 52]).astype("f4")
    v, w = np.clip(yy / half, -1.1, 1.1), noise(seed, 8)
    pleats = folds(v * 4.0 * np.pi + 0.5 + w * 0.18, 1.15) + 0.20 * folds(v * 9.2 * np.pi + 1.7 + w * 0.3, 1.1)
    h = half * 0.23 * pleats * (0.45 + 0.55 * t) + crinkle * 0.45 * noise(seed + 1, 6) * t
    h = blur(h + 7.0 * np.sin(t * np.pi * 1.15), 1.0)
    gx, gy = slope(h)
    return unit(-gx, -gy - v * 0.18, np.full_like(gx, 0.85))


# ------------------------------------------------------------------ the studio (as in splash.wgsl)


def studio(n, degrees):
    a = np.deg2rad(degrees)
    nx, ny = n[0] * np.cos(a) - n[1] * np.sin(a), n[0] * np.sin(a) + n[1] * np.cos(a)
    nz = np.clip(n[2], 0, 1)
    rx, ry = 2 * nz * nx, -2 * nz * ny  # where it looks: right and up
    sky = 0.20 + 0.40 * smooth(-0.10, 0.95, ry)
    floor = 0.46 * smooth(-0.12, -0.80, ry) * (1 - 0.45 * smooth(-0.80, -1.0, ry))
    horizon = 1 - 0.44 * np.exp(-(((ry + 0.12 + 0.10 * rx) / 0.17) ** 2))
    key = smooth(-1.0, -0.78, rx) * smooth(0.12, -0.14, rx) * smooth(0.40, 0.63, ry) * smooth(1.07, 0.86, ry)
    rim = smooth(0.62, 0.99, rx) ** 1.6 * smooth(-0.55, -0.05, ry) * smooth(0.62, 0.10, ry)
    low = np.exp(-((rx + 0.72) ** 2 + (ry + 0.58) ** 2) / 0.05)
    return (sky + floor) * horizon, 2.3 * key + 0.85 * rim + 0.35 * low, floor, nz


def shade(n, degrees, tint, gloss):
    """What foil of this colour shows, as display values."""
    amb, lights, floor, nz = studio(n, degrees)
    amber = 1 + (np.array([1, 0.80, 0.52], "f4") - 1) * np.clip(floor * 1.6, 0, 1)[..., None]
    lights = lights[..., None] * gloss
    c = tint * (amb[..., None] * amber * 1.75 + lights * 0.62 + 0.035)
    c = c + (lights * 0.42 + ((1 - nz) ** 4 * amb)[..., None] * 0.55) * (0.35 + 0.65 * np.sqrt(tint))
    return c


def display(c):
    c = np.where(c > 0.62, 0.62 + (1 - np.exp(-(c - 0.62) / 0.38)) * 0.38, c)
    return np.clip(c, 0, 1) ** (1 / 2.2)


def light(h):
    return np.array([(int(h[i : i + 2], 16) / 255) ** 2.2 for i in (1, 3, 5)], "f4")


FOIL = {"pink": light("#F2476F"), "mint": light("#2FC2A8")}
SILVER = light("#FBF1E4")


def over(under, colour, a):
    a, b = a[..., None], under[..., 3:]
    out = a + b * (1 - a)
    return np.concatenate([(colour * a + under[..., :3] * b * (1 - a)) / np.maximum(out, 1e-6), out], -1)


def image(rgba):
    return Image.fromarray((np.clip(rgba, 0, 1) * 255 + 0.5).astype("u1"), "RGBA")


body, fan, stripes = (outline(n) for n in ("body", "fan", "stripes"))
bump, pleats, round_ = body_bumps(stripes), fan_normals(), pillow()
skin = unit(round_[0] + bump[0], round_[1] + bump[1], round_[2])
twist = 0.42 + 0.58 * smooth(0, 0.42, (xx - 60) / 76)
pinch = 1 - 0.45 * smooth(0.80, 1.0, np.abs(xx) / 79) * np.exp(-((yy / 16) ** 2))

for name, degrees, both_ends in (("pink", -52, False), ("mint", -24, True)):
    out = np.zeros((*xx.shape, 4), "f4")
    if both_ends:
        left = (-pleats[0][:, ::-1], pleats[1][:, ::-1], pleats[2][:, ::-1])
        out = over(out, display(shade(left, degrees, FOIL[name], 0.85) * twist[:, ::-1, None]), fan[:, ::-1])
    out = over(out, display(shade(pleats, degrees, FOIL[name], 0.85) * twist[..., None]), fan)
    tint = FOIL[name] * (1 - stripes[..., None]) + SILVER * stripes[..., None]
    out = over(out, display(shade(skin, degrees, tint, 1.0) * pinch[..., None]), body)
    image(out).resize((W * K // 2, H * K // 2), Image.LANCZOS).save(work / f"foil-{name}.png", optimize=True)

# ------------------------------------------------------------------ parts for the splash


def part(name, box, scale, channels, dither=False):
    """Cut a box out, at `scale` pixels per unit (2.84 is a 4K screen)."""
    x, y, w, h = box
    pw, ph = int(np.ceil(w * scale)), int(np.ceil(h * scale))
    crop = ((x - X0) * K, (y - Y0) * K, (x - X0 + pw / scale) * K, (y - Y0 + ph / scale) * K)
    planes = []
    for k, c in enumerate(channels):
        a = np.asarray(Image.fromarray(c.astype("f4"), "F").resize((pw, ph), Image.LANCZOS, box=crop))
        # A little noise, so that 8 bits don't show as steps in the reflections.
        a = a * 255 + (rng.random(a.shape) if dither and k < 2 else 0.5)
        planes.append(Image.fromarray(np.clip(np.floor(a), 0, 255).astype("u1"), "L"))
    Image.merge("RGBA", planes).save(work / f"part-{name}.png")
    boxes[name] = {"box": [x, y, pw / scale, ph / scale]}


rng, boxes, none = np.random.default_rng(1), {}, np.zeros_like(body)
part("body", (-82, -66, 164, 132), 2.84, [0.5 + bump[0] / BUMP / 2, 0.5 + bump[1] / BUMP / 2, stripes * body, body], True)
part("fan", (60, -56, 90, 112), 2.84, [0.5 + pleats[0] / 2, 0.5 + pleats[1] / 2, none, fan], True)
part("shadow", (-150, -76, 300, 152), 1.0, [none, none, none, blur(np.maximum(body, fan), 7.0)])
(work / "foil.json").write_text(json.dumps(boxes))
print("bumps reach", round(float(np.abs(np.array(bump) * (body > 0)).max()), 2), "of", BUMP)
