#!/usr/bin/env python3
"""Adds the trial and price banner to the first App Store screenshot of each set.

Apple wants a free trial and what follows it stated where a buyer sees it, and
asks for it on the first screenshot. For media/store/mac and media/store/iphone
this writes 1-overview-banner.png beside 1-overview.png: the same picture, a
little smaller, under a band that says it. Upload the banner one in its place.
It also flattens every picture: a window capture, and a simulator's screen,
has see-through corners, which the App Store does not take.
scripts/store-screenshots.sh runs this after taking the pictures. Needs Pillow.
"""
import pathlib

from PIL import Image, ImageDraw, ImageFont

ROOT = pathlib.Path(__file__).resolve().parent.parent
STORE = ROOT / "media" / "store"
TEXT = "Free for 14 days, then a one-time $19.99 unlock. No subscription."
BAND = (22, 22, 22)
INK = (252, 251, 248)
FONTS = ["/System/Library/Fonts/SFNS.ttf", "/System/Library/Fonts/Helvetica.ttc"]


def font_to_fit(draw: ImageDraw.ImageDraw, text: str, width: int, start: int) -> ImageFont.FreeTypeFont:
    path = next(p for p in FONTS if pathlib.Path(p).exists())
    size = start
    while size > 12:
        font = ImageFont.truetype(path, size)
        if draw.textlength(text, font=font) <= width:
            return font
        size -= 2
    return ImageFont.truetype(path, 12)


def lines_for(draw: ImageDraw.ImageDraw, width: int, height: int):
    """One line where it fits at a readable size, otherwise two."""
    one = font_to_fit(draw, TEXT, width, round(height * 0.34))
    if one.size >= height * 0.26:
        return [TEXT], one
    first, second = "Free for 14 days, then a one-time $19.99 unlock.", "No subscription."
    return [first, second], font_to_fit(draw, first, width, round(height * 0.26))


def flatten(source: pathlib.Path) -> None:
    """Fills a capture's see-through corners with the colour of the page."""
    shot = Image.open(source)
    if shot.mode != "RGBA":
        return
    ground = shot.convert("RGB").getpixel((shot.width // 2, 6))
    plain = Image.new("RGB", shot.size, ground)
    plain.paste(shot, (0, 0), shot)
    plain.save(source, optimize=True)


def banner(source: pathlib.Path) -> pathlib.Path:
    shot = Image.open(source).convert("RGB")
    width, height = shot.size
    band = round(height * (0.075 if width > height else 0.085))
    canvas = Image.new("RGB", (width, height), shot.getpixel((width - 8, height - 8)))
    # The screenshot, whole, in what is left under the band.
    scale = (height - band) / height
    small = shot.resize((round(width * scale), height - band), Image.LANCZOS)
    canvas.paste(small, ((width - small.width) // 2, band))
    draw = ImageDraw.Draw(canvas)
    draw.rectangle((0, 0, width, band), fill=BAND)
    lines, font = lines_for(draw, round(width * 0.9), band)
    gap = round(font.size * 0.28)
    total = len(lines) * font.size + (len(lines) - 1) * gap
    y = (band - total) // 2
    for line in lines:
        box = draw.textbbox((0, 0), line, font=font)
        draw.text(((width - (box[2] - box[0])) // 2 - box[0], y - box[1] + (font.size - (box[3] - box[1])) // 2), line, font=font, fill=INK)
        y += font.size + gap
    out = source.with_name(source.stem + "-banner.png")
    canvas.save(out, optimize=True)
    return out


for picture in sorted(STORE.glob("*/*.png")):
    flatten(picture)

for kind in ("mac", "iphone"):
    first = STORE / kind / "1-overview.png"
    if first.exists():
        print(banner(first).relative_to(ROOT))
