#!/bin/sh
# Builds the Rust core for macOS and wraps it for Swift:
#   apple/CoffeeCanCore/CoffeeCanFFI.xcframework          the static library and its C header
#   apple/CoffeeCanCore/Sources/CoffeeCanCore/CoffeeCan.generated.swift   the Swift bindings
# Both are generated; neither is committed. Run this before `swift build`.
set -eu
cd "$(dirname "$0")/.."

TARGET=aarch64-apple-darwin
PROFILE=${PROFILE:-release}
export MACOSX_DEPLOYMENT_TARGET=14.0

if [ "$PROFILE" = release ]; then FLAG=--release; else FLAG=; fi
cargo build -p coffeecan --features ffi --target "$TARGET" $FLAG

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

xcodebuild -create-xcframework \
  -library "$LIB_DIR/libcoffeecan.a" -headers "$OUT/headers" \
  -output "$PACKAGE/CoffeeCanFFI.xcframework" >/dev/null

echo "built $PACKAGE/CoffeeCanFFI.xcframework ($PROFILE, $TARGET)"
