#!/bin/sh
# Builds the iPhone app and runs it in the simulator on the development sheet
# (the CLI's token and current spreadsheet, as COFFEECAN_DEV=1 does on the Mac).
#   scripts/run-ios.sh [show]      show: a COFFEECAN_SHOW state, e.g. review
# Other COFFEECAN_* variables in the environment are passed on to the app.
# SHOT=path.png also saves a screenshot once the app has settled.
set -eu
cd "$(dirname "$0")/../apple"
SIM=${SIM:-iPhone 17}

[ -d CoffeeCanCore/CoffeeCanFFI.xcframework/ios-arm64-simulator ] || ../scripts/build-apple.sh
# BUILD=0 runs what was built last time.
if [ "${BUILD:-1}" = 1 ]; then
  xcodegen generate --spec project.yml >/dev/null
  xcodebuild -project CoffeeCan.xcodeproj -scheme CoffeeCanPhone \
    -destination "platform=iOS Simulator,name=$SIM" -derivedDataPath build/ios build 2>/dev/null \
    | grep -E "error:|BUILD (SUCCEEDED|FAILED)" | sort -u
fi
APP="build/ios/Build/Products/Debug-iphonesimulator/Coffee Can.app"

xcrun simctl boot "$SIM" 2>/dev/null || true
xcrun simctl bootstatus "$SIM" >/dev/null
xcrun simctl terminate "$SIM" app.coffeecan 2>/dev/null || true
xcrun simctl install "$SIM" "$APP"
for NAME in $(env | grep '^COFFEECAN_' | cut -d= -f1); do
  eval "export SIMCTL_CHILD_$NAME=\"\$$NAME\""
done
export SIMCTL_CHILD_COFFEECAN_DEV=1
export SIMCTL_CHILD_COFFEECAN_DEV_DIR="${COFFEECAN_DEV_DIR:-$HOME/.config/coffee-can}"
[ $# -gt 0 ] && export SIMCTL_CHILD_COFFEECAN_SHOW="$1"
xcrun simctl launch "$SIM" app.coffeecan >/dev/null
if [ -n "${SHOT:-}" ]; then
  sleep "${WAIT:-8}"
  xcrun simctl io "$SIM" screenshot "$SHOT" >/dev/null 2>&1
  echo "saved $SHOT"
fi
