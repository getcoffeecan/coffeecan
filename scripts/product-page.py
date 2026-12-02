#!/usr/bin/env python3
"""Draws the App Store product page banners and the Play feature graphic from the logo and a screenshot.

  media/store/product-page-3840x1646.png          the top of the product page
  media/store/product-page-search-3840x2560.png   search results, simpler so it reads small
  media/store/play/feature-1024x500.png           Google Play's feature graphic

Needs the logo masters (media/brand), the Mac overview screenshot
(scripts/store-screenshots.sh) and Pillow.
"""
import pathlib

from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = pathlib.Path(__file__).resolve().parent.parent
BRAND = ROOT / "media" / "brand"
STORE = ROOT / "media" / "store"
GROUND = Image.open(BRAND / "app-icon.png").convert("RGB").getpixel((5, 5))
INK, SOFT, SOFTER = (34, 24, 20), (96, 78, 64), (128, 108, 92)


def face(size: int, bold: bool = False) -> ImageFont.FreeTypeFont:
    font = ImageFont.truetype("/System/Library/Fonts/SFNS.ttf", size)
    if bold:
        try:
            font.set_variation_by_name("Bold")
        except OSError:
            pass
    return font


def the_mark(height: int) -> Image.Image:
    mark = Image.open(BRAND / "mark-on-light.png").convert("RGBA")
    mark = mark.crop(mark.getbbox())
    return mark.resize((round(mark.width * height / mark.height), height), Image.LANCZOS)


def card(canvas: Image.Image, shot: Image.Image, width: int, at: tuple, radius: int = 40) -> None:
    """A screenshot as a rounded card with a soft shadow."""
    shot = shot.resize((width, round(shot.height * width / shot.width)), Image.LANCZOS)
    mask = Image.new("L", shot.size, 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, *shot.size), radius=radius, fill=255)
    x, y = at
    shadow = Image.new("RGBA", canvas.size, (0, 0, 0, 0))
    ImageDraw.Draw(shadow).rounded_rectangle((x, y + 24, x + shot.width, y + shot.height + 24), radius=radius, fill=(60, 40, 20, 70))
    canvas.paste(shadow.filter(ImageFilter.GaussianBlur(40)), (0, 0), shadow.filter(ImageFilter.GaussianBlur(40)))
    canvas.paste(shot, at, mask)


def centred(draw: ImageDraw.ImageDraw, text: str, middle: int, y: int, font, fill) -> None:
    draw.text((middle - draw.textlength(text, font=font) / 2, y), text, font=font, fill=fill)


overview = Image.open(STORE / "mac" / "1-overview.png").convert("RGB")

# The product page: the name and the claim on the left, the whole window on the right.
page = Image.new("RGB", (3840, 1646), GROUND)
card(page, overview, 1900, (1730, 250), radius=36)
mark = the_mark(430)
page.paste(mark, (900 - mark.width // 2, 300), mark)
draw = ImageDraw.Draw(page)
centred(draw, "Coffee Can", 900, 800, face(150, True), INK)
centred(draw, "A private net worth tracker", 900, 1000, face(76), SOFT)
centred(draw, "Your data lives in your own Google Sheet.", 900, 1130, face(54), SOFTER)
centred(draw, "No server of ours. Nothing we can see.", 900, 1205, face(54), SOFTER)
page.save(STORE / "product-page-3840x1646.png", optimize=True)

# Search results: shown small, so the mark and the name over the figures alone.
search = Image.new("RGB", (3840, 2560), GROUND)
mark = the_mark(520)
search.paste(mark, (1920 - mark.width // 2, 190), mark)
draw = ImageDraw.Draw(search)
centred(draw, "Coffee Can", 1920, 770, face(210, True), INK)
centred(draw, "A private net worth tracker", 1920, 1040, face(104), SOFT)
figures = overview.crop((380, 130, 2000, 1000))
width = 2500
height = round(figures.height * width / figures.width)
card(search, figures, width, ((3840 - width) // 2, 1300), radius=48)
search.save(STORE / "product-page-search-3840x2560.png", optimize=True)

# Google Play's feature graphic, 1024x500: the mark beside the name and the claim. Drawn at twice the size and
# reduced. Play can lay a play button over the middle and crops the edges, so nothing that matters is there.
play = Image.new("RGB", (2048, 1000), GROUND)
mark = the_mark(620)
play.paste(mark, (470 - mark.width // 2, 190), mark)
draw = ImageDraw.Draw(play)
draw.text((860, 300), "Coffee Can", font=face(156, True), fill=INK)
draw.text((866, 500), "A private net worth tracker", font=face(72), fill=SOFT)
draw.text((866, 610), "Your data lives in your own Google Sheet.", font=face(50), fill=SOFTER)
(STORE / "play").mkdir(exist_ok=True)
play.resize((1024, 500), Image.LANCZOS).save(STORE / "play" / "feature-1024x500.png", optimize=True)
print("wrote", STORE / "product-page-3840x1646.png", "product-page-search-3840x2560.png and play/feature-1024x500.png")
