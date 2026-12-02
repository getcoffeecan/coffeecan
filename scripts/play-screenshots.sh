#!/bin/sh
# Takes the Google Play phone screenshots from the emulator into media/store/play:
# 1080x1920 (Play wants 9:16), with a plain status bar.
#   SHEET=<spreadsheet id> scripts/play-screenshots.sh
# SHEET takes them from another sheet the CLI can open (the demonstration sheet),
# without changing the CLI's current one. The holdings named below are that sheet's.
# The CLI's sign-in must be valid (coffeecan auth). Look at each picture before uploading it.
set -eu
cd "$(dirname "$0")/.."
SDK=${ANDROID_HOME:-$(sed -n 's/^sdk.dir=//p' android/local.properties 2>/dev/null)}
ADB="$SDK/platform-tools/adb"
OUT=media/store/play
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

# The first run builds, starts the emulator and warms the app's copy of the sheet.
WAIT=25 SHOT="$OUT/warm.png" ./scripts/run-android.sh
rm -f "$OUT/warm.png"
EMU=$("$ADB" devices | awk '/^emulator-.*device$/ { print $1; exit }')
was=$("$ADB" -s "$EMU" shell wm size | sed -n 's/^Physical size: //p' | tr -d '\r')
restore() {
  "$ADB" -s "$EMU" shell wm size reset
  "$ADB" -s "$EMU" shell am broadcast -a com.android.systemui.demo -e command exit >/dev/null
}
trap restore EXIT
"$ADB" -s "$EMU" shell wm size 1080x1920
# A plain status bar: 9:41, full signal and battery, no notifications.
"$ADB" -s "$EMU" shell settings put global sysui_demo_allowed 1
demo() { "$ADB" -s "$EMU" shell am broadcast -a com.android.systemui.demo "$@" >/dev/null; }
demo -e command enter
demo -e command clock -e hhmm 0941
demo -e command notifications -e visible false
demo -e command battery -e level 100 -e plugged false
demo -e command network -e wifi show -e level 4 -e fully true
demo -e command network -e mobile show -e datatype none -e level 4 -e fully true

# name|page|holding
SHOTS="1-overview||
2-holding||VTI
3-performance|Performance|
4-income|Income|
5-composition|Composition|
6-rental||Rental duplex
7-review|Review|"
echo "$SHOTS" | while IFS='|' read -r NAME PAGE HOLDING; do
  BUILD=0 WAIT=${WAIT:-10} SHOW="$PAGE" HOLDING="$HOLDING" SHOT="$OUT/$NAME.png" ./scripts/run-android.sh </dev/null
done
echo "was $was; wrote $OUT"
