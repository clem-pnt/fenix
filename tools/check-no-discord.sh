#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
if grep -rniE 'discord(app)?\.(com|gg|net|media|new)' crates mobile/crates --include='*.rs'; then
    exit 1
else
    status=$?
    [ "$status" -eq 1 ] || exit "$status"
fi
