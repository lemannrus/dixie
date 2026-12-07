#!/usr/bin/env python3
"""Check Dixie avatar packs before a pull request (CI runs this too).

Usage:
  python3 tools/avatar/check.py ui/public/avatars/<id> [more packs...]
  python3 tools/avatar/check.py --all
  python3 tools/avatar/check.py ui/public/avatars/<id> --preview preview.png

--preview writes a strip: idle, talking (half / wide mouth), blinking and the
glow layer, to eyeball the alignment of the patches.

Rules: docs/avatars.md. The core (core/src/avatars.rs) enforces the same
manifest rules at runtime; this script adds the contribution limits
(image size, file weight, no stray files). Needs Pillow.
"""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
AVATARS = ROOT / "ui/public/avatars"
FORMAT = 1
SIZE = 640
MAX_LAYER_KB = 256
MAX_TOTAL_KB = 768
LAYERS = ("base", "mouth_half", "mouth_open", "eyes_closed", "glow")
FIELDS = {"format", "name", "author", "license", "url", "layers", "eyes", "max_open", "tint", "personality"}
STATES = ("connecting", "idle", "listening", "thinking", "looking", "speaking", "error")
# Extra files a pack may carry besides the manifest and its layers.
ALLOWED_EXTRA = {"README.md", "LICENSE", "LICENSE.txt"}
ID_RE = re.compile(r"^[a-z0-9][a-z0-9-]{0,31}$")
FILE_RE = re.compile(r"^[A-Za-z0-9_-][A-Za-z0-9._-]{0,63}$")
COLOR_RE = re.compile(r"^#[0-9a-fA-F]{6}$")
# Common SPDX ids for artwork; anything else is flagged for a human look.
KNOWN_LICENSES = {"CC0-1.0", "CC-BY-4.0", "CC-BY-SA-4.0", "MIT"}


def check(pack: Path) -> tuple[list[str], list[str], dict]:
    """Returns (errors, warnings, layers by role) for one pack folder."""
    errors: list[str] = []
    warnings: list[str] = []
    images: dict = {}
    if not ID_RE.match(pack.name):
        errors.append(f"folder name `{pack.name}`: use a-z, 0-9 and '-', up to 32 chars")
    manifest_path = pack / "avatar.json"
    if not manifest_path.is_file():
        return errors + ["avatar.json is missing"], warnings, images
    try:
        m = json.loads(manifest_path.read_text(encoding="utf-8"))
    except (json.JSONDecodeError, UnicodeDecodeError) as e:
        return errors + [f"avatar.json: {e}"], warnings, images
    if not isinstance(m, dict):
        return errors + ["avatar.json must be an object"], warnings, images

    for k in sorted(set(m) - FIELDS):
        errors.append(f"unknown field `{k}`")
    if m.get("format") != FORMAT:
        errors.append(f"`format` must be {FORMAT}")
    for k in ("name", "author", "license"):
        v = m.get(k)
        if not isinstance(v, str) or not v.strip() or len(v) > 64:
            errors.append(f"`{k}` must be a 1-64 character string")
    if isinstance(m.get("license"), str) and m["license"] not in KNOWN_LICENSES:
        warnings.append(f"license `{m['license']}` is unusual; preferred: {', '.join(sorted(KNOWN_LICENSES))}")
    if "url" in m and not (isinstance(m["url"], str) and m["url"].startswith("https://")):
        errors.append("`url` must be an https:// link")

    eyes = m.get("eyes", [])
    if not (isinstance(eyes, list) and len(eyes) <= 4 and all(
        isinstance(e, list) and len(e) == 2 and all(isinstance(v, (int, float)) and 0 <= v <= SIZE for v in e)
        for e in eyes
    )):
        errors.append(f"`eyes` must be up to 4 [x, y] points within 0..{SIZE}")
    mo = m.get("max_open", 0.35)
    if not (isinstance(mo, (int, float)) and 0 <= mo <= 1):
        errors.append("`max_open` must be a number within 0..1")
    tint = m.get("tint", {})
    if not isinstance(tint, dict):
        errors.append("`tint` must be an object")
    else:
        for state, color in tint.items():
            if state not in STATES:
                errors.append(f"`tint`: unknown state `{state}` (expected {', '.join(STATES)})")
            elif not (isinstance(color, str) and COLOR_RE.match(color)):
                errors.append(f"`tint.{state}`: expected #rrggbb")

    if "personality" in m:
        p = m["personality"]
        if not isinstance(p, str) or not p.strip() or len(p) > 240:
            errors.append("`personality` must be a 1-240 character string")

    layers = m.get("layers")
    if not isinstance(layers, dict) or "base" not in layers:
        return errors + ["`layers.base` is required"], warnings, images
    for k in sorted(set(layers) - set(LAYERS)):
        errors.append(f"unknown layer `{k}` (expected {', '.join(LAYERS)})")

    total = 0
    declared = set()
    for role in LAYERS:
        name = layers.get(role)
        if name is None:
            continue
        if not (isinstance(name, str) and FILE_RE.match(name) and name.lower().endswith((".webp", ".png"))):
            errors.append(f"layer `{role}`: `{name}` must be a plain .webp or .png file name")
            continue
        declared.add(name)
        path = pack / name
        if not path.is_file():
            errors.append(f"layer `{role}`: {name} is missing")
            continue
        kb = path.stat().st_size / 1024
        total += kb
        if kb > MAX_LAYER_KB:
            errors.append(f"{name}: {kb:.0f} KB, limit {MAX_LAYER_KB} KB (try WebP, quality ~80)")
        try:
            img = Image.open(path)
            img.load()
        except Exception as e:  # noqa: BLE001 - any decode failure is the author's problem to see
            errors.append(f"{name}: cannot decode ({e})")
            continue
        if img.size != (SIZE, SIZE):
            errors.append(f"{name}: {img.size[0]}x{img.size[1]}, must be {SIZE}x{SIZE}")
            continue
        rgba = img.convert("RGBA")
        alpha = rgba.getchannel("A")
        lo, hi = alpha.getextrema()
        if role == "base" and lo < 250:
            warnings.append(f"{name}: base has transparent pixels; it should be an opaque picture")
        if role != "base" and lo > 5:
            errors.append(f"{name}: {role} must be transparent outside the changed area")
        if role != "base" and hi < 5:
            errors.append(f"{name}: {role} is fully transparent")
        images[role] = rgba
    if total > MAX_TOTAL_KB:
        errors.append(f"pack weighs {total:.0f} KB, limit {MAX_TOTAL_KB} KB")
    if "mouth_half" not in images:
        warnings.append("no `mouth_half` layer: the mouth won't move while she talks")

    for f in sorted(pack.iterdir()):
        if f.name in declared or f.name == "avatar.json" or f.name in ALLOWED_EXTRA or f.name == ".DS_Store":
            continue
        errors.append(f"stray file `{f.name}` (only avatar.json, its layers and {', '.join(sorted(ALLOWED_EXTRA))})")
    return errors, warnings, images


def preview(images: dict, out: Path) -> None:
    base = images["base"]

    def on(*roles: str, alpha: float = 1.0) -> Image.Image:
        img = base.copy()
        for r in roles:
            if r in images:
                layer = images[r]
                if alpha < 1:
                    a = layer.getchannel("A").point(lambda v: int(v * alpha))
                    layer = layer.copy()
                    layer.putalpha(a)
                img.alpha_composite(layer)
        return img

    frames = [base, on("mouth_half"), on("mouth_half", "mouth_open"), on("eyes_closed")]
    if "glow" in images:
        dark = Image.new("RGBA", base.size, (0, 0, 0, 255))
        dark.alpha_composite(images["glow"])
        frames.append(dark)
    t = 320
    strip = Image.new("RGB", (t * len(frames), t))
    for i, f in enumerate(frames):
        strip.paste(f.convert("RGB").resize((t, t), Image.LANCZOS), (i * t, 0))
    strip.save(out)
    print(f"preview: {out}  (idle | talking | wide mouth | blink{' | glow' if 'glow' in images else ''})")


def main() -> int:
    args = sys.argv[1:]
    out = None
    if "--preview" in args:
        i = args.index("--preview")
        if i + 1 >= len(args):
            sys.exit("--preview needs an output file")
        out = Path(args[i + 1])
        del args[i : i + 2]
    if args == ["--all"]:
        packs = sorted(p for p in AVATARS.iterdir() if p.is_dir())
    elif args:
        packs = [Path(a) for a in args]
    else:
        sys.exit(__doc__)
    if out and len(packs) != 1:
        sys.exit("--preview works with one pack")

    failed = False
    for pack in packs:
        errors, warnings, images = check(pack)
        print(f"{'FAIL' if errors else 'ok  '} {pack}")
        for e in errors:
            print(f"  error: {e}")
        for w in warnings:
            print(f"  warning: {w}")
        failed |= bool(errors)
        if out and not errors:
            preview(images, out)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
