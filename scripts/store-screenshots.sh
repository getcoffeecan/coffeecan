#!/bin/sh
# Takes the App Store screenshots from the development sheet:
#   media/store/mac/*.png      2880x1800, the Mac listing's size
#   media/store/iphone/*.png   1320x2868, the 6.9-inch iPhone size
# Run scripts/build-apple.sh first. What the sheet holds is what is shown, so
# look at each picture before uploading it.
#   scripts/store-screenshots.sh [mac|iphone]
set -eu
cd "$(dirname "$0")/.."
WHICH=${1:-both}
OUT=media/store
SIM=${SIM:-iPhone 18 Pro Max}
# name:show:extra environment (space-separated NAME=value)
SHOTS="1-overview::
2-holding:holding:COFFEECAN_HOLDING=Vodafone
3-performance:performance:
4-income:income:
5-composition:composition:
6-property:holding:COFFEECAN_HOLDING=Beach"

if [ "$WHICH" != iphone ]; then
  mkdir -p "$OUT/mac"
  (cd apple/CoffeeCanCore && swift build 2>&1 | grep -E "error|Build complete")
  cat > apple/build/window.swift <<'SWIFT'
import CoreGraphics
import Foundation
let pid = Int32(CommandLine.arguments[1])!
let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]]
for w in list where (w[kCGWindowOwnerPID as String] as? Int32) == pid && (w[kCGWindowLayer as String] as? Int) == 0 {
    print(w[kCGWindowNumber as String] as! Int); break
}
SWIFT
  echo "$SHOTS" | while IFS=: read -r NAME SHOW EXTRA; do
    env COFFEECAN_DEV=1 COFFEECAN_PROFILE=Household COFFEECAN_APPEARANCE=light COFFEECAN_SIZE=1440x900 COFFEECAN_SHOW="$SHOW" $EXTRA \
      apple/CoffeeCanCore/.build/debug/CoffeeCan >/dev/null 2>&1 &
    PID=$!
    sleep 10
    screencapture -x -o -l "$(swift apple/build/window.swift $PID)" "$OUT/mac/$NAME.png"
    kill $PID
    echo "$OUT/mac/$NAME.png"
  done
fi

if [ "$WHICH" != mac ]; then
  mkdir -p "$OUT/iphone"
  xcrun simctl boot "$SIM" 2>/dev/null || true
  xcrun simctl bootstatus "$SIM" >/dev/null
  xcrun simctl status_bar "$SIM" override --time 9:41 --batteryState charged --batteryLevel 100 --cellularBars 4 --wifiBars 3
  FIRST=1
  echo "$SHOTS" | while IFS=: read -r NAME SHOW EXTRA; do
    env $EXTRA COFFEECAN_PROFILE=Household COFFEECAN_APPEARANCE=light SIM="$SIM" BUILD=$FIRST WAIT=10 SHOT="$PWD/$OUT/iphone/$NAME.png" ./scripts/run-ios.sh $SHOW >/dev/null
    FIRST=0
    echo "$OUT/iphone/$NAME.png"
  done
  xcrun simctl status_bar "$SIM" clear
fi
