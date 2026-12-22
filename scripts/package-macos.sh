#!/usr/bin/env bash
# Package a native Apple Silicon (arm64) Aura.app, zip and DMG.
# Usage: scripts/package-macos.sh <version> [binary] [out-dir]
# Runs on macOS only (uses sips, iconutil, codesign, ditto, hdiutil).
set -euo pipefail

VERSION="${1:?usage: package-macos.sh <version> [binary] [out-dir]}"
BIN="${2:-target/aarch64-apple-darwin/release/aura}"
OUT="${3:-dist}"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

if [ ! -f "$BIN" ]; then
  echo "error: missing build artifact: $BIN" >&2
  exit 1
fi
ARCHS="$(lipo -archs "$BIN")"
case " $ARCHS " in
  *" arm64 "*) ;;
  *)
    echo "error: $BIN is not an arm64 Mach-O binary (archs: $ARCHS)" >&2
    exit 1
    ;;
esac

APP="$OUT/Aura.app"
rm -rf "$APP" "$OUT/dmg-stage"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/aura"
chmod 755 "$APP/Contents/MacOS/aura"
cp LICENSE "$APP/Contents/Resources/LICENSE" 2>/dev/null || true

if [ -f assets/icon.png ]; then
  ICONSET="$OUT/AppIcon.iconset"
  rm -rf "$ICONSET"
  mkdir -p "$ICONSET"
  for size in 16 32 128 256 512; do
    sips -z "$size" "$size" assets/icon.png --out "$ICONSET/icon_${size}x${size}.png" >/dev/null
    double=$((size * 2))
    sips -z "$double" "$double" assets/icon.png --out "$ICONSET/icon_${size}x${size}@2x.png" >/dev/null
  done
  iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/AppIcon.icns"
  rm -rf "$ICONSET"
fi

BUILD="${VERSION%%-*}"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <key>CFBundleDisplayName</key><string>Aura</string>
  <key>CFBundleExecutable</key><string>aura</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundleIdentifier</key><string>io.aura.browser</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>Aura</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${VERSION}</string>
  <key>CFBundleVersion</key><string>${BUILD}</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSPrincipalClass</key><string>NSApplication</string>
</dict>
</plist>
PLIST

# Ad-hoc signature: makes the bundle internally consistent on Apple Silicon.
# Distribution is not Developer ID signed or notarized (see release notes).
codesign --force --deep --sign - "$APP"
codesign --verify --deep --strict --verbose=2 "$APP"

ZIP="$OUT/aura-${VERSION}-macos-arm64.zip"
DMG="$OUT/aura-${VERSION}-macos-arm64.dmg"
rm -f "$ZIP" "$DMG"
ditto -c -k --keepParent "$APP" "$ZIP"

STAGE="$OUT/dmg-stage"
mkdir -p "$STAGE"
cp -R "$APP" "$STAGE/Aura.app"
ln -s /Applications "$STAGE/Applications"
hdiutil create -volname "Aura ${VERSION}" -srcfolder "$STAGE" -ov -format UDZO "$DMG" >/dev/null
rm -rf "$STAGE"

shasum -a 256 "$ZIP" "$DMG" > "$OUT/checksums-macos-arm64.txt"
echo "packaged:"
ls -lh "$ZIP" "$DMG" "$OUT/checksums-macos-arm64.txt"
