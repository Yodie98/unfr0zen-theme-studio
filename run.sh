#!/bin/sh
# Launch unfr0zen Theme Studio on macOS or Linux.
# Uses a local release build if present, otherwise downloads the latest
# prebuilt binary (no Rust required) or builds from source with cargo.
# Usage: ./run.sh [theme-name] [--check|--snapshot|--grid ...]
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
built="$root/studio/target/release/unfr0zen-theme-studio"
prebuilt="$root/studio/bin/unfr0zen-theme-studio"
repo="Yodie98/unfr0zen-theme-studio"

src_newer_than() {
    find "$root/studio/src" "$root/studio/Cargo.toml" "$root/studio-ui/src" -newer "$1" -print -quit 2>/dev/null | grep -q .
}

download_prebuilt() {
    os=$(uname -s)
    arch=$(uname -m)
    case "$os:$arch" in
        Darwin:arm64)  asset="unfr0zen-theme-studio-macos-arm64.tar.gz" ;;
        Darwin:x86_64) asset="unfr0zen-theme-studio-macos-x86_64.tar.gz" ;;
        Linux:x86_64)  asset="unfr0zen-theme-studio-linux-x86_64.tar.gz" ;;
        *) return 1 ;;
    esac
    command -v curl >/dev/null 2>&1 || return 1
    url="https://github.com/$repo/releases/latest/download/$asset"
    tmp=$(mktemp -d)
    echo "Downloading prebuilt unfr0zen Theme Studio ($asset)..." >&2
    if curl -fsSL "$url" -o "$tmp/$asset" && tar -C "$tmp" -xzf "$tmp/$asset" && [ -f "$tmp/unfr0zen-theme-studio" ]; then
        mkdir -p "$root/studio/bin"
        mv "$tmp/unfr0zen-theme-studio" "$prebuilt"
        chmod +x "$prebuilt"
        rm -rf "$tmp"
        return 0
    fi
    rm -rf "$tmp"
    return 1
}

build_from_source() {
    if ! command -v cargo >/dev/null 2>&1; then
        echo "Could not download a prebuilt binary and 'cargo' is not installed." >&2
        echo "Install Rust from https://rustup.rs/ or download a binary from https://github.com/$repo/releases" >&2
        exit 1
    fi
    if [ ! -f "$root/vendor/unfr0zen/crates/nestlocal-theme/src/engine/theme.rs" ]; then
        echo "Initializing vendor/unfr0zen submodule..." >&2
        git -C "$root" submodule update --init --depth 1 vendor/unfr0zen
    fi
    if [ ! -f "$root/studio-ui/dist/index.html" ] || [ ! -d "$root/studio-ui/node_modules" ]; then
        (cd "$root/studio-ui" && npm ci && npm run build)
    elif find "$root/studio-ui/src" -newer "$root/studio-ui/dist/index.html" -print -quit 2>/dev/null | grep -q .; then
        (cd "$root/studio-ui" && npm run build)
    fi
    cargo build --release --manifest-path "$root/studio/Cargo.toml"
}

if [ -x "$built" ]; then
    if src_newer_than "$built" && command -v cargo >/dev/null 2>&1; then
        build_from_source
    fi
    exec "$built" "$@"
fi

if [ -x "$prebuilt" ]; then
    exec "$prebuilt" "$@"
fi

if download_prebuilt; then
    exec "$prebuilt" "$@"
fi

build_from_source
exec "$built" "$@"
