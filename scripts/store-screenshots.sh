#!/bin/sh
# Takes the App Store screenshots from the development sheet:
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
# name|show|extra environment (NAME=value;NAME=value)
SHOTS="1-overview||
2-holding|holding|COFFEECAN_HOLDING=Total
3-performance|performance|COFFEECAN_FILTER=Asset type:Stocks
4-income|income|
5-composition|composition|
6-rental|holding|COFFEECAN_HOLDING=Rental;COFFEECAN_CHART=Income
7-review|review|"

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
  mkdir -p "$OUT/mac"
  (cd apple/CoffeeCanCore && swift build 2>&1 | grep -E "error|Build complete")
  mkdir -p apple/build
  cat > apple/build/window.swift <<'SWIFT'
import CoreGraphics
import Foundation
let pid = Int32(CommandLine.arguments[1])!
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
    sleep 10
    screencapture -x -o -l "$(swift apple/build/window.swift $PID)" "$OUT/mac/$NAME.png"
    kill $PID
    echo "$OUT/mac/$NAME.png"
  done
fi

if [ "$WHICH" != mac ]; then
  # One set for each size App Store Connect has a place for.
  echo "$IPHONES" | while IFS='|' read -r SIM SET; do
    mkdir -p "$OUT/$SET"
    xcrun simctl boot "$SIM" 2>/dev/null || true
    xcrun simctl bootstatus "$SIM" >/dev/null
    xcrun simctl status_bar "$SIM" override --time 9:41 --batteryState charged --batteryLevel 100 --cellularBars 4 --wifiBars 3
    FIRST=1
    echo "$SHOTS" | while IFS='|' read -r NAME SHOW EXTRA; do
      # A read alone can return quotes as they stood at the sheet's last
      # recalculation; this makes it work them out again first.
      ./target/debug/coffeecan show ${SHEET:-} --refresh >/dev/null 2>&1 || true
      ( extra "$EXTRA"
        env COFFEECAN_PROFILE=Household COFFEECAN_APPEARANCE=light SIM="$SIM" BUILD=$FIRST WAIT=${WAIT:-20} SHOT="$PWD/$OUT/$SET/$NAME.png" ./scripts/run-ios.sh $SHOW >/dev/null </dev/null )
      FIRST=0
      echo "$OUT/$SET/$NAME.png"
    done
    xcrun simctl status_bar "$SIM" clear
  done
fi

# Every picture flattened, and the trial banner on the first of each set.
python3 scripts/banner-screenshot.py
