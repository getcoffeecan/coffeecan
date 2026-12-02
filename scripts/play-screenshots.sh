#!/bin/sh
# Takes the Google Play phone screenshots from the emulator into media/store/play: the plain captures into raw/,
# and each under its caption (scripts/caption-screenshots.py) at 1080x1920 (Play wants 9:16).
#   SHEET=<spreadsheet id> scripts/play-screenshots.sh
# SHEET takes them from another sheet the CLI can open (the demonstration sheet),
# without changing the CLI's current one. The holdings named below are that sheet's.
# SIZE=1840x1840 DENSITY=380 OUT=media/store/play/fold-square takes another screen's set (a foldable, a tablet);
# ONLY="1-overview 5-composition" takes just those. CROP=150 takes that many pixels more in height and cuts them
# off the foot: a large screen shows the launcher's taskbar there.
# The CLI's sign-in must be valid (coffeecan auth). Look at each picture before uploading it.
set -eu
cd "$(dirname "$0")/.."
SDK=${ANDROID_HOME:-$(sed -n 's/^sdk.dir=//p' android/local.properties 2>/dev/null)}
ADB="$SDK/platform-tools/adb"
OUT=${OUT:-media/store/play}
SIZE=${SIZE:-1080x2400}
[ "$SIZE" != 1080x2400 ] || FINAL=${FINAL:-1080x1920}
CROP=${CROP:-0}
export PROFILE=${PROFILE:-Household}
mkdir -p "$OUT"

DEV="$HOME/.config/coffee-can"
./target/debug/coffeecan find >/dev/null
if [ -n "${SHEET:-}" ]; then
  DEV="$PWD/android/build/store-dev"
  mkdir -p "$DEV"
  cp "$HOME/.config/coffee-can/token.json" "$HOME/.config/coffee-can/credentials.json" "$DEV/"
  printf '{"id": "%s"}\n' "$SHEET" > "$DEV/current-sheet.json"
fi
export COFFEECAN_DEV_DIR="$DEV"

# The first run builds, starts the emulator and reads the sheet. The shots after it all use that one reading
# (PRESET frozen=1), so that their figures agree to the dollar.
[ -n "${KEEP:-}" ] || WAIT=25 SHOT="$OUT/warm.png" ./scripts/run-android.sh
rm -f "$OUT/warm.png"
EMU=$("$ADB" devices | awk '/^emulator-.*device$/ { print $1; exit }')
# That reading is kept aside and put back before each shot. KEEP=1 uses the reading already kept, so that
# another set, or one shot taken again, agrees with the rest.
[ -n "${KEEP:-}" ] || "$ADB" -s "$EMU" shell "run-as com.getcoffeecan.app sh -c 'rm -rf files/frozen-cache && cp -r cache/core-dev files/frozen-cache'"
was=$("$ADB" -s "$EMU" shell wm size | sed -n 's/^Physical size: //p' | tr -d '\r')
restore() {
  "$ADB" -s "$EMU" shell wm size reset
  "$ADB" -s "$EMU" shell wm density reset
  "$ADB" -s "$EMU" shell am broadcast -a com.android.systemui.demo -e command exit >/dev/null
}
trap restore EXIT
"$ADB" -s "$EMU" shell wm size "${SIZE%x*}x$(( ${SIZE#*x} + CROP ))"
[ -z "${DENSITY:-}" ] || "$ADB" -s "$EMU" shell wm density "$DENSITY"
# A change of size or density restarts the status bar, which would drop what is set next.
sleep 8
# A plain status bar: 9:41, full signal and battery, no notifications.
"$ADB" -s "$EMU" shell settings put global sysui_demo_allowed 1
demo() { "$ADB" -s "$EMU" shell am broadcast -a com.android.systemui.demo "$@" >/dev/null; }
demo -e command enter
demo -e command clock -e hhmm 0941
demo -e command notifications -e visible false
demo -e command battery -e level 100 -e plugged false
demo -e command network -e wifi show -e level 4 -e fully true
demo -e command network -e mobile show -e datatype none -e level 4 -e fully true

# name|page|holding|choices to start from|how far to scroll first, in dp|1 for the sign-in screen
SHOTS="1-overview|||range=All||
2-privacy|||||1
3-holding||VTI|||
4-performance|Performance||||
5-income|Income||||
6-composition|Allocation|||62|
7-rental||Rental duplex|||
8-review|Review||dates=us||"
DPI=$("$ADB" -s "$EMU" shell wm density | sed -n 's/.*: //p' | tail -1 | tr -d '\r')
mkdir -p "$OUT/raw"
echo "$SHOTS" | while IFS='|' read -r NAME PAGE HOLDING PRESET SCROLL SIGNIN; do
  case " ${ONLY:-$NAME} " in *" $NAME "*) ;; *) continue ;; esac
  FROZEN=1 BUILD=0 WAIT=${WAIT:-10} SHOW="$PAGE" HOLDING="$HOLDING" PRESET="frozen=1${PRESET:+;$PRESET}" SIGNIN="$SIGNIN" SCROLL="${SCROLL:+$(( SCROLL * DPI / 160 ))}" \
    SHOT="$OUT/raw/$NAME.png" ./scripts/run-android.sh </dev/null
  [ "$CROP" = 0 ] || python3 -c "
import sys
from PIL import Image
image = Image.open(sys.argv[1])
image.crop((0, 0, image.width, image.height - int(sys.argv[2]))).save(sys.argv[1], optimize=True)" "$OUT/raw/$NAME.png" "$CROP"
done
# Each under its caption, at the size the store takes.
python3 scripts/caption-screenshots.py "$OUT/raw" "$OUT" "${FINAL:-$SIZE}"
echo "was $was; wrote $OUT"
