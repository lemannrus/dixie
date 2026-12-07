#!/usr/bin/env python3
"""Build Dixie's avatar pack layers (ui/public/avatars/dixie) from AI-generated stills.

The crop, alignment and ellipses below are tuned for Dixie's source images; for
your own character copy this script and adjust them, or make the layers in any
editor. The pack format is in docs/avatars.md; check a pack with tools/avatar/check.py.

Inputs (one character, generated as edits of each other):
  talk.jpg   eyes open, mouth slightly open   <- defines the frame
  blink.jpg  same frame, eyes closed
  open.jpg   same frame, mouth wide open
  base.jpg   eyes open, mouth closed, but a slightly different framing:
             its mouth is aligned onto talk.jpg and blended in

Outputs (WebP):
  base.webp          idle frame (mouth closed, eyes open)
  mouth-half.webp    mouth patch with soft alpha
  mouth-open.webp    mouth + chin patch with soft alpha
  eyes-closed.webp   eyelids patch with soft alpha
  glow.webp          neon lines / eyes only (additive glow layer)

Usage: python3 tools/avatar/build_assets.py <src-dir> [--search] [--out <pack-dir>]
Needs Pillow and numpy.
"""

import math
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

OUT = Path(__file__).resolve().parents[2] / "ui/public/avatars/dixie"
# Crop (in talk.jpg pixels): head and shoulders, square.
CROP = (150, 250, 1250, 1350)
SIZE = 640
# base.jpg -> talk.jpg similarity transform (scale, degrees, dx, dy); --search re-estimates.
ALIGN = (0.98, 0.5, -24, -16)
# Soft ellipses (cx, cy, rx, ry, feather) in talk.jpg pixels.
MOUTH_CLOSED = (688, 968, 150, 85, 28)
MOUTH_HALF = (705, 970, 150, 100, 26)
MOUTH_OPEN = (705, 1010, 200, 170, 30)
EYES = (690, 675, 265, 90, 24)


def affine(img, size, s, rot, tx, ty):
    c, sn = math.cos(math.radians(rot)), math.sin(math.radians(rot))
    ia, ib, ic, idd = c / s, sn / s, -sn / s, c / s
    coeffs = (ia, ib, -(ia * tx + ib * ty), ic, idd, -(ic * tx + idd * ty))
    return img.transform(size, Image.AFFINE, coeffs, resample=Image.BICUBIC)


def search_align(base, talk):
    """Brute-force scale/rotation/shift maximizing correlation on eyes+nose."""
    k = 4
    w, h = talk.size
    b = np.asarray(talk.convert("L").resize((w // k, h // k)), np.float32)
    a = base.convert("L").resize((base.size[0] // k, base.size[1] // k))
    x0, y0, x1, y1 = (v // k for v in (500, 560, 1020, 900))
    bc = b[y0:y1, x0:x1]
    bc = (bc - bc.mean()) / bc.std()

    def score(p):
        s, rot, tx, ty = p
        wa = np.asarray(affine(a, (w // k, h // k), s, rot, tx, ty), np.float32)[y0:y1, x0:x1]
        wa = (wa - wa.mean()) / (wa.std() + 1e-6)
        return float((wa * bc).mean())

    best = max(
        ((s, r, tx, ty) for s in np.arange(0.80, 1.08, 0.03) for r in range(-8, 9, 2)
         for tx in range(-60, 40, 6) for ty in range(-60, 60, 6)),
        key=score,
    )
    s0, r0, tx0, ty0 = best
    best = max(
        ((s, r, tx, ty) for s in np.arange(s0 - 0.03, s0 + 0.031, 0.01) for r in np.arange(r0 - 2, r0 + 2.1, 0.5)
         for tx in range(tx0 - 6, tx0 + 7, 2) for ty in range(ty0 - 6, ty0 + 7, 2)),
        key=score,
    )
    s, r, tx, ty = best
    return (round(float(s), 3), float(r), tx * k, ty * k)


def ellipse_mask(size, cx, cy, rx, ry, feather):
    m = Image.new("L", size, 0)
    ImageDraw.Draw(m).ellipse((cx - rx, cy - ry, cx + rx, cy + ry), fill=255)
    return m.filter(ImageFilter.GaussianBlur(feather))


def finish(img):
    return img.crop(CROP).resize((SIZE, SIZE), Image.LANCZOS)


def patch(src, ellipse):
    rgba = src.convert("RGBA")
    rgba.putalpha(ellipse_mask(src.size, *ellipse))
    return finish(rgba)


def glow_layer(img):
    """Keep only saturated orange/yellow light (neon lines, eyes, HUD)."""
    hsv = np.asarray(img.convert("HSV"), np.float32) / 255.0
    h, s, v = hsv[..., 0] * 360, hsv[..., 1], hsv[..., 2]
    m = ((h > 12) & (h < 55) & (s > 0.55) & (v > 0.62)).astype(np.float32) * np.clip((v - 0.62) / 0.3, 0, 1)
    mask = Image.fromarray((m * 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(1.5))
    rgba = img.convert("RGBA")
    rgba.putalpha(mask)
    return rgba


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    src = Path(sys.argv[1])
    out = Path(sys.argv[sys.argv.index("--out") + 1]) if "--out" in sys.argv else OUT
    talk = Image.open(src / "talk.jpg").convert("RGB")
    blink = Image.open(src / "blink.jpg").convert("RGB")
    wide = Image.open(src / "open.jpg").convert("RGB")
    base = Image.open(src / "base.jpg").convert("RGB")
    align = search_align(base, talk) if "--search" in sys.argv else ALIGN
    print("align", align)

    aligned = affine(base, talk.size, *align)
    idle = Image.composite(aligned, talk, ellipse_mask(talk.size, *MOUTH_CLOSED))

    out.mkdir(parents=True, exist_ok=True)
    finish(idle).save(out / "base.webp", quality=82, method=6)
    patch(talk, MOUTH_HALF).save(out / "mouth-half.webp", quality=82, method=6)
    patch(wide, MOUTH_OPEN).save(out / "mouth-open.webp", quality=82, method=6)
    patch(blink, EYES).save(out / "eyes-closed.webp", quality=82, method=6)
    finish(glow_layer(idle)).save(out / "glow.webp", quality=82, method=6)
    for f in sorted(out.glob("*.webp")):
        print(f"{f.name:18s} {f.stat().st_size // 1024} KB")


if __name__ == "__main__":
    main()
