#!/bin/bash
# Passe tout Fenix (desktop, serveur, mobile) à une version : packaging/bump-version.sh 0.3.1
set -euo pipefail
v=${1:?usage : $0 X.Y.Z[-beta.N]}
cd "$(dirname "$0")/.."
packaging/version-code.sh "$v" >/dev/null
sed -i "0,/^version = \".*\"/s//version = \"$v\"/" Cargo.toml mobile/Cargo.toml
cargo update -w --offline -q
(cd mobile && cargo update -w --offline -q)
grep -m1 '^version' Cargo.toml mobile/Cargo.toml
echo "versionCode Android : $(packaging/version-code.sh "$v")"
