# Contributing to re2-napi

## Build

This needs Rust 1.88 or later and a C++20 compiler.

```sh
git clone --recurse-submodules https://github.com/alumni/re2-napi.git
cd re2-napi
npm install
npm run build
npm test
```

## Commands

| Command                  | What it does                                                    |
| ------------------------ | --------------------------------------------------------------- |
| `npm run build`          | Builds `re2.<system>.node` with napi-rs                         |
| `npm test`               | Runs the tests of node-re2, and `tests/test-napi.mjs`           |
| `npm run test:multi-env` | Tests several environments in one process                       |
| `npm run test:bun`       | Runs the tests with Bun                                         |
| `npm run build:wasm`     | Builds the WebAssembly fallback, on Linux                       |
| `npm run test:wasm`      | Runs the tests with that                                        |
| `npm run test:rust`      | Runs the unit tests in Rust                                     |
| `npm run fuzz`           | Compares results with node-re2 on random patterns and texts     |
| `npm run bench`          | Compares the speed with node-re2                                |
| `npm run lint`           | Runs Prettier, rustfmt, and Clippy                              |
| `npm run gen-unicode`    | Generates `src/unicode_properties.rs` from the Unicode database |

## Structure

`re2.js` loads the addon, which is Rust in `src/`. That calls RE2 through the C functions in
`csrc/`. RE2 and Abseil are submodules in `vendor/`, and `build.rs` compiles them.

`wasm/index.js` loads the WebAssembly build with [emnapi](https://github.com/toyobayashi/emnapi),
which implements Node-API in JavaScript. Set `NAPI_RS_FORCE_WASI=1` to use it where there is a native
binary too.

## Benchmarks

`npm run bench` compares the speed with the node-re2 that npm installed. To compare with another
version, build that and run `node bench/compare.mjs --baseline <path of node-re2>`.

## Release

`npm version patch` (or `minor`, `major`) makes a commit and a tag, and `git push --follow-tags`
starts the "Release" workflow. It builds a package with a binary for each system,
`@re2-napi/<system>`, one with the WebAssembly build, `@re2-napi/wasm32-wasip1`, and `re2-napi`,
which has those as optional dependencies. It installs them on
each system, runs the tests, and publishes them to npm. If it fails halfway, run it again: it skips
what is on npm already.

The workflow has no npm token. npm trusts it through
[trusted publishing](https://docs.npmjs.com/trusted-publishers), which each package needs, and which
works only for a package that exists. So a package for a new system needs these steps, once:

1. Run the "Release" workflow by hand (`gh workflow run release.yml`) and download its artifact
   (`gh run download --name npm-packages --dir packages`).
2. `npm login`, then `scripts/publish-packages.sh packages`.
3. For each new package:
   `npm trust github <package> --file release.yml --repo alumni/re2-napi --allow-publish`. The next
   release must follow within two days, or npm drops the trust and you must repeat this step.
