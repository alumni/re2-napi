# Contributing to re2-napi

## Build

This needs [pnpm](https://pnpm.io/installation), Rust 1.95 or later, and a C++20 compiler.

```sh
git clone --recurse-submodules https://github.com/alumni/re2-napi.git
cd re2-napi
pnpm install
pnpm run build
pnpm test
```

## Commands

| Command                   | What it does                                                    |
| ------------------------- | --------------------------------------------------------------- |
| `pnpm run build`          | Builds `re2.<system>.node` with napi-rs                         |
| `pnpm test`               | Runs the tests of node-re2, and `tests/test-napi.mjs`           |
| `pnpm run test:multi-env` | Tests several environments in one process                       |
| `pnpm run test:bun`       | Runs the tests with Bun                                         |
| `pnpm run build:wasm`     | Builds the WebAssembly fallback, on Linux                       |
| `pnpm run test:wasm`      | Runs the tests with that                                        |
| `pnpm run test:rust`      | Runs the unit tests in Rust                                     |
| `pnpm run fuzz`           | Compares results with node-re2 on random patterns and texts     |
| `pnpm run bench`          | Compares the speed with node-re2                                |
| `pnpm run lint`           | Runs Prettier, rustfmt, and Clippy                              |
| `pnpm run gen-unicode`    | Generates `src/unicode_properties.rs` from the Unicode database |

## Structure

`re2.js` loads the addon, which is Rust in `src/`. That calls RE2 through the C functions in
`csrc/`. RE2 and Abseil are submodules in `vendor/`, and `build.rs` compiles them.

`wasm/index.js` loads the WebAssembly build with [emnapi](https://github.com/toyobayashi/emnapi),
which implements Node-API in JavaScript. Set `NAPI_RS_FORCE_WASI=1` to use it where there is a native
binary too.

## Release

```sh
pnpm version patch # or minor, major
git push --follow-tags
```

The tag starts the "Release" workflow, which publishes the packages.
