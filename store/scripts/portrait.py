#!/usr/bin/env python3
"""Draws the fictional "Margaret" profile picture the screenshots use: a flat illustration, not a
photo of anyone. Writes store/source/margaret.jpg (1024x1024).

    python3 store/scripts/portrait.py
"""
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parents[2]
S = 4  # drawn at 4x and scaled down, for smooth edges
W = 1024 * S


def box(cx, cy, rx, ry):
    return (S * (cx - rx), S * (cy - ry), S * (cx + rx), S * (cy + ry))


def main():
    img = Image.new("RGB", (W, W), (225, 217, 240))
    d = ImageDraw.Draw(img)
    # Background: a soft window-light glow.
    for i, r in enumerate(range(900, 300, -60)):
        shade = 225 + i * 2
        d.ellipse(box(380, 300, r, r), fill=(min(shade, 245), min(217 + i * 3, 240), 240))
    skin, skin_shadow = (238, 196, 168), (222, 174, 146)
    hair, hair_dark = (222, 222, 228), (190, 190, 200)
    # Shoulders: a teal cardigan over a cream blouse.
    d.ellipse(box(512, 1130, 430, 330), fill=(46, 110, 120))
    d.polygon([(S * 420, S * 800), (S * 604, S * 800), (S * 512, S * 960)], fill=(250, 244, 230))
    d.rectangle(box(512, 770, 62, 70), fill=skin_shadow)  # neck
    # Hair behind the face.
    d.ellipse(box(512, 440, 250, 270), fill=hair_dark)
    d.rounded_rectangle(box(512, 560, 240, 140), radius=S * 90, fill=hair_dark)
    # Face and ears.
    d.ellipse(box(300, 500, 34, 50), fill=skin_shadow)
    d.ellipse(box(724, 500, 34, 50), fill=skin_shadow)
    d.ellipse(box(512, 500, 205, 250), fill=skin)
    # Hair on top: a soft side-swept bob.
    d.chord(box(512, 380, 235, 190), 180, 360, fill=hair)
    d.pieslice(box(420, 360, 190, 150), 150, 330, fill=hair)
    d.ellipse(box(640, 330, 140, 90), fill=hair)
    # Eyes behind round glasses.
    for x in (430, 594):
        d.ellipse(box(x, 500, 13, 13), fill=(70, 55, 50))
        d.ellipse(box(x, 500, 58, 50), outline=(120, 90, 160), width=S * 8)
    d.line([(S * 488, S * 498), (S * 536, S * 498)], fill=(120, 90, 160), width=S * 8)
    # Brows, cheeks, nose and a warm smile.
    for x in (430, 594):
        d.arc(box(x, 432, 46, 20), 200, 340, fill=(170, 160, 165), width=S * 7)
        d.ellipse(box(x - 10, 585, 38, 22), fill=(240, 170, 160))
    d.arc(box(512, 560, 22, 30), 20, 160, fill=skin_shadow, width=S * 6)
    d.arc(box(512, 620, 70, 42), 20, 160, fill=(170, 80, 80), width=S * 9)
    img = img.filter(ImageFilter.GaussianBlur(S * 0.6)).resize((1024, 1024), Image.LANCZOS)
    out = ROOT / "store" / "source" / "margaret.jpg"
    out.parent.mkdir(parents=True, exist_ok=True)
    img.save(out, quality=92)


if __name__ == "__main__":
    main()
