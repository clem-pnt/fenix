#!/bin/sh
# Fails if any Rust source under crates/ or mobile/crates/ names a Discord host.
# Exceptions: files whose tests assert that Discord hosts are refused.
set -eu
cd "$(dirname "$0")/.."
EXCEPTIONS='
crates/phoenix-discord/src/http.rs
'
dirs=crates
[ -d mobile/crates ] && dirs="$dirs mobile/crates"
hits=$(grep -rniE 'discord(app)?\.(com|gg|net|media|new)' $dirs --include='*.rs' || true)
bad=$(printf '%s\n' "$hits" | while IFS= read -r line; do
    [ -n "$line" ] || continue
    file=${line%%:*}
    case "$EXCEPTIONS" in *"
$file
"*) continue ;; esac
    printf '%s\n' "$line"
done)
if [ -n "$bad" ]; then
    printf 'Discord hosts found outside the allowed exceptions:\n%s\n' "$bad"
    exit 1
fi
echo "check-no-discord: OK"
