#!/usr/bin/env python3
"""Draws the store graphics from the app's own assets and spec/design-tokens.json (Pillow only).

    python3 store/scripts/graphics.py

Writes store/graphics/play-icon-512.png (app/assets/icon.png scaled to 512x512) and
store/graphics/feature-graphic-1024x500.png (the logo, the name and the tagline on the
brand purple).
"""
import json
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "store" / "graphics"
TOKENS = json.loads((ROOT / "spec" / "design-tokens.json").read_text())
PRIMARY = TOKENS["palette"]["primary"]
SECONDARY = TOKENS["palette"]["secondary"]
FONT_DIR = Path("/usr/share/fonts/truetype/noto")


def hex_rgb(value):
    value = value.lstrip("#")
    return tuple(int(value[i : i + 2], 16) for i in (0, 2, 4))


def font(weight, size):
    return ImageFont.truetype(str(FONT_DIR / f"NotoSans-{weight}.ttf"), size)


def play_icon():
    icon = Image.open(ROOT / "app" / "assets" / "icon.png").convert("RGBA")
    icon.resize((512, 512), Image.LANCZOS).save(OUT / "play-icon-512.png", optimize=True)


def feature_graphic():
    w, h = 1024, 500
    # A gentle diagonal from the darkest brand purple to the one a step lighter.
    top, bottom = hex_rgb(PRIMARY["900"]), hex_rgb(PRIMARY["800"])
    img = Image.new("RGB", (w, h))
    px = img.load()
    for y in range(h):
        for x in range(w):
            t = (x / w * 0.6 + y / h * 0.4)
            px[x, y] = tuple(round(a + (b - a) * t) for a, b in zip(top, bottom))
    draw = ImageDraw.Draw(img)
    # Soft rings behind the logo, in the lighter purples.
    cx, cy = 250, 250
    for r, shade in ((235, "700"), (205, "800")):
        draw.ellipse((cx - r, cy - r, cx + r, cy + r), fill=hex_rgb(PRIMARY[shade]))
    logo = Image.open(ROOT / "app" / "assets" / "logo_full.webp").convert("RGBA")
    logo = logo.resize((360, 360), Image.LANCZOS)
    img.paste(logo, (cx - 180, cy - 180), logo)

    x = 500
    white = (255, 255, 255)
    draw.text((x, 128), "Back to Safety", font=font("Bold", 64), fill=white)
    draw.rectangle((x + 2, 222, x + 92, 228), fill=hex_rgb(SECONDARY["100"]))
    tagline = ["Emergency search guidance,", "ready when minutes matter."]
    for i, line in enumerate(tagline):
        draw.text((x, 252 + i * 46), line, font=font("Medium", 34), fill=hex_rgb(PRIMARY["100"]))
    img.save(OUT / "feature-graphic-1024x500.png", optimize=True)


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    play_icon()
    feature_graphic()
