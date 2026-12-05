#!/usr/bin/env python3
"""Cuts the website's pictures (site/public/media) from the plain store captures.

Run after scripts/store-screenshots.sh and scripts/play-screenshots.sh: it reads each set's raw/ folder,
so the site shows the same screens, from the same reading, as the stores do. Needs Pillow with WebP.
"""
import pathlib

from PIL import Image

ROOT = pathlib.Path(__file__).resolve().parent.parent
STORE = ROOT / "media" / "store"
MEDIA = ROOT / "site" / "public" / "media"


def flat(path: pathlib.Path) -> Image.Image:
    """Nothing see-through: a Mac window comes with clear corners."""
    image = Image.open(path).convert("RGBA")
    ground = Image.new("RGBA", image.size, image.getpixel((image.width // 2, 6)))
    return Image.alpha_composite(ground, image).convert("RGB")


def cut(source: pathlib.Path, name: str, width: int, top: int = 0, foot: int = 0) -> None:
    """One picture at `width` across; `top` and `foot` take that many of the capture's rows off."""
    image = flat(source)
    image = image.crop((0, top, image.width, image.height - foot))
    image = image.resize((width, round(image.height * width / image.width)), Image.LANCZOS)
    image.save(MEDIA / f"{name}.webp", quality=88, method=6)
    print(f"{name}.webp {image.width}x{image.height}")


mac = STORE / "mac" / "raw"
def source(raw: pathlib.Path, name: str) -> pathlib.Path:
    """A picture's own capture (media/store/site/<name>.png) where there is one, else the store's raw one. Some were
    taken again for the site alone, from one kept reading, when the charts got their dates and scales: the store's
    sets stay as they were uploaded."""
    own = STORE / "site" / f"{name}.png"
    return own if own.exists() else raw


cut(source(mac / "1-overview.png", "mac-overview"), "mac-overview", 2000)
for shot, name in (("3-holding", "mac-holding"), ("4-performance", "mac-performance"), ("5-income", "mac-income"),
                   ("6-composition", "mac-composition"), ("8-review", "mac-review")):
    cut(source(mac / f"{shot}.png", name), name, 1600)

# The rebalancing picture is not a store shot: media/store/site/mac-rebalance.png is two captures of the demonstration
# profile's Targets page while rebalancing (COFFEECAN_SHOW=rebalance with a COFFEECAN_PICK, the top and, with
# COFFEECAN_BOTTOM=1, the end), put together by hand because the page is longer than the screen. Cut only when it is there.
if (STORE / "site" / "mac-rebalance.png").exists():
    cut(STORE / "site" / "mac-rebalance.png", "mac-rebalance", 1600)
# Likewise the picture of Settings > Connect an AI assistant: one capture, with the parts of the page above the section left out.
# A holding's heading and chart, cut by hand from a capture of its page: the picture of "Returns you can trust".
if (STORE / "site" / "mac-holding-chart.png").exists():
    cut(STORE / "site" / "mac-holding-chart.png", "mac-holding-chart", 1600)

if (STORE / "site" / "mac-assistant.png").exists():
    cut(STORE / "site" / "mac-assistant.png", "mac-assistant", 1600)
# And the household's Overview grouped by owner (COFFEECAN_SHOW=byowner on the demonstration profile), beside "Made for households".
if (STORE / "site" / "mac-owners.png").exists():
    cut(STORE / "site" / "mac-owners.png", "mac-owners", 1600)

iphone = STORE / "iphone-6.3" / "raw"
for shot, name in (("1-overview", "iphone-overview"), ("3-holding", "iphone-holding"), ("6-composition", "iphone-allocation"),
                   ("7-rental", "iphone-rental")):
    cut(source(iphone / f"{shot}.png", name), name, 660)

# The Android captures are of a tall screen: the system's bar at the foot is left off.
android = STORE / "play" / "raw"
for shot, name in (("1-overview", "android-overview"), ("3-holding", "android-holding"), ("5-income", "android-income"),
                   ("8-review", "android-review")):
    cut(source(android / f"{shot}.png", name), name, 660, foot=70)
