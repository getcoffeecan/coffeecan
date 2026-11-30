#!/bin/sh
# Builds the Rust core for macOS, iPhone and the iPhone simulator and wraps it for Swift:
#   apple/CoffeeCanCore/CoffeeCanFFI.xcframework          the static library and its C header
#   apple/CoffeeCanCore/Sources/CoffeeCanCore/CoffeeCan.generated.swift   the Swift bindings
# Both are generated; neither is committed. Run this before `swift build`.
set -eu
cd "$(dirname "$0")/.."

TARGET=aarch64-apple-darwin
PROFILE=${PROFILE:-release}
export MACOSX_DEPLOYMENT_TARGET=14.0

export IPHONEOS_DEPLOYMENT_TARGET=17.0
# MAC_ONLY=1 skips the iPhone slices (faster when only the Mac app is being built).
if [ "${MAC_ONLY:-0}" = 1 ]; then IOS_TARGETS=; else IOS_TARGETS="aarch64-apple-ios aarch64-apple-ios-sim"; fi

if [ "$PROFILE" = release ]; then FLAG=--release; else FLAG=; fi
for T in $TARGET $IOS_TARGETS; do
  cargo build -p coffeecan --features ffi --target "$T" $FLAG
done

LIB_DIR="target/$TARGET/$PROFILE"
OUT=apple/build
PACKAGE=apple/CoffeeCanCore
rm -rf "$OUT" "$PACKAGE/CoffeeCanFFI.xcframework"
mkdir -p "$OUT/headers"

# The bindings are read from the compiled library, so they cannot drift from it.
cargo run -q -p uniffi-bindgen -- generate --library "$LIB_DIR/libcoffeecan.dylib" --language swift --out-dir "$OUT/gen"

cp "$OUT/gen/coffeecanFFI.h" "$OUT/headers/"
cp "$OUT/gen/coffeecanFFI.modulemap" "$OUT/headers/module.modulemap"
cp "$OUT/gen/coffeecan.swift" "$PACKAGE/Sources/CoffeeCanCore/CoffeeCan.generated.swift"

LIBS=
for T in $TARGET $IOS_TARGETS; do
  LIBS="$LIBS -library target/$T/$PROFILE/libcoffeecan.a -headers $OUT/headers"
done
xcodebuild -create-xcframework $LIBS -output "$PACKAGE/CoffeeCanFFI.xcframework" >/dev/null

echo "built $PACKAGE/CoffeeCanFFI.xcframework ($PROFILE: $TARGET $IOS_TARGETS)"
