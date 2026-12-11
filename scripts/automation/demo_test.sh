#!/bin/sh
set -eu
BIN=${PHX_BIN:-$HOME/fenix/int-bin}
OUT=${1:-./automation-demo}
mkdir -p "$OUT"
export PHX_AUTOMATION=1
export PHX_DEV=1
export PHX_AUTOMATION_NAME="demo-test-$$"
export PHX_MCP_SESSION="demo-test-$$"
"$BIN/automation_host" >"$OUT/host.log" 2>&1 &
host=$!
trap 'kill "$host" 2>/dev/null || true' EXIT INT TERM
sock="$XDG_RUNTIME_DIR/fenix-automation/$PHX_AUTOMATION_NAME.sock"
n=0
until [ -S "$sock" ]; do
  n=$((n + 1))
  [ "$n" -lt 120 ] || { echo "host did not start, see $OUT/host.log"; exit 1; }
  kill -0 "$host" 2>/dev/null || { echo "host exited, see $OUT/host.log"; exit 1; }
  sleep 0.5
done
mcp() { "$BIN/phoenix-mcp" call "$@"; }
mcp navigate '{"route":"/channels/100/1006"}'
mcp wait_for '{"state":{"channel.name":"general"},"timeout_ms":10000}'
mcp wait_for '{"id":"chat#-1","timeout_ms":10000}'
mcp screenshot "{\"path\":\"$OUT/1-channel.png\"}"
mcp hover '{"id":"chat#-1"}'
mcp screenshot "{\"path\":\"$OUT/2-hover.png\"}"
mcp right_click '{"id":"chat#-1"}'
mcp wait_for '{"state":{"menus.message":true},"timeout_ms":5000}'
mcp screenshot "{\"path\":\"$OUT/3-context-menu.png\"}"
mcp key '{"keys":"escape"}'
mcp state
mcp release
echo "screenshots in $OUT"
