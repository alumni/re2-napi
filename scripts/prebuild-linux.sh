#!/bin/sh
# Builds prebuilds/linux-*/re2.node in a container with old system libraries, so the binary
# works in old distributions too: glibc 2.28 like Node.js 22, or musl 1.2.
#
# Run: scripts/prebuild-linux.sh gnu|musl [docker|podman]
set -eu

arch=$(uname -m)
case "$1" in
  gnu) image=quay.io/pypa/manylinux_2_28_$arch ;;
  musl) image=quay.io/pypa/musllinux_1_2_$arch ;;
  *) echo "Usage: $0 gnu|musl [docker|podman]" >&2; exit 1 ;;
esac
target=$arch-unknown-linux-$1
case "$arch" in
  x86_64) system=linux-x64 ;;
  aarch64) system=linux-arm64 ;;
  *) echo "Unknown processor: $arch" >&2; exit 1 ;;
esac
[ "$1" = gnu ] || system=$system-musl

root=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$root/prebuilds/$system"
# the container only reads the sources, and writes nothing but the binary
"${2:-docker}" run --rm \
  -v "$root:/source:ro" -v "$root/prebuilds/$system:/output" \
  -e "TARGET=$target" -e CARGO_TARGET_DIR=/tmp/target "$image" sh -euc '
    curl -sSf https://sh.rustup.rs | sh -s -- -qy --profile minimal
    . "$HOME/.cargo/env"
    cd /source
    cargo build --release --locked --target "$TARGET"
    cp "/tmp/target/$TARGET/release/libre2_napi.so" /output/re2.node
  '
echo "Built prebuilds/$system/re2.node"
