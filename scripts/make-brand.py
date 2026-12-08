#!/usr/bin/env python3
"""Cuts what the apps bundle from the logo masters in media/brand:

  apple/Resources/mark-light.png, mark-dark.png   the mark shown inside the app
  apple/Resources/can-light.png, can-dark.png, coin.png   the can with an empty slot, and the coin, for the coin that drops
  apple/Resources/AppIcon.icns                    the Mac app's icon
  apple/iOS/Assets.xcassets/AppIcon.appiconset    the iPhone app's icon
  apple/macOS/Assets.xcassets/AppIcon.appiconset  the Mac app's icon, for the App Store build
  android/app/src/main/res/drawable-nodpi/        the Android app's mark and launcher icon layer

The Coffee Can name and logo are not part of the open source licence, and the
masters are not in the public repository. Without them this draws a plain
stand-in, so a build from source still has an icon and a mark. Nothing it
writes is committed; scripts/build-apple.sh runs it when the results are missing.
Needs Pillow (pip install pillow) and, for the icon, macOS's iconutil.
"""
import json
import pathlib
import subprocess
import tempfile

from PIL import Image, ImageDraw

ROOT = pathlib.Path(__file__).resolve().parent.parent
BRAND = ROOT / "media" / "brand"
OUT = ROOT / "apple" / "Resources"
OUT.mkdir(parents=True, exist_ok=True)


OWN = (BRAND / "mark-on-light.png").exists()


def stand_in(ink: tuple) -> Image.Image:
    """A plain tin with a band round it, for a build without the logo."""
    image = Image.new("RGBA", (1024, 1024), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    draw.rounded_rectangle((232, 200, 792, 904), radius=56, fill=ink + (255,))
    draw.rounded_rectangle((208, 160, 816, 264), radius=40, fill=ink + (255,))
    draw.rectangle((232, 440, 792, 680), fill=(214, 164, 72, 255))
    return image


def mark(name: str) -> Image.Image:
    """A master mark, trimmed to what is drawn."""
    if not OWN:
        image = stand_in((236, 232, 222) if "dark" in name else (52, 44, 40))
    else:
        image = Image.open(BRAND / name).convert("RGBA")
    return image.crop(image.getbbox())


def fitted(image: Image.Image, side: int) -> Image.Image:
    """The image, scaled to fit a transparent square of this side."""
    scale = side / max(image.size)
    small = image.resize((round(image.width * scale), round(image.height * scale)), Image.LANCZOS)
    square = Image.new("RGBA", (side, side), (0, 0, 0, 0))
    square.paste(small, ((side - small.width) // 2, (side - small.height) // 2), small)
    return square


# Inside the app the mark is at most about 90 points tall: 288 pixels covers 3x.
fitted(mark("mark-on-light.png"), 288).save(OUT / "mark-light.png", optimize=True)
fitted(mark("mark-on-dark.png"), 288).save(OUT / "mark-dark.png", optimize=True)


# The coin that drops into the can while something long is written: the can with an empty slot, cut to the very
# frame of the mark so that one lies over the other, and the coin by itself. Masters under any name that says
# so ("...Empty-Slot...", with "Dark" for the dark one, "...Coin..."). Without them the stand-in and a plain disc.
def named(word: str, dark: bool = False):
    """The newest master with this word in its name; a can's by whether its name also says Dark."""
    found = [f for f in BRAND.glob(f"*{word}*.png") if ("dark" in f.name.lower()) == dark] if OWN else []
    found.sort(key=lambda f: f.stat().st_mtime)
    return Image.open(found[-1]).convert("RGBA") if found else None


def the_can(look: str) -> Image.Image:
    empty = named("Empty-Slot", dark=look == "dark")
    if empty is None:
        return mark(f"mark-on-{look}.png")
    whole = Image.open(BRAND / f"mark-on-{look}.png").convert("RGBA")
    return empty.crop(whole.getbbox()) if empty.size == whole.size else empty.crop(empty.getbbox())


def the_coin() -> Image.Image:
    coin = named("Coin")
    if coin is None:
        coin = Image.new("RGBA", (400, 400), (0, 0, 0, 0))
        ImageDraw.Draw(coin).ellipse((4, 4, 396, 396), fill=(240, 176, 40), outline=(169, 116, 26), width=14)
    return coin.crop(coin.getbbox())


fitted(the_can("light"), 480).save(OUT / "can-light.png", optimize=True)
fitted(the_can("dark"), 480).save(OUT / "can-dark.png", optimize=True)
fitted(the_coin(), 192).save(OUT / "coin.png", optimize=True)

# The Mac icon: the mark on the master icon's ground, in the rounded square
# every Mac icon sits in (824 of 1024, drawn at 4x and reduced for a clean edge).
ground = Image.open(BRAND / "app-icon.png").convert("RGB").getpixel((5, 5)) if OWN else (244, 240, 230)
big = 4096
plate = Image.new("RGBA", (big, big), (0, 0, 0, 0))
inset, radius = 100 * 4, 185 * 4
ImageDraw.Draw(plate).rounded_rectangle((inset, inset, big - inset, big - inset), radius=radius, fill=ground + (255,))
art = fitted(mark("mark-on-light.png"), 600 * 4)
plate.paste(art, ((big - art.width) // 2, (big - art.height) // 2), art)
icon = plate.resize((1024, 1024), Image.LANCZOS)

with tempfile.TemporaryDirectory() as work:
    iconset = pathlib.Path(work) / "AppIcon.iconset"
    iconset.mkdir()
    for points in (16, 32, 128, 256, 512):
        icon.resize((points, points), Image.LANCZOS).save(iconset / f"icon_{points}x{points}.png")
        icon.resize((points * 2, points * 2), Image.LANCZOS).save(iconset / f"icon_{points}x{points}@2x.png")
    subprocess.run(["iconutil", "-c", "icns", str(iconset), "-o", str(OUT / "AppIcon.icns")], check=True)

# The same Mac icon as an asset catalog, for the App Store build (apple/project.yml).
macset = ROOT / "apple" / "macOS" / "Assets.xcassets" / "AppIcon.appiconset"
macset.mkdir(parents=True, exist_ok=True)
images = []
for points in (16, 32, 128, 256, 512):
    for scale in (1, 2):
        name = f"icon_{points}x{points}{'@2x' if scale == 2 else ''}.png"
        icon.resize((points * scale, points * scale), Image.LANCZOS).save(macset / name, optimize=True)
        images.append({"filename": name, "idiom": "mac", "scale": f"{scale}x", "size": f"{points}x{points}"})
(macset / "Contents.json").write_text(json.dumps({"images": images, "info": {"author": "xcode", "version": 1}}, indent=2) + "\n")
(macset.parent / "Contents.json").write_text(json.dumps({"info": {"author": "xcode", "version": 1}}, indent=2) + "\n")

# The iPhone icon: one square of 1024 with no corners cut and nothing see-through,
# which the phone rounds itself. The mark fills as much of it as it does of the
# Mac's plate.
square = Image.new("RGB", (big, big), ground)
art = fitted(mark("mark-on-light.png"), 745 * 4)
square.paste(art, ((big - art.width) // 2, (big - art.height) // 2), art)
iconset = ROOT / "apple" / "iOS" / "Assets.xcassets" / "AppIcon.appiconset"
iconset.mkdir(parents=True, exist_ok=True)
square.resize((1024, 1024), Image.LANCZOS).save(iconset / "icon-1024.png", optimize=True)
(iconset / "Contents.json").write_text(json.dumps({
    "images": [{"filename": "icon-1024.png", "idiom": "universal", "platform": "ios", "size": "1024x1024"}],
    "info": {"author": "xcode", "version": 1},
}, indent=2) + "\n")
(iconset.parent / "Contents.json").write_text(json.dumps({"info": {"author": "xcode", "version": 1}}, indent=2) + "\n")

# The launch screen of the iPhone and iPad app: the mark in the middle of the
# app's own ground, in both appearances (apple/project.yml names the two).
launch = iconset.parent / "LaunchMark.imageset"
launch.mkdir(parents=True, exist_ok=True)
pictures = []
for look, master in (("light", "mark-on-light.png"), ("dark", "mark-on-dark.png")):
    for scale in (2, 3):
        name = f"launch-{look}@{scale}x.png"
        fitted(mark(master), 200 * scale).save(launch / name, optimize=True)
        entry = {"filename": name, "idiom": "universal", "scale": f"{scale}x"}
        if look == "dark":
            entry["appearances"] = [{"appearance": "luminosity", "value": "dark"}]
        pictures.append(entry)
(launch / "Contents.json").write_text(json.dumps({"images": pictures, "info": {"author": "xcode", "version": 1}}, indent=2) + "\n")


def colour(red: int, green: int, blue: int) -> dict:
    return {"color-space": "srgb", "components": {"alpha": "1.000", "red": f"0x{red:02X}", "green": f"0x{green:02X}", "blue": f"0x{blue:02X}"}}


ground_set = iconset.parent / "LaunchBackground.colorset"
ground_set.mkdir(parents=True, exist_ok=True)
(ground_set / "Contents.json").write_text(json.dumps({
    # Ink.background in Theme.swift, in the look everybody starts on (Tin).
    "colors": [
        {"idiom": "universal", "color": colour(0xFA, 0xF6, 0xEE)},
        {"idiom": "universal", "appearances": [{"appearance": "luminosity", "value": "dark"}], "color": colour(0x15, 0x11, 0x0D)},
    ],
    "info": {"author": "xcode", "version": 1},
}, indent=2) + "\n")

# The Android app: the mark for inside the app, and the launcher icon's two
# layers (the system cuts the shape; what matters sits in the middle two thirds).
res = ROOT / "android" / "app" / "src" / "main" / "res"
(res / "drawable-nodpi").mkdir(parents=True, exist_ok=True)
fitted(mark("mark-on-light.png"), 480).save(res / "drawable-nodpi" / "mark_light.png", optimize=True)
fitted(mark("mark-on-dark.png"), 480).save(res / "drawable-nodpi" / "mark_dark.png", optimize=True)
fitted(the_can("light"), 480).save(res / "drawable-nodpi" / "can_light.png", optimize=True)
fitted(the_can("dark"), 480).save(res / "drawable-nodpi" / "can_dark.png", optimize=True)
fitted(the_coin(), 192).save(res / "drawable-nodpi" / "coin.png", optimize=True)
layer = Image.new("RGBA", (432, 432), (0, 0, 0, 0))
small = fitted(mark("mark-on-light.png"), 250)
layer.paste(small, ((432 - small.width) // 2, (432 - small.height) // 2), small)
layer.save(res / "drawable-nodpi" / "ic_launcher_foreground.png", optimize=True)
(res / "values" / "icon.xml").write_text(
    '<?xml version="1.0" encoding="utf-8"?>\n<resources>\n'
    f'    <!-- The icon\'s ground, from the logo masters (scripts/make-brand.py). -->\n'
    f'    <color name="icon_ground">#FF{ground[0]:02X}{ground[1]:02X}{ground[2]:02X}</color>\n</resources>\n')

print(("" if OWN else "no logo masters in media/brand: drew a stand-in. ") + f"wrote {OUT}/mark-light.png, mark-dark.png, AppIcon.icns and {iconset}")
