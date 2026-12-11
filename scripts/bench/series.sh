#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
here=scripts/bench
passes=${1:-3}
bench_bin=${PHX_BENCH_BIN:-$HOME/fenix/int-bin/bench}
live_bin=${PHX_LIVE_BIN:-$HOME/.local/opt/fenix-main/fenix}
out=docs/bench-results/$(date +%Y-%m-%dT%H%M)
mkdir -p "$out"
log() { echo "$*" | tee -a "$out/raw.txt"; }
log "== machine"
log "cpu=$(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2 | xargs) threads=$(nproc) ram_gib=$(awk '/MemTotal/{printf "%.0f", $2/1048576}' /proc/meminfo) kernel=$(uname -r) session=${XDG_SESSION_TYPE:-?}"
log "gpu=$(lspci | grep -iE 'vga|3d' | cut -d: -f3 | xargs)"
log "load_start $($here/load.sh 5)"
log "== sizes"
off_dir=$(dirname "$(readlink -f /proc/"$(pgrep -f 'discord/app-' | head -1)"/exe)")
log "official_version=$(basename "$off_dir") official_install_mib=$(du -sm "$off_dir" | cut -f1) official_main_binary_mib=$(( $(stat -c %s "$off_dir/Discord") / 1048576 ))"
log "phoenix_rev=$(cat "$(dirname "$live_bin")/REV" 2>/dev/null || echo ?) phoenix_binary_mib=$(( $(stat -c %s "$live_bin") / 1048576 ))"
for i in $(seq "$passes"); do
  log "== pass $i"
  log "load $($here/load.sh 5)"
  log "official_idle $($here/procstat.sh 30 $(pgrep -f 'discord/app-'))"
  if pid=$(pgrep -fx "$live_bin.*" | head -1); then
    log "phoenix_live_idle $($here/procstat.sh 30 "$pid") threads=$(ls /proc/$pid/task | wc -l)"
  fi
  if [[ -x $bench_bin ]]; then
    r=$(flock /tmp/phoenix-render.lock phoenix-nice "$bench_bin" 500 2>/dev/null | tr '\n' ' ')
    log "phoenix_headless $r"
  fi
  [[ ${PHX_OFFICIAL_SCROLL:-0} == 1 ]] || { sleep 20; continue; }
  r=$(timeout 40 flock /tmp/discord-cdp-driver.lock node $here/official_scroll.mjs 500 22000 || echo '{"error":"cdp pass failed"}')
  log "official_scroll $r"
  sleep 20
done
log "load_end $($here/load.sh 5)"
python3 -I $here/summarize.py "$out/raw.txt" | tee "$out/summary.md"
