#!/bin/sh
# Builds the Mac app as a release, wraps it as "Coffee Can.app" and puts it in
# /Applications: the copy for everyday use, updated when this is run and not
# on every development change. `swift run CoffeeCan` stays the development run.
#   scripts/install-mac.sh            build, install and open
#   OPEN=0 scripts/install-mac.sh     do not open it afterwards
set -eu
cd "$(dirname "$0")/.."

NAME="Coffee Can"
ID=app.coffeecan
STAGE="apple/build/mac/$NAME.app"
DEST="/Applications/$NAME.app"
# A copy from the App Store or TestFlight stands there with its receipt: it is not this script's to replace.
if [ -d "$DEST/Contents/_MASReceipt" ]; then
  echo "$DEST is the App Store's or TestFlight's copy: remove it yourself first if the development build should take its place"
  exit 1
fi
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
BUILD=$(git rev-list --count HEAD 2>/dev/null || echo 1)

# The core for every platform, so the iPhone build keeps its slices.
./scripts/build-apple.sh
(cd apple/CoffeeCanCore && swift build -c release --product CoffeeCan 2>&1 | grep -E "error|Compiling|Build complete" | tail -3)

rm -rf "$STAGE"
mkdir -p "$STAGE/Contents/MacOS" "$STAGE/Contents/Resources"
cp apple/CoffeeCanCore/.build/release/CoffeeCan "$STAGE/Contents/MacOS/CoffeeCan"
cp apple/Resources/AppIcon.icns apple/Resources/mark-light.png apple/Resources/mark-dark.png apple/Resources/can-light.png apple/Resources/can-dark.png apple/Resources/coin.png "$STAGE/Contents/Resources/"
cat > "$STAGE/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleExecutable</key><string>CoffeeCan</string>
    <key>CFBundleIdentifier</key><string>$ID</string>
    <key>CFBundleName</key><string>$NAME</string>
    <key>CFBundleDisplayName</key><string>$NAME</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$VERSION</string>
    <key>CFBundleVersion</key><string>$BUILD</string>
    <key>CFBundleIconFile</key><string>AppIcon</string>
    <key>LSMinimumSystemVersion</key><string>14.0</string>
    <key>LSApplicationCategoryType</key><string>public.app-category.finance</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSPrincipalClass</key><string>NSApplication</string>
</dict>
</plist>
PLIST

# Signed with the builder's own development certificate when there is one, so
# the keychain goes on trusting the app from one update to the next.
SIGNER=$(security find-identity -v -p codesigning 2>/dev/null | sed -n 's/.*"\(Apple Development: [^"]*\)".*/\1/p' | head -1)
codesign --force --sign "${SIGNER:--}" --identifier "$ID" "$STAGE"

# The development run keeps its settings under the name of its executable.
# The first install takes them over, so the app opens on the same spreadsheet.
if ! defaults read "$ID" >/dev/null 2>&1 && defaults read CoffeeCan >/dev/null 2>&1; then
  defaults export CoffeeCan - | defaults import "$ID" -
  echo "took over the settings of the development run"
fi

# The app itself, not the relays an assistant has started from the same executable (Assistant.swift).
running() { pgrep -f "^$DEST/Contents/MacOS/CoffeeCan\$" >/dev/null; }
osascript -e "tell application id \"$ID\" to quit" >/dev/null 2>&1 || true
# Quitting takes a moment: replacing or opening the app before it is gone fails (error -600).
for _ in 1 2 3 4 5 6 7 8 9 10; do running || break; sleep 1; done
rm -rf "$DEST"
ditto "$STAGE" "$DEST"
echo "installed $DEST ($VERSION, build $BUILD, signed by ${SIGNER:-nobody: ad hoc})"
if [ "${OPEN:-1}" = 1 ]; then
  for _ in 1 2 3 4 5; do
    open "$DEST" 2>/dev/null && sleep 2 && running && break
    sleep 2
  done
  running || echo "could not open it: open $DEST by hand"
fi
