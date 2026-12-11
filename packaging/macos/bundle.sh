#!/usr/bin/env bash
set -euo pipefail
VERSION="$1" BIN="$2" OUT="$3" SUFFIX="$4"
HERE="$(cd "$(dirname "$0")" && pwd)"
STAGE="$(mktemp -d)"
APP="$STAGE/Fenix.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" "$OUT"
install -m 755 "$BIN" "$APP/Contents/MacOS/fenix"
sed "s/@VERSION@/$VERSION/g" "$HERE/Info.plist" > "$APP/Contents/Info.plist"
ICNS="$HERE/../icons/fenix.icns"
[ -f "$ICNS" ] && cp "$ICNS" "$APP/Contents/Resources/fenix.icns"
codesign --force --deep --sign - "$APP" || true
NAME="fenix-$VERSION-$SUFFIX"
OUT="$(cd "$OUT" && pwd)"
(cd "$STAGE" && ditto -c -k --keepParent "Fenix.app" "$OUT/$NAME.app.zip")
hdiutil create -volname "Fenix" -srcfolder "$APP" -ov -format UDZO "$OUT/$NAME.dmg"
rm -rf "$STAGE"
