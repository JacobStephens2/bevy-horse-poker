#!/usr/bin/env python3
"""Generate the Android launcher icon: two poker cards (A-spade / A-heart) on
green felt. Renders a base image then downsamples into the mipmap densities."""
import os
from PIL import Image, ImageDraw, ImageFont

HERE = os.path.dirname(os.path.abspath(__file__))
FONT = os.path.join(HERE, "assets/fonts/DejaVuSans.ttf")
BASE = 432
GREEN = (14, 86, 43, 255)
GREEN_DK = (9, 60, 30, 255)
CREAM = (245, 244, 236, 255)
BLACK = (20, 20, 20, 255)
RED = (196, 30, 30, 255)


def card(rank, suit, ink, angle):
    """A white rounded card with a rank+suit corner and a big centre pip."""
    w, h = 168, 236
    img = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    d.rounded_rectangle([0, 0, w - 1, h - 1], radius=22, fill=CREAM,
                        outline=(0, 0, 0, 40), width=3)
    big = ImageFont.truetype(FONT, 120)
    small = ImageFont.truetype(FONT, 46)
    # centre suit
    d.text((w / 2, h / 2), suit, font=big, fill=ink, anchor="mm")
    # top-left rank + suit
    d.text((18, 12), rank, font=small, fill=ink, anchor="la")
    d.text((20, 60), suit, font=ImageFont.truetype(FONT, 40), fill=ink, anchor="la")
    return img.rotate(angle, expand=True, resample=Image.BICUBIC)


def main():
    img = Image.new("RGBA", (BASE, BASE), GREEN_DK)
    # soft centred felt highlight on its own layer, then composited
    glow = Image.new("RGBA", (BASE, BASE), (0, 0, 0, 0))
    gd = ImageDraw.Draw(glow)
    cx, cy, r = BASE / 2, BASE * 0.42, BASE * 0.62
    gd.ellipse([cx - r, cy - r, cx + r, cy + r], fill=(*GREEN[:3], 235))
    img.alpha_composite(glow)

    left = card("A", "♠", BLACK, 12)   # A spade, tilted left
    right = card("A", "♥", RED, -12)    # A heart, tilted right
    img.alpha_composite(left, (54, 118))
    img.alpha_composite(right, (BASE - right.width - 54, 118))

    img.save(os.path.join(HERE, "icon-512.png"))

    densities = {
        "mdpi": 48, "hdpi": 72, "xhdpi": 96, "xxhdpi": 144, "xxxhdpi": 192,
    }
    for name, size in densities.items():
        d_dir = os.path.join(HERE, "res", f"mipmap-{name}")
        os.makedirs(d_dir, exist_ok=True)
        img.resize((size, size), Image.LANCZOS).save(
            os.path.join(d_dir, "ic_launcher.png"))
    print("icons written to res/mipmap-*/ic_launcher.png")


if __name__ == "__main__":
    main()
