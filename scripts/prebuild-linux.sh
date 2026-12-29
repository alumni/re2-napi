#!/bin/sh
# Builds dist/native/re2.linux-*.node in a container with old system libraries, so the binary works
# in old distributions too: glibc 2.28 like Node.js 22, or musl 1.2.
#
# Run after `pnpm ci`: scripts/prebuild-linux.sh gnu|musl [docker|podman]
set -eu

arch=$(uname -m)
root=$(cd "$(dirname "$0")/.." && pwd)
case "$1" in
    gnu)
        image=quay.io/pypa/manylinux_2_28_$arch
        # the image has no Node.js, but the one of this system works there
        node=$(dirname "$(dirname "$(node -p process.execPath)")")
        ;;
    musl)
        image=quay.io/pypa/musllinux_1_2_$arch
        node=
        ;;
    *)
        echo "Usage: $0 gnu|musl [docker|podman]" >&2
        exit 1
        ;;
esac

mkdir -p "$root/dist/native" "$root/.pnpm"
# The crates in .pnpm are links to the store of pnpm, which the container cannot see. With an empty
# directory in its place, Cargo downloads them.
empty=$(mktemp -d)
trap 'rmdir "$empty"' EXIT
# the container only reads the sources, and writes nothing but the binary
"${2:-docker}" run --rm \
    -v "$root:/source:ro" -v "$root/dist/native:/output" -v "$empty:/source/.pnpm:ro" \
    ${node:+-v "$node:/node:ro"} \
    -e "TARGET=$arch-unknown-linux-$1" "$image" sh -euc '
        if [ -d /node ]; then PATH=/node/bin:$PATH; else apk add -q nodejs; fi
        curl -sSf https://sh.rustup.rs | sh -s -- -qy --profile minimal
        . "$HOME/.cargo/env"
        # napi-rs looks for a cross-linker for this target, but the container has the right system
        export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=cc
        cd /source
        node node_modules/@napi-rs/cli/dist/cli.js build --platform --release --binary-only \
            --manifest-path rust/Cargo.toml \
            --target "$TARGET" --target-dir /tmp/target --output-dir /output -- --locked
    '
