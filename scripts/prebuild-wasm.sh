#!/bin/sh
# Builds dist/wasm/re2.wasm32-wasip1.wasm, for systems without a native binary.
#
# Run after `pnpm ci`, on Linux with Rust: scripts/prebuild-wasm.sh
set -eu
cd "$(dirname "$0")/.."

# the C++ compiler and libraries for WebAssembly
version=35
if [ -z "${WASI_SDK_PATH:-}" ]; then
    export WASI_SDK_PATH="$PWD/target/wasi-sdk-$version"
    if [ ! -d "$WASI_SDK_PATH" ]; then
        case "$(uname -m)" in
            x86_64)
                arch=x86_64
                sum=92848e3c1e3ba924d88489232ab916af7e7ff143ae9dd5f0e437ee0ba4e88d72
                ;;
            aarch64)
                arch=arm64
                sum=9f80f1cf1a9fcbcd205a9ac1f0a73b3e979b1f21a91838969429a4fd6401c76d
                ;;
            *)
                echo "Set WASI_SDK_PATH, there is no download for this processor" >&2
                exit 1
                ;;
        esac
        archive="$WASI_SDK_PATH.tar.gz"
        mkdir -p "$WASI_SDK_PATH.tmp"
        curl -sSfL "https://github.com/WebAssembly/wasi-sdk/releases/download/wasi-sdk-$version/wasi-sdk-$version.0-$arch-linux.tar.gz" \
            -o "$archive"
        echo "$sum  $archive" | sha256sum -c -
        tar xzf "$archive" -C "$WASI_SDK_PATH.tmp" --strip-components=1
        rm "$archive"
        mv "$WASI_SDK_PATH.tmp" "$WASI_SDK_PATH"
    fi
fi

rustup target add wasm32-wasip1
# napi-rs also makes loaders, but wasm/index.cts is smaller and does not need `node:wasi`
pnpm exec napi build --platform --release --binary-only --manifest-path rust/Cargo.toml \
    --target wasm32-wasip1 --output-dir target/wasm
mkdir -p dist/wasm
cp target/wasm/re2.wasm32-wasip1.wasm dist/wasm/
ls -l dist/wasm/re2.wasm32-wasip1.wasm
