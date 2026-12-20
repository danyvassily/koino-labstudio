#!/bin/zsh
set -euo pipefail
export COPYFILE_DISABLE=1
export MACOSX_DEPLOYMENT_TARGET=14.0

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
STAGING_DIR="$ROOT/dist/staging"
# File Provider may immediately restore Finder metadata under Documents.
SIGN_DIR="$(mktemp -d -t koino-sign)"
trap 'rm -rf "$SIGN_DIR"' EXIT
APP_DIST="$SIGN_DIR/KOINO labstudio.app"
MACOS_DIR="$APP_DIST/Contents/MacOS"
RESOURCES_DIR="$APP_DIST/Contents/Resources"

echo "1/4 Building Rust daemon (koino-labstudio-daemon)..."
(cd "$ROOT/daemon" && cargo build --release)

echo "2/4 Assembling bundle in $APP_DIST..."
mkdir -p "$MACOS_DIR" "$RESOURCES_DIR" "$STAGING_DIR"
cp "$ROOT/daemon/target/release/koino-labstudio-daemon" "$MACOS_DIR/koino-labstudio-daemon"
cp "$ROOT/daemon/target/release/koino-labstudio-daemon" "$STAGING_DIR/koino-labstudio-daemon"
chmod 700 "$MACOS_DIR/koino-labstudio-daemon" "$STAGING_DIR/koino-labstudio-daemon"
cp "$ROOT/app/Info.plist" "$APP_DIST/Contents/Info.plist"
cp "$ROOT/app/Resources/AppIcon.icns" "$RESOURCES_DIR/AppIcon.icns"
cp "$ROOT/app/Resources/BrandIcon.png" "$RESOURCES_DIR/BrandIcon.png"
cp "$ROOT/app/Resources/BrandLogo.png" "$RESOURCES_DIR/BrandLogo.png"

echo "3/4 Compiling SwiftUI app (Swift 6)..."
SWIFT_SOURCES=()
while IFS= read -r line; do
  SWIFT_SOURCES+=("$line")
done < <(find "$ROOT/app/Sources" -maxdepth 1 -name '*.swift' | LC_ALL=C sort)

swiftc -O -parse-as-library -swift-version 6 \
  -framework SwiftUI -framework AppKit -framework Foundation -framework UniformTypeIdentifiers \
  -framework Security \
  "${SWIFT_SOURCES[@]}" \
  -o "$MACOS_DIR/KOINOLabstudio"

echo "4/4 Code signing & strict verification..."
SIGN_ID="-"
WANTED_ID="${KOINO_SIGN_IDENTITY:-KOINO Labstudio Local}"
if security find-identity -v -p codesigning 2>/dev/null | grep -Fq "\"$WANTED_ID\""; then
  SIGN_ID="$WANTED_ID"
  echo "Using persistent local code-signing identity: $SIGN_ID"
fi
xattr -cr "$APP_DIST"
codesign --force --deep --sign "$SIGN_ID" "$APP_DIST"
codesign --verify --deep --strict "$APP_DIST"

DEST="$STAGING_DIR/KOINO labstudio.app"
if [[ -d "$DEST" ]]; then mv "$DEST" "$SIGN_DIR/previous.app"; fi
ditto --noextattr "$APP_DIST" "$DEST"
codesign --verify --deep --strict "$DEST"
echo "BUILD_OK -> $DEST"
