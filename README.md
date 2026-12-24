# re2-napi

[Node-API](https://nodejs.org/api/n-api.html) bindings for Google's
[RE2](https://github.com/google/re2), written in Rust. It is a drop-in replacement for
[node-re2](https://github.com/uhop/node-re2) 1.27.3: the same API, the same behaviour except for a
few [fixes](#differences-from-node-re2), and node-re2's own test suite passes. It also has
what the next version of node-re2 adds: `offsets()`, `matchAll()`, and `groupNames`.

RE2 matches in linear time, so a hostile pattern or input cannot cause a
[ReDoS](https://en.wikipedia.org/wiki/ReDoS).

What Node-API changes: one binary works in every version of Node.js from 22.14 on, and in Bun.
node-re2 needs a binary for each major version of Node.js, and does not run in Bun.

## Use

```sh
npm install re2-napi
```

```js
const RE2 = require('re2-napi'); // or: import RE2 from 're2-napi'

new RE2('a(?<rest>b*)', 'u').exec('abbc').groups.rest; // 'bb'
'abbc'.replace(new RE2('b', 'g'), 'x'); // 'axxc'
new RE2.Set(['^/users', '^/posts']).match('/posts/1'); // [1]
new RE2('b', 'g').offsets('abcb'); // Int32Array [1, 2, 3, 4]
```

See the [documentation of node-re2](https://github.com/uhop/node-re2#readme) for the API. To switch
from node-re2, replace `re2` with `re2-napi` in your imports.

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
is slower, see [Performance](#performance), and it keeps the memory that the longest text needed.

On x64 and arm64, npm cannot tell that it is needed, for example on FreeBSD. Ask for it with
`cpu=wasm32` in the `.npmrc` of your project, or once with
`npm install --cpu=wasm32 re2-napi`.

For full speed, build the addon with Rust 1.88 or later and a C++20 compiler, see
[Development](#development). Then install the directory: `npm install ../re2-napi`.

### Dependencies that use `re2`

Only if one of your dependencies loads `re2` itself, and you want it to use this package, add an
override to the `package.json` of your project, and run `npm install`:

```json
{
    "overrides": {
        "re2": "npm:re2-napi@^0.2.2"
    }
}
```

If `re2` is an optional peer dependency there, npm does not install it on its own. Then add the
override, and also run `npm install re2@npm:re2-napi@^0.2.2`.

## Differences from node-re2

- `source`, `flags`, `lastIndex`, and the other properties are accessors of the prototype, like
  those of `RegExp`. In node-re2 each object has its own. You can see that only with
  `Object.keys()`, `hasOwnProperty()`, `console.log()`, and when you assign to a read-only property
  in strict mode, which throws here.
- The names in the `groups` argument of a replacer function are in the order of the pattern, not
  of the alphabet.
- A `lastIndex` inside a surrogate pair moves to the end of the pair. node-re2 does that too, but
  in 1.27.3 every index it then reports is one too low.
- `$<$1>` in a replacement replaces `$1` if the pattern has no named groups, like `RegExp`.
  node-re2 leaves `$1` as it is.
- A `lastIndex` of 2³¹ or more stays large. In node-re2 it becomes 0, so there `matchAll()` can
  repeat a match forever in a buffer of more than 2 GiB.
- `matchAll()` copies the object and its `lastIndex` when you call it, like `RegExp`. node-re2 does
  that when the loop starts, so using the object in between changes the matches.
- `exec()`, `match()`, and `replace()` ignore `lastIndex` where `RegExp` does: without the `g` and
  `y` flags, and in `match()` and `replace()` with the `g` flag. In node-re2 1.27.3, `exec()` starts
  there, and a `lastIndex` past the end makes the others find nothing.
- `\cj`, a surrogate pair like `\ud83d\ude00`, and properties like `\P{Lowercase}` with the `i` flag
  work like in `RegExp`. In node-re2 1.27.3 they fail or match something else.
- `offsets()`, `groupNames`, and a `matchAll()` method, which node-re2 1.27.3 does not have.

The latest commit of node-re2 (`767a16d`, not released yet) works like this package in the last
three points.

In Bun, three tests of node-re2 fail. They expect a `RangeError` for strings that are too long for
V8, but Bun allows strings four times as long.

In the WebAssembly build, each worker thread has its own `RE2.unicodeWarningLevel`, and
`RE2.toString()` shows JavaScript instead of `[native code]`. It can crash a program that embeds
Node.js and ends one of several environments in the same V8 isolate. Worker threads are fine.

## Performance

`npm run bench` compares this package with node-re2. These results are for the latest commit of
node-re2, `767a16d`, which is not released yet. They were measured on an AMD Ryzen 7 7840HS with
Linux and Node.js 26.15.1, with the `performance` power profile. Exact copies of one binary differ by
up to 25% in short calls, so all numbers here are medians of eight copies, and a difference of less
than 10% means little.

| Call                              | node-re2 `767a16d` | re2-napi | Speed |
| --------------------------------- | -----------------: | -------: | ----: |
| `test()`, the same string again   |             101 ns |   104 ns | 0.97x |
| `test()`, another string          |             106 ns |   110 ns | 0.97x |
| `test()` on a `Buffer`            |              82 ns |   107 ns | 0.77x |
| `search()`, the same string again |             155 ns |   168 ns | 0.92x |
| `exec()`, the same string again   |             649 ns |   255 ns |  2.5x |
| `exec()`, another string          |             664 ns |   265 ns |  2.5x |
| `exec()`, named groups            |            1.34 µs |   418 ns |  3.2x |
| `exec()` on a `Buffer`            |            1.10 µs |   754 ns |  1.5x |
| `match()` with the `g` flag       |            1.32 µs |  1.06 µs |  1.2x |
| `replace()` with a string         |             286 ns |   258 ns |  1.1x |
| `replace()` with a template       |             392 ns |   450 ns | 0.87x |
| `replace()` with a function       |            2.37 µs |  2.10 µs |  1.1x |
| `split()`                         |            1.24 µs |  1.01 µs |  1.2x |
| `new RE2()`                       |            3.42 µs |  3.32 µs | 1.03x |
| `lastIndex`                       |              62 ns |    78 ns | 0.80x |
| `offsets()`, 3 matches            |             970 ns |  1.06 µs | 0.91x |
| `RE2.Set`, 10,000 patterns        |              48 µs |    49 µs | 0.97x |

These find all 6,000 matches in a text of 120 KB:

| Call                              | node-re2 `767a16d` | re2-napi | Speed |
| --------------------------------- | -----------------: | -------: | ----: |
| `offsets()`                       |            0.51 ms |  0.46 ms |  1.1x |
| `offsets()` on a `Buffer`         |            0.51 ms |  0.46 ms |  1.1x |
| `matchAll()`                      |            3.72 ms |  1.74 ms |  2.1x |
| `matchAll()` on a `Buffer`        |            6.89 ms |  4.54 ms |  1.5x |
| `exec()` in a loop                |            3.52 ms |  1.60 ms |  2.2x |
| `exec()` in a loop, on a `Buffer` |            6.72 ms |  4.93 ms |  1.4x |

So if you need only the positions, `offsets()` is 3.5x as fast as a loop over `exec()`, and 11x on a
`Buffer`.

Matching with hundreds or thousands of `RE2` objects, one after the other, is slower than in
node-re2: 0.7x. A call through Node-API has a fixed cost that direct access to V8 does not have, and
it shows in calls that do little else.

Compared with the released node-re2 1.27.3:

- `test()`, `search()`, `exec()`, and `replace()` on another string are 4.2x to 6.3x as fast.
- `RE2.Set` with thousands of patterns is 2.5x to 3.7x as fast.
- `offsets()` on a long text is 7x to 13x as fast as a loop over `exec()` there, which has no
  `offsets()`.
- Calls that build no result, on a string or a buffer that node-re2 has just seen, are slower: 0.6x
  to 0.8x.

The WebAssembly build is slower than the native one:

- Calls on short strings take 2 to 9 times as long, and reading `lastIndex` or `source` 13 to 16
  times.
- `new RE2()` takes almost twice as long.
- Long texts take up to 8 times as long, but only 1.5 times with `offsets()`. `RE2.Set` takes up to 7
  times as long.
- `test()` on a `Buffer` takes 9 to 12 times as long, and `exec()` 3 times.

To repeat this, build node-re2 and run `node bench/compare.mjs --baseline <path of node-re2>`.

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
