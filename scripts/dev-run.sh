#!/bin/bash
set -e
cd "$(dirname "$0")/.."
bin=fenix
pkg=phoenix-app
features=()
mode=run
while [ $# -gt 0 ]; do
  case "$1" in
    --example) bin=; ex=$2; shift 2 ;;
    --hot) features+=(hot-reload); shift ;;
    --build) mode=build; shift ;;
    --) shift; break ;;
    *) break ;;
  esac
done
tc=()
flags=()
if [ -z "$PHX_STABLE" ] && rustup +nightly component list --installed 2>/dev/null | grep -q '^rustc-codegen-cranelift'; then
  tc=(+nightly)
  flags=(-Zcodegen-backend --config 'profile.dev-fast.codegen-backend="cranelift"' --config 'profile.dev-fast.package."*".codegen-backend="llvm"')
  export RUSTFLAGS="${RUSTFLAGS:--Zshare-generics=y}"
  export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-target/nightly}"
fi
if [ -z "$CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER" ] && command -v mold >/dev/null; then
  m=$(dirname "$(readlink -f "$(command -v mold)")")/../libexec/mold
  [ -x "$m/ld" ] && export RUSTFLAGS="${RUSTFLAGS} -Clink-arg=-B$m"
fi
sel=(--bin "$bin"); [ -n "$ex" ] && sel=(--example "$ex")
f=(); [ ${#features[@]} -gt 0 ] && f=(--features "$(IFS=,; echo "${features[*]}")")
[ "$mode" = build ] && exec cargo "${tc[@]}" build "${flags[@]}" --profile dev-fast -p "$pkg" "${sel[@]}" "${f[@]}"
exec cargo "${tc[@]}" run "${flags[@]}" --profile dev-fast -p "$pkg" "${sel[@]}" "${f[@]}" -- "$@"
