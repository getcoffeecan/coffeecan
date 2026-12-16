#!/bin/sh
# A smoke test of the builds that go to the stores: each is started, a few holdings are added through its
# form, every page is opened, and what each screen shows is read back from a picture of it.
#   scripts/smoke.sh               mac, ios and android
#   scripts/smoke.sh mac ios       only those
# What is run:
#   mac      the app inside the newest apple/archives/CoffeeCan-mac-*.xcarchive, as archived.
#   ios      an archive holds an iPhone binary, which no simulator runs: the same sources are built for the
#            simulator the way the archive is (Release, with the trial and purchase) and that is run.
#   android  the release build (shrunk by R8, signed with the upload key) in the emulator: the universal APK
#            of app-release.aab when bundletool is installed, else `gradlew assembleRelease` of the same sources.
# Two passes on each:
#   sample   the sample portfolio, as a new user finds it, with the store's trial showing; every page.
#   dev      the development sheet (the CLI's sign-in): three holdings of different kinds are added by the
#            form's own save (COFFEECAN_TRY_KIND, PRESET=trykind), found again with the CLI, one is opened,
#            and all three are deleted with their history. Nothing else in the sheet is touched.
# Pictures and the text read from them are kept in target/smoke/<platform>/. Exit status 1 when a check fails.
# The Mac pass takes pictures of windows, so the screen must be awake and unlocked while it runs (the others do not).
# Needs: cargo, Xcode, the Android SDK and an emulator image without the Play Store (adb root), and the CLI
# signed in to the dev sheet (~/.config/coffee-can). Never a phone: only simulators and the emulator.
set -u
cd "$(dirname "$0")/.."
ROOT=$(pwd)
OUT=$ROOT/target/smoke
BIN=$OUT/bin
DEV=${COFFEECAN_DEV_DIR:-$HOME/.config/coffee-can}
CLI=$ROOT/target/debug/coffeecan
OPENED="Zq Bank account"
FAILED=0
[ $# -gt 0 ] || set -- mac ios android

say() { printf '%s\n' "$*"; }
pass() { say "  ok    $*"; }
fail() { say "  FAIL  $*"; FAILED=$((FAILED + 1)); }

mkdir -p "$BIN"
for TOOL in ocr window; do
  if [ ! -x "$BIN/$TOOL" ] || [ "scripts/smoke/$TOOL.swift" -nt "$BIN/$TOOL" ]; then
    swiftc -O "scripts/smoke/$TOOL.swift" -o "$BIN/$TOOL" || { say "could not build $TOOL"; exit 2; }
  fi
done
cargo build -q -p coffeecan-cli || { say "could not build the CLI"; exit 2; }
# A read by the CLI renews its token when that has run out.
"$CLI" find >/dev/null 2>&1 || { say "the CLI is not signed in to a dev sheet ($DEV)"; exit 2; }

# reads PICTURE NAME WORDS: the picture's text goes beside it, and each of WORDS (separated by |) must be in it.
reads() {
  picture=$1; name=$2; words=$3
  if [ ! -s "$picture" ]; then fail "$name: no picture"; return 1; fi
  "$BIN/ocr" "$picture" > "${picture%.png}.txt" 2>/dev/null
  missing=
  old=$IFS; IFS='|'
  for word in $words; do
    grep -qiF -- "$word" "${picture%.png}.txt" || missing="$missing \"$word\""
  done
  IFS=$old
  if [ -n "$missing" ]; then fail "$name: not on screen:$missing"; return 1; fi
  pass "$name"
}

# The id of a holding of the dev sheet by its name, from the CLI's table.
holding_id() { "$CLI" show 2>/dev/null | awk -v name="$1" 'index($0, name) && $1 ~ /^h_/ { print $1; exit }'; }

# for_kinds COMMAND...: runs the command once for each kind of holding the test adds (a first question's title).
for_kinds() { for kind in "Something else" "Bank account" "Bond or bill"; do "$@" "$kind"; done; }

# added PLATFORM: each kind the form saved is in the sheet.
added_one() { if [ -n "$(holding_id "Zq $2")" ]; then pass "$1 dev: added \"Zq $2\""; else fail "$1 dev: \"Zq $2\" is not in the sheet"; fi; }
added() { for_kinds added_one "$1"; }

# Takes out what a pass added, and anything an earlier run left behind.
put_back_one() { while id=$(holding_id "Zq $1") && [ -n "$id" ]; do "$CLI" rm "$id" --history >/dev/null 2>&1 || break; done; }
put_back() { for_kinds put_back_one; }

# apple_pages COMMAND: runs it for each page with the COFFEECAN_SHOW state that opens it on Apple and words
# (separated by |) that only that page shows.
apple_pages() {
  "$1" overview "" "NET WORTH|Grouped by"
  "$1" review review "to look at"
  "$1" allocation allocation "Filter"
  "$1" performance performance "MONEY IN"
  "$1" income income "next 12 months"
  "$1" taxes taxes "federal tax"
  "$1" sold closed "realised"
  "$1" settings settings "Display and privacy"
}

# MARK: Mac

mac() {
  say "Mac"
  archive=$(ls -dt apple/archives/CoffeeCan-mac-*.xcarchive 2>/dev/null | head -1)
  app="$archive/Products/Applications/Coffee Can.app/Contents/MacOS/Coffee Can"
  [ -x "$app" ] || { fail "mac: no archive in apple/archives (scripts/archive-apple.sh mac)"; return; }
  say "  $(basename "$archive"), version $(/usr/libexec/PlistBuddy -c 'Print :ApplicationProperties:CFBundleShortVersionString' "$archive/Info.plist") ($(/usr/libexec/PlistBuddy -c 'Print :ApplicationProperties:CFBundleVersion' "$archive/Info.plist"))"
  shots=$OUT/mac; rm -rf "$shots"; mkdir -p "$shots"

  # run_mac PICTURE SECONDS VAR=value...: starts the archived app, waits, takes a picture of its window, stops it.
  # Fails when the app has gone by then.
  run_mac() {
    picture=$1; seconds=$2; shift 2
    env COFFEECAN_APPEARANCE=light COFFEECAN_SIZE=1200x900 "$@" "$app" >/dev/null 2>&1 &
    pid=$!
    sleep "$seconds"
    if ! kill -0 "$pid" 2>/dev/null; then wait "$pid" 2>/dev/null; return 1; fi
    if [ -n "$picture" ]; then
      wid=$("$BIN/window" "$pid")
      [ -n "$wid" ] && screencapture -x -o -l "$wid" "$picture" 2>/dev/null
      # No picture of a window that is there: the screen is locked or asleep, and nothing can be read.
      [ -s "$picture" ] || asleep=1
    fi
    kill "$pid" 2>/dev/null; wait "$pid" 2>/dev/null
    return 0
  }

  # The sample, with the trial's line as the store build shows it (forced, so the test starts no trial clock).
  mac_page() {
    if run_mac "$shots/sample-$1.png" 8 COFFEECAN_STAGE=sample COFFEECAN_LICENSE=trial COFFEECAN_SHOW="$2"; then
      reads "$shots/sample-$1.png" "mac sample: $1" "$3|Free trial"
    else
      fail "mac sample: $1: the app stopped"
    fi
  }
  asleep=
  apple_pages mac_page
  if [ -n "$asleep" ]; then
    say "  The Mac's screen is locked or asleep, so its windows cannot be pictured. Unlock it and run again."
    return
  fi

  # The dev sheet. The archived app is sandboxed and cannot read the CLI's folder: a copy of the sign-in goes
  # into its own container for the run and is taken away after.
  box="$HOME/Library/Containers/app.coffeecan/Data/tmp/coffee-can-smoke"
  rm -rf "$box"; mkdir -p "$box"
  cp "$DEV/token.json" "$DEV/credentials.json" "$DEV/current-sheet.json" "$box/" 2>/dev/null
  put_back
  mac_add() {
    run_mac "" 18 COFFEECAN_DEV=1 COFFEECAN_DEV_DIR="$box" COFFEECAN_SHOW=add COFFEECAN_TRY_KIND="$1" \
      || fail "mac dev: adding \"$1\": the app stopped"
  }
  for_kinds mac_add
  added mac
  # One of them opened. A picture that does not show it is not kept: were the development sign-in not taken,
  # the window would be whatever profile this Mac is signed in to.
  if run_mac "$shots/dev-holding.png" 14 COFFEECAN_DEV=1 COFFEECAN_DEV_DIR="$box" COFFEECAN_SHOW=holding COFFEECAN_HOLDING="$OPENED"; then
    reads "$shots/dev-holding.png" "mac dev: the page of \"$OPENED\"" "$OPENED" || rm -f "$shots/dev-holding.png" "$shots/dev-holding.txt"
  else
    fail "mac dev: opening \"$OPENED\": the app stopped"
  fi
  put_back
  rm -rf "$box"
}

# MARK: iPhone

ios() {
  say "iPhone (simulator, built as the archive is)"
  sim=${SIM:-iPhone 17}
  shots=$OUT/ios; rm -rf "$shots"; mkdir -p "$shots"
  built="apple/build/smoke-ios/Build/Products/Release-iphonesimulator/Coffee Can.app"
  if [ "${BUILD:-1}" = 1 ]; then
    # Whatever an earlier build left must not stand in for this one.
    rm -rf "$built"
    result=$(cd apple && xcodegen generate --spec project.yml >/dev/null 2>&1
     # Only the Mac's own kind of processor: the core's library for the simulator has no other.
     xcodebuild -project CoffeeCan.xcodeproj -scheme CoffeeCanPhone -configuration Release ONLY_ACTIVE_ARCH=YES \
       -destination "platform=iOS Simulator,name=$sim" -derivedDataPath build/smoke-ios build 2>&1 \
       | grep -E "error:|BUILD (SUCCEEDED|FAILED)" | tail -3)
    case "$result" in
      *"BUILD SUCCEEDED"*) ;;
      *) say "$result"; fail "ios: the build for the simulator failed"; return ;;
    esac
  fi
  [ -d "$built" ] || { fail "ios: there is no build for the simulator (run without BUILD=0)"; return; }
  conditions=$(cd apple && xcodebuild -project CoffeeCan.xcodeproj -scheme CoffeeCanPhone -configuration Release -showBuildSettings 2>/dev/null \
    | sed -n 's/^ *SWIFT_ACTIVE_COMPILATION_CONDITIONS = //p' | head -1)
  case " $conditions " in
    *" STORE "*) ;;
    *) fail "ios: this build has no trial or purchase (apple/Store.xcconfig is missing), so it is not what the archive is"; return ;;
  esac
  xcrun simctl boot "$sim" 2>/dev/null || true
  xcrun simctl bootstatus "$sim" >/dev/null
  # The build that was there goes first, so that a failed install cannot leave it to be tested.
  xcrun simctl uninstall "$sim" app.coffeecan 2>/dev/null
  xcrun simctl install "$sim" "$built" || { fail "ios: the build did not install in the simulator"; return; }

  # run_ios PICTURE SECONDS VAR=value...: starts the app in the simulator, waits, takes a picture, stops it.
  run_ios() {
    picture=$1; seconds=$2; shift 2
    xcrun simctl terminate "$sim" app.coffeecan 2>/dev/null
    pid=$(
      for pair in "$@"; do export "SIMCTL_CHILD_${pair%%=*}=${pair#*=}"; done
      xcrun simctl launch "$sim" app.coffeecan 2>/dev/null | awk '{ print $NF }'
    )
    sleep "$seconds"
    if [ -z "$pid" ] || ! kill -0 "$pid" 2>/dev/null; then return 1; fi
    [ -n "$picture" ] && xcrun simctl io "$sim" screenshot "$picture" >/dev/null 2>&1
    xcrun simctl terminate "$sim" app.coffeecan 2>/dev/null
    return 0
  }

  ios_page() {
    if run_ios "$shots/sample-$1.png" 9 COFFEECAN_STAGE=sample COFFEECAN_LICENSE=trial COFFEECAN_SHOW="$2"; then
      reads "$shots/sample-$1.png" "ios sample: $1" "$3"
    else
      fail "ios sample: $1: the app stopped"
    fi
  }
  apple_pages ios_page

  put_back
  ios_add() {
    run_ios "" 18 COFFEECAN_DEV=1 COFFEECAN_DEV_DIR="$DEV" COFFEECAN_SHOW=add COFFEECAN_TRY_KIND="$1" \
      || fail "ios dev: adding \"$1\": the app stopped"
  }
  for_kinds ios_add
  added ios
  if run_ios "$shots/dev-holding.png" 14 COFFEECAN_DEV=1 COFFEECAN_DEV_DIR="$DEV" COFFEECAN_SHOW=holding COFFEECAN_HOLDING="$OPENED"; then
    reads "$shots/dev-holding.png" "ios dev: the page of \"$OPENED\"" "$OPENED"
  else
    fail "ios dev: opening \"$OPENED\": the app stopped"
  fi
  put_back
  xcrun simctl terminate "$sim" app.coffeecan 2>/dev/null
  xcrun simctl uninstall "$sim" app.coffeecan 2>/dev/null
  [ -n "${KEEP_RUNNING:-}" ] || xcrun simctl shutdown "$sim" 2>/dev/null
}

# MARK: Android

android() {
  say "Android (emulator, release build)"
  sdk=${ANDROID_HOME:-$(sed -n 's/^sdk.dir=//p' android/local.properties 2>/dev/null)}
  adb="$sdk/platform-tools/adb"
  export JAVA_HOME=${JAVA_HOME:-/opt/homebrew/opt/openjdk@17}
  export ANDROID_HOME="$sdk"
  pkg=com.getcoffeecan.app
  shots=$OUT/android; rm -rf "$shots"; mkdir -p "$shots"

  apk=$OUT/android-release.apk
  bundle=android/app/build/outputs/bundle/release/app-release.aab
  rm -f "$apk"
  if command -v bundletool >/dev/null 2>&1 && [ -f "$bundle" ] && [ -f "$DEV/android-upload.properties" ]; then
    value() { sed -n "s/^$1=//p" "$DEV/android-upload.properties" | head -1; }
    rm -f "$OUT/android.apks"
    bundletool build-apks --mode=universal --bundle="$bundle" --output="$OUT/android.apks" \
      --ks="$(value storeFile)" --ks-pass="pass:$(value storePassword)" \
      --ks-key-alias="$(value keyAlias)" --key-pass="pass:$(value keyPassword)" >/dev/null 2>&1 \
      && unzip -p "$OUT/android.apks" universal.apk > "$apk" && say "  the bundle $bundle"
  fi
  if [ ! -s "$apk" ]; then
    [ -d android/Generated/jniLibs ] || ./scripts/build-android.sh >/dev/null
    (cd android && ./gradlew -q assembleRelease 2>&1 | grep -E "^e: |FAILED" | head -5)
    cp android/app/build/outputs/apk/release/app-release.apk "$apk" 2>/dev/null
    say "  gradlew assembleRelease of these sources (bundletool is not installed, so not the bundle itself)"
  fi
  [ -s "$apk" ] || { fail "android: no release build came out"; return; }

  # Only ever an emulator: a phone that is plugged in keeps its owner's sign-in.
  running() { "$adb" devices | awk '/^emulator-.*(device|offline)$/ { print $1; exit }'; }
  ours=
  if [ -z "$(running)" ]; then
    avd=${AVD:-$("$sdk/emulator/emulator" -list-avds | head -1)}
    nohup "$sdk/emulator/emulator" -avd "$avd" -no-snapshot-save -no-boot-anim >/dev/null 2>&1 &
    ours=1
    until [ -n "$(running)" ]; do sleep 2; done
  fi
  ANDROID_SERIAL=$(running); export ANDROID_SERIAL
  "$adb" wait-for-device
  until [ "$("$adb" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ]; do sleep 2; done
  "$adb" root >/dev/null 2>&1; sleep 2; "$adb" wait-for-device
  [ "$("$adb" shell id -u | tr -d '\r')" = 0 ] || { fail "android: this emulator image gives no root (use one without the Play Store)"; return; }
  # A debug build is signed otherwise and would refuse the release one over it.
  "$adb" uninstall "$pkg" >/dev/null 2>&1
  "$adb" install "$apk" >/dev/null 2>&1 || { fail "android: the release build did not install"; return; }

  alive() { [ -n "$("$adb" shell pidof "$pkg" | tr -d '\r')" ]; }
  # run_android PICTURE SECONDS extras...: starts the app, waits, takes a picture. Fails when the app has gone.
  run_android() {
    picture=$1; seconds=$2; shift 2
    "$adb" shell am force-stop "$pkg"
    "$adb" shell am start -n "$pkg/app.coffeecan.MainActivity" "$@" >/dev/null 2>&1
    sleep "$seconds"
    alive || return 1
    [ -z "$picture" ] || "$adb" exec-out screencap -p > "$picture"
    return 0
  }

  # As a new user finds it: the sign-in screen, then the sample by its button.
  if run_android "$shots/signin.png" 10; then
    if reads "$shots/signin.png" "android: the first screen" "sample data"; then
      at=$(grep -iF "sample data" "$shots/signin.txt" | head -1 | awk '{ print $1, $2 }')
      "$adb" shell input tap $at
      sleep 10
      if alive; then
        "$adb" exec-out screencap -p > "$shots/sample-overview.png"
        reads "$shots/sample-overview.png" "android sample: overview" "NET WORTH|Start yours|Free trial"
      else
        fail "android sample: the app stopped"
      fi
    fi
  else
    fail "android: the app stopped on its first screen"
  fi

  # The dev sheet: the CLI's sign-in, into the app's own folder (as root: a release build lets no one else in).
  "$adb" shell am force-stop "$pkg"
  home=/data/data/$pkg
  "$adb" shell "mkdir -p $home/files/dev"
  for name in token.json credentials.json current-sheet.json; do
    "$adb" shell "cat > $home/files/dev/$name" < "$DEV/$name"
  done
  owner=$("$adb" shell stat -c %u "$home" | tr -d '\r')
  "$adb" shell "chown -R $owner:$owner $home/files && restorecon -R $home/files" >/dev/null 2>&1

  put_back
  android_add() { run_android "" 20 --es edit new --es preset "'trykind=$1'" || fail "android dev: adding \"$1\": the app stopped"; }
  for_kinds android_add
  added android
  for page in Overview Review Allocation Performance Income Taxes "Private funds" Sold Settings Accounts; do
    file=$(printf '%s' "$page" | tr 'A-Z ' 'a-z-')
    if run_android "$shots/dev-$file.png" 12 --es show "'$page'"; then
      reads "$shots/dev-$file.png" "android dev: $page" "$page"
    else
      fail "android dev: $page: the app stopped"
    fi
  done
  if run_android "$shots/dev-holding.png" 12 --es holding "'$OPENED'"; then
    reads "$shots/dev-holding.png" "android dev: the page of \"$OPENED\"" "$OPENED"
  else
    fail "android dev: opening \"$OPENED\": the app stopped"
  fi
  put_back
  # The release build goes: scripts/run-android.sh installs a debug one, which could not replace it.
  "$adb" uninstall "$pkg" >/dev/null 2>&1
  [ -z "$ours" ] || [ -n "${KEEP_RUNNING:-}" ] || "$adb" emu kill >/dev/null 2>&1
}

for platform in "$@"; do
  case "$platform" in
    mac) mac ;;
    ios) ios ;;
    android) android ;;
    *) say "unknown: $platform (mac, ios, android)"; exit 2 ;;
  esac
done

if [ "$FAILED" -gt 0 ]; then
  say "$FAILED check(s) failed. Pictures: $OUT"
  exit 1
fi
say "All checks passed. Pictures: $OUT"
