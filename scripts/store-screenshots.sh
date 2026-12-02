#!/bin/sh
# Takes the App Store screenshots from the development sheet: the plain captures into each set's raw/, and
# each under its caption at the size the store takes.
#   media/store/mac/*.png      2880x1800, the Mac listing's size
#   media/store/iphone-6.3/*.png   1206x2622, the 6.1 and 6.3-inch iPhone size
#   media/store/iphone-6.9/*.png   1320x2868, the 6.9-inch iPhone size
#   media/store/ipad-13/*.png      2064x2752, the 13-inch iPad size
#   media/store/iphone-duo/*.png   the iPhone Duo's size (needs the iOS 27.1 simulator runtime)
# Run scripts/build-apple.sh first. What the sheet holds is what is shown, so
# look at each picture before uploading it.
#   scripts/store-screenshots.sh [mac|iphone]
# SHEET=<spreadsheet id> takes them from another sheet the CLI can open, and
# puts the current one back afterwards. The holdings named below are that
# demonstration sheet's.
set -eu
cd "$(dirname "$0")/.."
WHICH=${1:-both}
OUT=media/store
# simulator|folder, one a line.
IPHONES=${IPHONES:-"iPhone 17|iphone-6.3
iPhone 18 Pro Max|iphone-6.9
iPad Pro 13-inch (M5)|ipad-13
iPhone Duo|iphone-duo"}
# name|show|extra environment (NAME=value;NAME=value). The same eight, in the same order and under the same
# captions, as the Play set (scripts/play-screenshots.sh, scripts/caption-screenshots.py).
SHOTS="1-overview||COFFEECAN_RANGE=All
2-privacy||COFFEECAN_STAGE=signin
3-holding|holding|COFFEECAN_HOLDING=Total
4-performance|performance|
5-income|income|
6-composition|composition|
7-rental|holding|COFFEECAN_HOLDING=Rental
8-review|review|COFFEECAN_US_DATES=1"
# The size each set is uploaded at.
size() {
  case "$1" in
    mac) echo 2880x1800 ;; iphone-6.3) echo 1206x2622 ;; iphone-6.9) echo 1320x2868 ;;
    ipad-13) echo 2064x2752 ;; iphone-duo) echo 2007x2853 ;;
  esac
}
# One reading for every shot on every platform, so that the figures agree to the dollar: the one the Play
# screenshots kept on the emulator when that is there, or else whatever apple/build/frozen-cache holds.
FROZEN="$PWD/apple/build/frozen-cache"
ADB=$(sed -n 's/^sdk.dir=//p' android/local.properties 2>/dev/null)/platform-tools/adb
EMU=$("$ADB" devices 2>/dev/null | awk '/^emulator-.*device$/ { print $1; exit }')
if [ -n "$EMU" ] && "$ADB" -s "$EMU" shell run-as com.getcoffeecan.app ls files/frozen-cache >/dev/null 2>&1; then
  rm -rf "$FROZEN"; mkdir -p apple/build
  "$ADB" -s "$EMU" exec-out run-as com.getcoffeecan.app tar -c -C files frozen-cache | tar -x -C apple/build/
fi
[ -d "$FROZEN" ] || echo "no kept reading: the figures may differ by a few dollars from shot to shot"
export COFFEECAN_FROZEN="$FROZEN"

# The CLI's sign-in, and with SHEET another sheet than its current one, from a
# folder of its own: nothing the CLI keeps is changed.
DEV="$HOME/.config/coffee-can"
if [ -n "${SHEET:-}" ]; then
  DEV="$PWD/apple/build/store-dev"
  mkdir -p "$DEV"
  cp "$HOME/.config/coffee-can/token.json" "$HOME/.config/coffee-can/credentials.json" "$DEV/"
  printf '{"id": "%s"}\n' "$SHEET" > "$DEV/current-sheet.json"
fi
export COFFEECAN_DEV_DIR="$DEV"

# The extra environment of a shot, exported in the shell that runs it.
extra() { OLD=$IFS; IFS=';'; for PAIR in $1; do export "$PAIR"; done; IFS=$OLD; }

if [ "$WHICH" != iphone ]; then
  mkdir -p "$OUT/mac/raw"
  (cd apple/CoffeeCanCore && swift build 2>&1 | grep -E "error|Build complete")
  mkdir -p apple/build
  cat > apple/build/window.swift <<'SWIFT'
import CoreGraphics
import Foundation
let pid = Int32(CommandLine.arguments[1])!
// The pointer out of the way: over a chart it would draw the readout for the day under it.
CGWarpMouseCursorPosition(CGPoint(x: 2, y: 2))
let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]]
for w in list where (w[kCGWindowOwnerPID as String] as? Int32) == pid && (w[kCGWindowLayer as String] as? Int) == 0 {
    print(w[kCGWindowNumber as String] as! Int); break
}
SWIFT
  echo "$SHOTS" | while IFS='|' read -r NAME SHOW EXTRA; do
    ( extra "$EXTRA"
      exec env COFFEECAN_DEV=1 COFFEECAN_PROFILE=Household COFFEECAN_APPEARANCE=light COFFEECAN_SIZE=1440x900 COFFEECAN_SHOW="$SHOW" \
        apple/CoffeeCanCore/.build/debug/CoffeeCan >/dev/null 2>&1 ) &
    PID=$!
    sleep 8
    WINDOW=$(swift apple/build/window.swift $PID)
    sleep 2
    screencapture -x -o -l "$WINDOW" "$OUT/mac/raw/$NAME.png"
    kill $PID
    echo "$OUT/mac/raw/$NAME.png"
  done
  python3 scripts/caption-screenshots.py "$OUT/mac/raw" "$OUT/mac" "$(size mac)"
fi

if [ "$WHICH" != mac ]; then
  # One set for each size App Store Connect has a place for.
  echo "$IPHONES" | while IFS='|' read -r SIM SET; do
    mkdir -p "$OUT/$SET/raw"
    xcrun simctl boot "$SIM" 2>/dev/null || true
    xcrun simctl bootstatus "$SIM" >/dev/null
    xcrun simctl status_bar "$SIM" override --time 9:41 --batteryState charged --batteryLevel 100 --cellularBars 4 --wifiBars 3
    FIRST=1
    echo "$SHOTS" | while IFS='|' read -r NAME SHOW EXTRA; do
      # ONLY="8-review" takes just those again.
      case " ${ONLY:-$NAME} " in *" $NAME "*) ;; *) continue ;; esac
      ( extra "$EXTRA"
        env COFFEECAN_PROFILE=Household COFFEECAN_APPEARANCE=light SIM="$SIM" BUILD=$FIRST WAIT=${WAIT:-20} SHOT="$PWD/$OUT/$SET/raw/$NAME.png" ./scripts/run-ios.sh $SHOW >/dev/null </dev/null )
      FIRST=0
      echo "$OUT/$SET/raw/$NAME.png"
    done
    xcrun simctl status_bar "$SIM" clear
    # On a phone the income table cuts long names short to fit its months: the card stops above it.
    case "$SET" in iphone-*) PARTS="5-income=0.82" ;; *) PARTS="" ;; esac
    python3 scripts/caption-screenshots.py "$OUT/$SET/raw" "$OUT/$SET" "$(size "$SET")" $PARTS
  done
fi

