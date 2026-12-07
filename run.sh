#!/bin/sh
# Build (if needed) and launch unfr0zen Theme Studio.
# Usage: ./run.sh [theme-name] [--check|--snapshot|--grid ...]
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
bin="$root/studio/target/release/unfr0zen-theme-studio"

if [ ! -f "$root/vendor/unfr0zen/crates/nestlocal-theme/src/engine/theme.rs" ]; then
    echo "Initializing vendor/unfr0zen submodule..." >&2
    git -C "$root" submodule update --init --depth 1 vendor/unfr0zen
fi

needs_build=0
if [ ! -x "$bin" ]; then
    needs_build=1
elif find "$root/studio/src" "$root/studio/Cargo.toml" -newer "$bin" -print -quit 2>/dev/null | grep -q .; then
    needs_build=1
fi

if [ "$needs_build" -eq 1 ]; then
    cargo build --release --manifest-path "$root/studio/Cargo.toml"
fi

exec "$bin" "$@"
