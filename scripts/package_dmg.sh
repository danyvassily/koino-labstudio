#!/bin/zsh
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APP_SRC="$ROOT/dist/staging/KOINO labstudio.app"
VER="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$ROOT/app/Info.plist")"
OUT_DMG="$ROOT/dist/KOINO-labstudio-v${VER}-arm64.dmg"

if [[ ! -d "$APP_SRC" ]]; then
  "$ROOT/scripts/build.sh"
fi

STAGE_DMG="$(mktemp -d "${TMPDIR:-/tmp}/koino-dmg.XXXXXX")"
trap 'rm -rf "$STAGE_DMG"' EXIT

ditto --noextattr "$APP_SRC" "$STAGE_DMG/KOINO labstudio.app"
xattr -cr "$STAGE_DMG/KOINO labstudio.app"
ln -s /Applications "$STAGE_DMG/Applications"
codesign --verify --deep --strict "$STAGE_DMG/KOINO labstudio.app"
hdiutil create -volname "KOINO labstudio" -srcfolder "$STAGE_DMG" -ov -format UDZO "$OUT_DMG"

echo "DMG_OK -> $OUT_DMG"
