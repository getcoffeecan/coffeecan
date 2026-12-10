#!/bin/sh
# Pictures of every form the holding editor can be (each kind of new holding, and every holding of the sample
# portfolio open for editing), each at its full height, compared with the pictures kept from the last time.
# A form that changed is named, and a picture of the difference is written beside the new one.
#
#   scripts/check-forms.sh           compare with the kept pictures
#   KEEP=1 scripts/check-forms.sh    keep the new pictures as the ones to compare with (look at them first)
#
# The Mac's form only, in the default look, light. The kept pictures are of this Mac's own drawing of type:
# they are not expected to match on another machine. Needs Python with Pillow.
set -e
cd "$(dirname "$0")/.."
KEPT="${KEPT:-notes/snapshots/forms}"
NEW="${NEW:-apple/build/forms}"

(cd apple/CoffeeCanCore && swift build 2>&1 | grep -E "error|Build complete" || true)
rm -rf "$NEW"
mkdir -p "$NEW"
COFFEECAN_DEV=1 COFFEECAN_STAGE=sample COFFEECAN_SAMPLE_DAY=2026-12-11 COFFEECAN_APPEARANCE=light COFFEECAN_LOOK=tin \
COFFEECAN_DATES=us COFFEECAN_FORMS="$PWD/$NEW" apple/CoffeeCanCore/.build/debug/CoffeeCan >/dev/null 2>&1 || true

if [ -n "$KEEP" ]; then
    rm -rf "$KEPT"
    mkdir -p "$KEPT"
    cp "$NEW"/*.png "$KEPT"/
    echo "kept $(ls "$KEPT" | wc -l | tr -d ' ') pictures in $KEPT"
    exit 0
fi

python3 - "$KEPT" "$NEW" <<'PY'
import os, sys
from PIL import Image, ImageChops
kept, new = sys.argv[1], sys.argv[2]
was = {f for f in os.listdir(kept) if f.endswith(".png")} if os.path.isdir(kept) else set()
now = {f for f in os.listdir(new) if f.endswith(".png") and not f.endswith(".diff.png")}
if not was:
    sys.exit(f"no kept pictures in {kept}: run with KEEP=1 once the new ones in {new} have been looked at")
if not now:
    sys.exit("no pictures were written: the app did not run")
changed = []
for name in sorted(was | now):
    if name not in now: changed.append(f"{name}: no longer written"); continue
    if name not in was: changed.append(f"{name}: new, not among the kept"); continue
    a = Image.open(os.path.join(kept, name)).convert("RGB")
    b = Image.open(os.path.join(new, name)).convert("RGB")
    if a.size != b.size:
        changed.append(f"{name}: was {a.size[1]} pixels tall, now {b.size[1]}")
        continue
    # A difference too faint to see is not counted; anything a person would see is.
    box = ImageChops.difference(a, b).point(lambda v: 255 if v > 24 else 0).getbbox()
    if box:
        marked = Image.blend(b, Image.new("RGB", b.size, "white"), 0.6)
        mask = ImageChops.difference(a, b).convert("L").point(lambda v: 255 if v > 24 else 0)
        marked.paste((220, 30, 30), mask=mask)
        marked.save(os.path.join(new, name[:-4] + ".diff.png"))
        changed.append(f"{name}: differs between rows {box[1]} and {box[3]}")
if changed:
    print("\n".join(changed))
    sys.exit(f"{len(changed)} of {len(was | now)} forms changed. New pictures and differences: {new}")
print(f"{len(now)} forms, none changed")
PY
