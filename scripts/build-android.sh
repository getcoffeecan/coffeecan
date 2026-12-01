#!/bin/sh
# Builds the Rust core for Android and wraps it for Kotlin:
#   android/Generated/jniLibs/<abi>/libcoffeecan.so                  one for each kind of device
#   android/Generated/bindings/uniffi/coffeecan/coffeecan.kt         the Kotlin bindings
# Both are generated; neither is committed. Run this before building the app.
# Needs: rustup target add aarch64-linux-android x86_64-linux-android,
# cargo install cargo-ndk, and an Android NDK (ANDROID_NDK_HOME, or one under
# the SDK that ANDROID_HOME or android/local.properties points at).
set -eu
cd "$(dirname "$0")/.."
GEN=android/Generated

if [ -z "${ANDROID_NDK_HOME:-}" ]; then
  SDK=${ANDROID_HOME:-$(sed -n 's/^sdk.dir=//p' android/local.properties 2>/dev/null)}
  ANDROID_NDK_HOME=$(ls -d "$SDK"/ndk/* 2>/dev/null | sort | tail -1)
  export ANDROID_NDK_HOME
fi
[ -d "${ANDROID_NDK_HOME:-}" ] || { echo "No Android NDK found: set ANDROID_NDK_HOME"; exit 1; }

# The bindings are read from a library built for this machine, so they cannot drift from it.
cargo build -p coffeecan --features ffi --release
rm -rf "$GEN/bindings" "$GEN/jniLibs"
cargo run -q -p uniffi-bindgen -- generate --library target/release/libcoffeecan.dylib --language kotlin --out-dir "$GEN/bindings"
python3 scripts/fix-kotlin-bindings.py "$GEN/bindings/uniffi/coffeecan/coffeecan.kt"

# A phone (arm64-v8a) and the emulator on a Mac with Apple silicon runs arm64 too; x86_64 for other emulators.
# Phones with 16 KB memory pages (Android 15 on) want every part of the library laid out on 16 KB lines.
PAGES="-C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-Wl,-z,common-page-size=16384"
CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="$PAGES" CARGO_TARGET_X86_64_LINUX_ANDROID_RUSTFLAGS="$PAGES" \
  cargo ndk -t arm64-v8a -t x86_64 -o "$GEN/jniLibs" build -p coffeecan --features ffi --release

echo "built $GEN (arm64-v8a, x86_64)"
