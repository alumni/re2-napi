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

For full speed, build the addon from source, and install its directory: `npm install ../re2-napi`.

### Dependencies that use `re2`

Only if one of your dependencies loads `re2` itself, and you want it to use this package, add an
override to the `package.json` of your project, and run `npm install`:

```json
{
    "overrides": {
        "re2": "npm:re2-napi@^0.4.0"
    }
}
```

If `re2` is an optional peer dependency there, npm does not install it on its own. Then add the
override, and also run `npm install re2@npm:re2-napi@^0.4.0`.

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

Compared with the latest commit of node-re2 (`767a16d`, not released yet), on Linux x64 with
Node.js 26:

- `exec()` on a string is 2.5x to 3.2x as fast, and `matchAll()` 2.1x.
- `test()`, `search()`, and `replace()` on a string, `new RE2()`, and `RE2.Set` are about as fast:
  0.9x to 1.1x.
- `test()` on a `Buffer` and reading `lastIndex` are slower, 0.8x, and so is matching with hundreds
  of `RE2` objects, one after the other: 0.7x. A call through Node-API has a fixed cost, which shows
  in calls that do little else.

Compared with the released node-re2 1.27.3, `test()`, `search()`, `exec()`, and `replace()` on
another string each time are 4.2x to 6.3x as fast. On the same string or `Buffer` again, calls that
build no result, like `test()`, are slower: 0.6x to 0.8x.

If you need only the positions of all matches, use `offsets()`: on a long text it is 3.5x as fast as
a loop over `exec()`, and 11x on a `Buffer`.

The WebAssembly build is slower than the native one: most calls take 2 to 9 times as long, `test()`
on a `Buffer` up to 12 times, and reading `lastIndex` or `source` up to 16 times.

## Development

See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

BSD 3-Clause, the license of [node-re2](https://github.com/uhop/node-re2). This is a port of node-re2
by Eugene Lazutkin and its contributors: the tests, the types, and most of the benchmarks come from
there.

RE2 has a BSD license too, and Abseil has the Apache License 2.0. `THIRD-PARTY-LICENSES.md` has the
licenses of these two, and of everything else in the binaries.
