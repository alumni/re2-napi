# Contributing to re2-napi

## Build

This needs [pnpm](https://pnpm.io/installation), Node.js 22.18 or later, which runs TypeScript, Rust
1.95 or later, and a C++20 compiler.

```sh
git clone --recurse-submodules https://github.com/alumni/re2-napi.git
cd re2-napi
pnpm install
pnpm run build
pnpm test
```

## Commands

| Command                   | What it does                                                         |
| ------------------------- | -------------------------------------------------------------------- |
| `pnpm run build`          | Builds the TypeScript and the addon                                  |
| `pnpm run build:ts`       | Builds only the TypeScript: `dist/esm`, `dist/cjs`, `dist/wasm`      |
| `pnpm run build:native`   | Builds only the addon with napi-rs, to `dist/native`                 |
| `pnpm test`               | Runs the tests of node-re2, and those of this package                |
| `pnpm run test:multi-env` | Tests several environments in one process                            |
| `pnpm run test:bun`       | Runs the tests with Bun                                              |
| `pnpm run build:wasm`     | Builds the WebAssembly fallback, on Linux                            |
| `pnpm run test:wasm`      | Runs the tests with that                                             |
| `pnpm run test:rust`      | Runs the unit tests in Rust                                          |
| `pnpm run fuzz`           | Compares results with node-re2 on random patterns and texts          |
| `pnpm run bench`          | Compares the speed with node-re2                                     |
| `pnpm run format`         | Formats with Oxfmt and rustfmt                                       |
| `pnpm run lint`           | Builds the TypeScript, then runs Oxlint and Clippy                   |
| `pnpm run ts-check`       | Checks the types of all TypeScript                                   |
| `pnpm run gen-unicode`    | Generates `rust/src/unicode_properties.rs` from the Unicode database |

## Structure

| Folder                         | What is in it                                                          |
| ------------------------------ | ---------------------------------------------------------------------- |
| `rust/`                        | The addon. `src/` calls RE2 through the C functions in `csrc/`         |
| `rust/vendor/`                 | RE2 and Abseil as submodules, which `rust/build.rs` compiles           |
| `ts/`                          | The library: it loads the addon and adds what JavaScript does better   |
| `wasm/`                        | The loader of the WebAssembly build                                    |
| `tests/`, `bench/`, `scripts/` | TypeScript that Node.js runs without a build                           |
| `dist/`                        | Everything that gets built, except for the cache of Cargo in `target/` |

`Cargo.toml` in the root is only for the workspace: pnpm installs the crates of the `Cargo.lock`
next to it.

The library has two entry points, `ts/index.mts` for `import` and `ts/index.cts` for `require()`.
All other files are compiled twice, to `dist/esm` and `dist/cjs`. Both builds load the same addon,
so they share one `RE2` class. `ts/helpers.ts` has the functions that the addon calls, and
`rust/src/helpers.rs` calls them.

Tests, benchmarks, and scripts import `re2-napi`, which is the build in `dist/`. So run
`pnpm run build:ts` after a change in `ts/` or `wasm/`.

`wasm/index.cts` uses [emnapi](https://github.com/toyobayashi/emnapi), which implements Node-API in
JavaScript. Set `NAPI_RS_FORCE_WASI=1` to use it where there is a native binary too.

## Release

```sh
pnpm version patch # or minor, major
git push --follow-tags
```

The tag starts the "Release" workflow, which publishes the packages.
