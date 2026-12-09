#!/bin/sh
# Builds the Android bundle for Google Play and tags the commit it was built from,
# so that every build in the store can be traced to its source:
#   android/app/build/outputs/bundle/release/app-release.aab
#   android/app/build/outputs/bundle/release/mapping-<version>-<code>.txt   for Play Console, with the bundle
#   tag android-<version>-<code>, e.g. android-1.0-10
# Raise versionCode in android/app/build.gradle.kts and commit before running: it
# refuses to build from uncommitted changes or for a code that is already tagged.
# The tag is made here and not pushed: push it once the bundle is uploaded,
#   git push origin android-<version>-<code>
# Tags mark the source only. No built app is published on GitHub.
set -eu
cd "$(dirname "$0")/.."

GRADLE=android/app/build.gradle.kts
VERSION=$(sed -n 's/.*versionName = "\(.*\)".*/\1/p' "$GRADLE" | head -1)
CODE=$(sed -n 's/.*versionCode = \([0-9]*\).*/\1/p' "$GRADLE" | head -1)
TAG="android-$VERSION-$CODE"

[ -n "$VERSION" ] && [ -n "$CODE" ] || { echo "could not read the version from $GRADLE"; exit 1; }
[ -z "$(git status --porcelain --untracked-files=no)" ] || { echo "uncommitted changes: commit them first, so the tag is what was built"; exit 1; }
if git rev-parse -q --verify "refs/tags/$TAG" >/dev/null; then
  echo "$TAG exists already: raise versionCode in $GRADLE and commit"; exit 1
fi

./scripts/build-android.sh
(cd android && ./gradlew -q bundleRelease)

OUT=android/app/build/outputs
cp "$OUT/mapping/release/mapping.txt" "$OUT/bundle/release/mapping-$VERSION-$CODE.txt"
# NOTES=file gives the tag its release notes, under its first line; they can also be put in afterwards:
# git tag -f -a "$TAG" "$TAG^{}" -F notes.txt
if [ -n "${NOTES:-}" ]; then
  git tag -a "$TAG" -m "Android $VERSION ($CODE)" -m "$(cat "$NOTES")"
else
  git tag -a "$TAG" -m "Android $VERSION ($CODE), as built for Google Play"
fi
echo "built $OUT/bundle/release/app-release.aab and tagged $TAG at $(git rev-parse --short HEAD)"
echo "once it is uploaded: git push origin $TAG"
