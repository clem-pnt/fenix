#!/bin/bash
# Joint l'APK et son manifeste de mise à jour à une release GitHub existante (créée par le
# workflow Release) : packaging/release-android.sh v0.3.0
# L'appli lit releases/latest/download/fenix-android.json : seule la dernière release publiée
# (non beta) est proposée en mise à jour.
set -euo pipefail
tag=${1:?usage : $0 vX.Y.Z}
v=${tag#v}
cd "$(dirname "$0")/.."
root=$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -n1)
[[ $root == "$v" ]] || { echo "Cargo.toml est en $root, pas $v" >&2; exit 1; }
[[ -f $HOME/.android/fenix-signing/fenix-release.jks ]] || { echo "clé de release absente" >&2; exit 1; }
gh release view "$tag" -R clem-pnt/fenix >/dev/null
(cd mobile && ABIS="arm64-v8a armeabi-v7a" tools/build-apk.sh)
out=$(mktemp -d)
apk=fenix-$v.apk
cp mobile/target/apk/fenix.apk "$out/$apk"
sha=$(sha256sum "$out/$apk" | cut -d' ' -f1)
python3 - "$v" "$(packaging/version-code.sh "$v")" "https://github.com/clem-pnt/fenix/releases/download/$tag/$apk" "$sha" > "$out/fenix-android.json" <<'PY'
import json, sys
v, code, url, sha = sys.argv[1:]
print(json.dumps({"version_code": int(code), "version_name": v, "url": url, "sha256": sha}, indent=1))
PY
cat "$out/fenix-android.json"
gh release upload "$tag" "$out/$apk" "$out/fenix-android.json" --clobber -R clem-pnt/fenix
rm -rf "$out"
