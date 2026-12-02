#!/usr/bin/env python3
"""Sets each store screenshot under a caption, as a card on the brand's ground.

  scripts/caption-screenshots.py RAW_DIR OUT_DIR WIDTHxHEIGHT [SHOT=PART ...]

RAW_DIR holds the plain captures, named as in CAPTIONS below; OUT_DIR gets one picture
of the size given for each. The capture is cut at a clean line (a band of empty ground
between rows) so that nothing ends mid-row, and above the system's home bar.
Needs the logo masters (media/brand) for the ground's colour, and Pillow.
"""
import pathlib
import sys

from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = pathlib.Path(__file__).resolve().parent.parent
GROUND = Image.open(ROOT / "media" / "brand" / "app-icon.png").convert("RGB").getpixel((5, 5))
INK = (34, 24, 20)

# In the order they are shown in the stores.
CAPTIONS = {
    "1-overview": "Everything you own,\nin one private total",
    "2-privacy": "Your data stays in your own\nGoogle account. We never see it.",
    "3-holding": "See what you put in\nand what it grew to",
    "4-performance": "Real returns,\nnot just balances",
    "5-income": "Know what income\nis coming",
    "6-composition": "See how it's all split",
    "7-rental": "Property and\nprivate assets too",
    "8-review": "A gentle reminder when\nsomething needs updating",
}


def face(size: int) -> ImageFont.FreeTypeFont:
    font = ImageFont.truetype("/System/Library/Fonts/SFNS.ttf", size)
    try:
        font.set_variation_by_name("Bold")
    except OSError:
        pass
    return font


def flat(raw: pathlib.Path) -> Image.Image:
    """The capture with nothing see-through: a Mac window comes with clear corners."""
    image = Image.open(raw).convert("RGBA")
    ground = Image.new("RGBA", image.size, image.getpixel((image.width // 2, 6)))
    return Image.alpha_composite(ground, image).convert("RGB")


def sidebar(shot: Image.Image) -> int:
    """Where a sidebar ends, in pixels from the left, or 0 when the capture has none: the first upright line
    that runs unbroken down the middle of the capture, a little way in from the left."""
    grey = shot.convert("L")
    top, foot = int(shot.height * 0.25), int(shot.height * 0.75)
    for x in range(int(shot.width * 0.12), int(shot.width * 0.36)):
        column = grey.crop((x, top, x + 1, foot)).tobytes()
        before = grey.crop((x - 3, top, x - 2, foot)).tobytes()
        if max(column) - min(column) < 4 and abs(column[0] - before[0]) >= 4 and max(before) - min(before) < 60:
            return x + 2
    return 0


def clean_cut(shot: Image.Image, most: int) -> int:
    """Where to end the capture, at or above `most`: in a band of empty ground near the foot, so that it ends
    between two sections and not mid-row."""
    most = min(most, shot.height)
    # A sidebar has rows of its own: the page alone is judged.
    left = sidebar(shot) or int(shot.width * 0.04)
    strip = shot.crop((left, 0, shot.width - int(shot.width * 0.04), most)).convert("L")
    width = strip.width
    data = strip.tobytes()

    def spread(y: int) -> int:
        row = data[y * width:(y + 1) * width]
        return max(row) - min(row)

    # A row with nothing on it, or the faint rule between two rows of a list: a line a pixel or two tall with
    # empty ground just above and just below it.
    def empty(y: int) -> bool:
        if spread(y) < 5:
            return True
        return spread(y) < 40 and 4 <= y < most - 4 and spread(y - 4) < 5 and spread(y + 4) < 5

    least = max(10, shot.width // 100)
    decent = min(shot.width // 45, 32)
    bands = []
    y = most - 1
    while y > most * 0.74:
        if empty(y):
            top = y
            while top > 0 and empty(top - 1):
                top -= 1
            # The foot of the capture itself is no band: what was cut there is unknown.
            if y - top + 1 >= least and y < most - 1:
                bands.append((y - top + 1, top, y))
            y = top - 1
        else:
            y -= 1
    if not bands:
        return most
    # The lowest band of a decent height, to show as much as fits; failing that the tallest.
    fit = [band for band in bands if band[0] >= decent] or [max(bands)]
    tall, top, bottom = fit[0]
    # Not just under a heading with nothing after it: when all that lies between this band and the one above
    # is a single short line, the cut goes above that line.
    if len(fit) > 1 and top - fit[1][2] < shot.width // 20:
        tall, top, bottom = fit[1]
    return min(bottom, top + max(least, min(tall, shot.width // 28)))


def close_up(shot: Image.Image, most: int) -> Image.Image:
    """A screen with its content in the middle (the sign-in screen) is taller than the card shows, which
    would leave the content low or cut. It is set again in the middle of the `most` rows that fit."""
    grey = shot.convert("L")
    width = grey.width
    data = grey.tobytes()

    def empty(y: int) -> bool:
        row = data[y * width:(y + 1) * width]
        return max(row) - min(row) < 5

    start = int(shot.height * 0.06)
    end = start
    while end < shot.height and empty(end):
        end += 1
    if end - start <= shot.height * 0.14 or end >= shot.height:
        return shot
    # What is in the middle is set in the middle of as much as the card shows.
    # From above the system's home bar.
    foot = int(shot.height * 0.96)
    while foot > end and empty(foot):
        foot -= 1
    most = min(most, shot.height)
    result = Image.new("RGB", (shot.width, most), shot.getpixel((4, end - 2)))
    result.paste(shot.crop((0, 0, shot.width, start)), (0, 0))
    content = shot.crop((0, end, shot.width, foot + 1))
    result.paste(content, (0, start + max(0, (most - start - content.height) // 2)))
    return result


def caption(raw: pathlib.Path, out: pathlib.Path, width: int, height: int, text: str, part: float = 1.0) -> None:
    canvas = Image.new("RGB", (width, height), GROUND)
    draw = ImageDraw.Draw(canvas)
    upright = height >= width
    # One size of type and one height of caption for the whole set, so that every card starts at the same place:
    # the size at which the longest line of any caption keeps its margins, and room for two lines when upright.
    size = round(width * 0.062) if upright else round(height * 0.052)
    every = [line for words in CAPTIONS.values() for line in (words.split("\n") if upright else [words.replace("\n", " ")])]
    while max(draw.textlength(line, font=face(size)) for line in every) > width * 0.88:
        size -= 1
    font = face(size)
    lines = text.split("\n") if upright else [text.replace("\n", " ")]
    y = round(height * 0.05) if upright else round(height * 0.055)
    rows = 2 if upright else 1
    # A caption of one line sits in the middle of the two lines' height.
    offset = round(size * 1.22) * (rows - len(lines)) // 2
    for index, line in enumerate(lines):
        draw.text(((width - draw.textlength(line, font=font)) / 2, y + offset + index * round(size * 1.22)), line, font=font, fill=INK)
    y += rows * round(size * 1.22)
    top = y + round(size * 0.75)
    foot = round(height * 0.035)

    shot = flat(raw)
    card_width = round(width * (0.86 if upright else 0.84))
    scale = card_width / shot.width
    # `part` holds a shot to less than the card could show, where what comes next is better left out.
    most = int((height - top - foot) / scale * part)
    centred = close_up(shot, most)
    cut = centred.height if centred is not shot else clean_cut(shot, most)
    shot = centred
    shot = shot.crop((0, 0, shot.width, cut))
    edge = sidebar(shot)
    if edge:
        # The sidebar is cut wherever the page is: what is left of a row there is painted over.
        side = shot.crop((0, 0, edge - 4, cut)).convert("L")
        rows = side.tobytes()
        y = cut - 1
        while y > 0 and max(rows[y * side.width:(y + 1) * side.width]) - min(rows[y * side.width:(y + 1) * side.width]) >= 5:
            y -= 1
        if y < cut - 1:
            ImageDraw.Draw(shot).rectangle((0, y, side.width, cut), fill=shot.getpixel((4, y)))
    shot = shot.resize((card_width, round(cut * scale)), Image.LANCZOS)
    radius = round(card_width * (0.055 if upright else 0.02))
    x = (width - card_width) // 2
    mask = Image.new("L", shot.size, 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, shot.width - 1, shot.height - 1), radius=radius, fill=255)
    shadow = Image.new("RGBA", canvas.size, (0, 0, 0, 0))
    drop = round(width * 0.012)
    ImageDraw.Draw(shadow).rounded_rectangle((x, top + drop, x + shot.width, top + shot.height + drop), radius=radius, fill=(70, 45, 20, 60))
    shadow = shadow.filter(ImageFilter.GaussianBlur(round(width * 0.02)))
    canvas.paste(shadow, (0, 0), shadow)
    canvas.paste(shot, (x, top), mask)
    ImageDraw.Draw(canvas).rounded_rectangle((x, top, x + shot.width - 1, top + shot.height - 1), radius=radius, outline=(226, 214, 192), width=max(1, width // 600))
    canvas.save(out, optimize=True)


def main() -> None:
    raw, out, size = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2]), sys.argv[3]
    width, height = (int(side) for side in size.split("x"))
    # Further arguments hold a shot to part of the card's height: 5-income=0.8
    parts = {name: float(value) for name, value in (word.split("=") for word in sys.argv[4:])}
    out.mkdir(parents=True, exist_ok=True)
    for name, text in CAPTIONS.items():
        source = raw / f"{name}.png"
        if source.exists():
            caption(source, out / f"{name}.png", width, height, text, parts.get(name, 1.0))
            print("wrote", out / f"{name}.png")


main()
