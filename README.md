# re2-napi

[Node-API](https://nodejs.org/api/n-api.html) bindings for Google's
[RE2](https://github.com/google/re2), written in Rust. It is a drop-in replacement for
[node-re2](https://github.com/uhop/node-re2) 1.27.3: the same API, the same behaviour, and
node-re2's own test suite passes.

RE2 matches in linear time, so a hostile pattern or input cannot cause a
[ReDoS](https://en.wikipedia.org/wiki/ReDoS).

What Node-API changes: one binary works in every version of Node.js from 22.14 on, and in Bun.
node-re2 needs a binary for each major version of Node.js, and does not run in Bun.

## Use

Install the package under the name `re2`, and existing code needs no change:

```sh
npm install re2@npm:re2-napi
```

Or use its own name, `re2-napi`, with `npm install re2-napi`.

```js
const RE2 = require('re2');

new RE2('a(?<rest>b*)', 'u').exec('abbc').groups.rest; // 'bb'
'abbc'.replace(new RE2('b', 'g'), 'x'); // 'axxc'
new RE2.Set(['^/users', '^/posts']).match('/posts/1'); // [1]
```

See the [documentation of node-re2](https://github.com/uhop/node-re2#readme) for the API.

npm installs only the binary for your system, about 0.6 MB, and runs no install script. The binaries
are in optional dependencies, so do not leave those out. There is one for each of these systems:

| System                                  | x64 | arm64 |
| --------------------------------------- | --- | ----- |
| Linux with glibc 2.28 or later          | yes | yes   |
| Linux with musl 1.2, for example Alpine | yes | yes   |
| macOS 11 or later                       | yes | yes   |
| Windows                                 | yes | yes   |

### Other systems

On any other processor, npm installs a WebAssembly build instead: 0.3 MB, and its runtime
[emnapi](https://github.com/toyobayashi/emnapi), 1.3 MB unpacked. It gives the same results, but it
is slower, see [Speed](#speed), and it keeps the memory that the longest text needed.

On x64 and arm64, npm cannot tell that it is needed, for example on FreeBSD. Ask for it with
`cpu=wasm32` in the `.npmrc` of your project, or once with
`npm install --cpu=wasm32 re2@npm:re2-napi`.

For full speed, build the addon with Rust 1.88 or later and a C++20 compiler, see
[Development](#development). Then use the directory: `npm install re2@file:../re2-napi`.

## Differences from node-re2

- `source`, `flags`, `lastIndex`, and the other properties are accessors of the prototype, like
  those of `RegExp`. In node-re2 each object has its own. You can see that only with
  `Object.keys()`, `hasOwnProperty()`, `console.log()`, and when you assign to a read-only property
  in strict mode, which throws here.
- The names in the `groups` argument of a replacer function are in the order of the pattern, not
  of the alphabet.
- A `lastIndex` inside a surrogate pair moves to the end of the pair. node-re2 does that too, but
  then every index it reports is one too low.
- `$<$1>` in a replacement replaces `$1` if the pattern has no named groups, like `RegExp`.
  node-re2 leaves `$1` as it is.
- A `lastIndex` of 2³¹ or more stays large. In node-re2 it becomes 0.
- `exec()`, `match()`, and `replace()` ignore `lastIndex` where `RegExp` does: without the `g` and
  `y` flags, and in `match()` and `replace()` with the `g` flag. In node-re2 1.27.3, `exec()` starts
  there, and a `lastIndex` past the end makes the others find nothing.
- `\cj`, a surrogate pair like `\ud83d\ude00`, and properties like `\P{Lowercase}` with the `i` flag
  work like in `RegExp`. In node-re2 1.27.3 they fail or match something else.

The unreleased version of node-re2 (`767a16d`) works like this package in the last two points.

In Bun, three tests of node-re2 fail. They expect a `RangeError` for strings that are too long for
V8, but Bun allows strings four times as long.

In the WebAssembly build, each worker thread has its own `RE2.unicodeWarningLevel`, and
`RE2.toString()` shows JavaScript instead of `[native code]`. It can crash a program that embeds
Node.js and ends one of several environments in the same V8 isolate. Worker threads are fine.

## Speed

`npm run bench` compares this package with node-re2. These are results for short strings, on an
AMD Ryzen 7 7840HS with Linux and Node.js 26.15.1, with the `performance` power
profile. Exact copies of one binary differ by up to 25% in short calls, so these are medians of eight
copies, and of five runs for `RE2.Set`:

| Call                              | node-re2 1.27.3 | re2-napi | Speed |
| --------------------------------- | --------------: | -------: | ----: |
| `test()`, the same string again   |           62 ns |   108 ns | 0.58x |
| `test()`, another string          |          785 ns |   116 ns |  6.7x |
| `search()`, the same string again |          112 ns |   152 ns | 0.74x |
| `exec()`, the same string again   |          597 ns |   263 ns |  2.3x |
| `exec()`, another string          |         1.25 µs |   272 ns |  4.6x |
| `exec()`, named groups            |         1.28 µs |   436 ns |  2.9x |
| `replace()` with a string         |          890 ns |   260 ns |  3.4x |
| `replace()` with a function       |         2.46 µs |  2.10 µs |  1.2x |
| `split()`                         |         1.22 µs |  1.01 µs |  1.2x |
| `new RE2()`                       |         3.49 µs |  3.52 µs | 0.99x |
| `RE2.Set`, 10,000 patterns        |          157 µs |    48 µs |  3.2x |

Slower than node-re2 1.27.3:

- Calls that build no result, on a string or a buffer that node-re2 has just seen: 0.6x to 0.85x.
  A call through Node-API has a fixed cost that direct access to V8 does not have.
- `lastIndex`: 0.84x.
- `split()` of a long text into single characters: 0.82x.

The unreleased version of node-re2 (`767a16d`) is faster with short strings. Compared with that,
`test()` on strings and `RE2.Set` with thousands of patterns take about the same time, `replace()`
with a string is 1.1x as fast, and `exec()` on short strings is still 2.5x to 3.4x as fast. These are
slower: `replace()` with a template (0.9x), `test()` on a buffer (0.8x), `lastIndex` (0.8x), and
matching with thousands of `RE2` objects (0.75x).

The WebAssembly build is slower than the native one:

- Calls on short strings take 3 to 9 times as long, and reading `lastIndex` or `source` 13 to 16
  times.
- `new RE2()` takes twice as long.
- Long texts take up to 8 times as long.
- `test()` on a `Buffer` takes 9 to 13 times as long, and `exec()` 3 times.

## Development

```sh
git clone --recurse-submodules https://github.com/alumni/re2-napi.git
cd re2-napi
npm install
npm run build # needs Rust and a C++20 compiler
npm test
```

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

`re2.js` loads the addon, which is Rust in `src/`. That calls RE2 through the C functions in
`csrc/`. RE2 and Abseil are submodules in `vendor/`, and `build.rs` compiles them.

`wasm/index.js` loads the WebAssembly build with [emnapi](https://github.com/toyobayashi/emnapi),
which implements Node-API in JavaScript. Set `NAPI_RS_FORCE_WASI=1` to use it where there is a native
binary too.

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

## License

MIT. This is a port of [node-re2](https://github.com/uhop/node-re2) by Eugene Lazutkin and its
contributors: the tests, the types, and most of the benchmarks come from there. Those parts keep
their BSD 3-Clause license. RE2 has a BSD license too, and Abseil has the Apache License 2.0.
`THIRD-PARTY-LICENSES.md` has the licenses of all of these, and of everything else in the binaries.
