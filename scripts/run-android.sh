#!/bin/sh
# Builds the Android app and runs it in the emulator on the development sheet
# (the CLI's token and current spreadsheet, as COFFEECAN_DEV=1 does on the Mac).
#   scripts/run-android.sh
# SHOW=Review|Allocation|Performance|Income opens on that page; EDIT=<holding name or symbol>, or EDIT=new, opens the editor; HOLDING=<name> opens a holding's page; LICENSE=trial|expired|purchase shows that state of the free trial; PRESET="range=All" starts from those choices; SIGNIN=1 shows the sign-in screen in place of the dev sheet.
# BUILD=0 runs what was built last time. SHOT=path.png also saves a screenshot
# once the app has settled (WAIT=seconds, 12 by default). AVD=name picks the
# emulator to start when none is running.
set -eu
cd "$(dirname "$0")/.."
SDK=${ANDROID_HOME:-$(sed -n 's/^sdk.dir=//p' android/local.properties 2>/dev/null)}
ADB="$SDK/platform-tools/adb"
export JAVA_HOME=${JAVA_HOME:-/opt/homebrew/opt/openjdk@17}
DEV=${COFFEECAN_DEV_DIR:-$HOME/.config/coffee-can}

if [ "${BUILD:-1}" = 1 ]; then
  [ -d android/Generated/jniLibs ] || ./scripts/build-android.sh
  (cd android && ./gradlew assembleDebug -q 2>&1 | grep -v "^w:" | grep -v "^$" || true)
fi

# An emulator, started when there is none. Only ever an emulator: a phone that
# is plugged in keeps its owner's sign-in.
running() { "$ADB" devices | awk '/^emulator-.*(device|offline)$/ { print $1; exit }'; }
if [ -z "$(running)" ]; then
  AVD=${AVD:-$("$SDK/emulator/emulator" -list-avds | head -1)}
  nohup "$SDK/emulator/emulator" -avd "$AVD" -no-snapshot-save -no-boot-anim >/dev/null 2>&1 &
  until [ -n "$(running)" ]; do sleep 2; done
fi
ANDROID_SERIAL=$(running)
export ANDROID_SERIAL
"$ADB" wait-for-device
until [ "$("$ADB" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ]; do sleep 2; done

"$ADB" install -r android/app/build/outputs/apk/debug/app-debug.apk >/dev/null
"$ADB" shell am force-stop com.getcoffeecan.app
# The CLI's sign-in, into the app's own folder (a debug build lets run-as in).
# A read by the CLI first renews its token when that has run out.
[ -x target/debug/coffeecan ] && [ "$DEV" = "$HOME/.config/coffee-can" ] && ./target/debug/coffeecan find >/dev/null 2>&1 || true
"$ADB" shell run-as com.getcoffeecan.app rm -rf files/dev
# FROZEN=1 puts back the reading kept by play-screenshots.sh, so that every shot of a set shows the same figures.
[ -z "${FROZEN:-}" ] || "$ADB" shell "run-as com.getcoffeecan.app sh -c 'rm -rf cache/core-dev && cp -r files/frozen-cache cache/core-dev'"
if [ -z "${SIGNIN:-}" ]; then
"$ADB" shell run-as com.getcoffeecan.app mkdir -p files/dev
for NAME in token.json credentials.json current-sheet.json; do
  "$ADB" shell "run-as com.getcoffeecan.app sh -c 'cat > files/dev/$NAME'" < "$DEV/$NAME"
done
fi
# PROFILE=name names the profile in place of "Coffee Can (dev)".
[ -n "${SIGNIN:-}" ] || printf '%s' "${PROFILE:-}" | "$ADB" shell "run-as com.getcoffeecan.app sh -c 'cat > files/dev/profile.txt'"
"$ADB" shell am start -n com.getcoffeecan.app/app.coffeecan.MainActivity ${SHOW:+--es show "'$SHOW'"} ${EDIT:+--es edit "'$EDIT'"} ${HOLDING:+--es holding "'$HOLDING'"} ${LICENSE:+--es license "$LICENSE"} ${PRESET:+--es preset "'$PRESET'"} >/dev/null
if [ -n "${SHOT:-}" ]; then
  sleep "${WAIT:-12}"
  # SCROLL=pixels moves the page up by that much first.
  if [ -n "${SCROLL:-}" ]; then
    X=$(( $("$ADB" shell wm size | sed -n 's/.*: \([0-9]*\)x.*/\1/p' | tail -1) * 3 / 4 ))
    "$ADB" shell input swipe $X $(( 400 + SCROLL )) $X 400 1500
    sleep 2
  fi
  "$ADB" exec-out screencap -p > "$SHOT"
  echo "saved $SHOT"
fi
