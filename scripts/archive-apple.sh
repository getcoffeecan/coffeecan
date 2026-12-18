#!/bin/sh
# Archives the iPhone and Mac apps for the App Store. Each archive is then
# uploaded from Xcode's Organizer (Window > Organizer > Distribute App), which
# signs it for distribution with the account signed in to Xcode.
#   scripts/archive-apple.sh            both
#   scripts/archive-apple.sh ios|mac    one
# The build number is the number of commits, so every upload has a new one.
# VERSION=1.1 archives under that version instead of the one in project.yml
# (a newer build for a version that is still in review).
# Needs the OAuth client in apple/iOS/credentials.json (never committed).
set -eu
cd "$(dirname "$0")/.."
WHICH=${1:-both}
BUILD=$(git rev-list --count HEAD)
[ -f apple/iOS/credentials.json ] || { echo "apple/iOS/credentials.json is missing: the app could not sign in"; exit 1; }
# These archives are for the App Store, where the app has its free trial and its purchase. Both are compiled in
# only where apple/Store.xcconfig exists (apple/Build.xcconfig); without it the archive would be an app that never
# asks for either. SOURCE_BUILD=1 archives such a copy on purpose.
[ -f apple/Store.xcconfig ] || [ -n "${SOURCE_BUILD:-}" ] || { echo "apple/Store.xcconfig is missing: this would archive the app with no trial and no purchase. Set SOURCE_BUILD=1 if that is what you want."; exit 1; }

UNIVERSAL=1 ./scripts/build-apple.sh
cd apple
xcodegen generate --spec project.yml >/dev/null
# Not under build/, which the core's build script clears.
mkdir -p archives

archive() { # scheme, destination, name
  # Earlier archives of the same app go first: only the newest is ever uploaded (Isaac, 2026-12-02).
  rm -rf archives/CoffeeCan-"$3"-*.xcarchive
  xcodebuild -project CoffeeCan.xcodeproj -scheme "$1" -configuration Release \
    -destination "$2" -derivedDataPath "archives/derived-$3" \
    -archivePath "archives/CoffeeCan-$3-$BUILD.xcarchive" \
    CURRENT_PROJECT_VERSION="$BUILD" ${VERSION:+MARKETING_VERSION="$VERSION"} \
    -allowProvisioningUpdates archive 2>&1 \
    | grep -E "error:|ARCHIVE (SUCCEEDED|FAILED)" | sort -u
  echo "apple/archives/CoffeeCan-$3-$BUILD.xcarchive"
}

[ "$WHICH" = mac ] || archive CoffeeCanPhone "generic/platform=iOS" ios
[ "$WHICH" = ios ] || archive CoffeeCanMac "generic/platform=macOS" mac
echo "Open one with: open <archive>, then Distribute App in the Organizer."
