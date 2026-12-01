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
  # A phone that folds has two screens, and the simulator will not pick one:
  # take the first that is lit.
  if ! xcrun simctl io "$SIM" screenshot "$SHOT" >/dev/null 2>&1; then
    for N in $(xcrun simctl io "$SIM" screenshot "$SHOT" 2>&1 | sed -n 's/.*--display=\([0-9]*\).*/\1/p'); do
      xcrun simctl io "$SIM" screenshot --display="$N" "$SHOT" >/dev/null 2>&1 || continue
      python3 -c "import sys; from PIL import Image; sys.exit(0 if max(Image.open(sys.argv[1]).convert('L').resize((40, 40)).getdata()) > 40 else 1)" "$SHOT" && break
    done
  fi
  echo "saved $SHOT"
fi
