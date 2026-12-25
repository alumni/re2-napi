# re2-napi

`RegExp` for Node.js and Bun, made for untrusted text. It has the API of `RegExp`, but uses Google's
[RE2](https://github.com/google/re2), which searches for a match in linear time. `RegExp` can take
exponential time, which attackers use for a [ReDoS](https://en.wikipedia.org/wiki/ReDoS):

```js
const text = 'a'.repeat(28) + '!';

/(a+)+$/.test(text); // takes about 18 seconds, and twice as long for each further letter
new RE2('(a+)+$').test(text); // takes about 0.02 milliseconds
```

This is the time for one search. To find [all matches](docs/regexp.md#time-to-find-all-matches), some
patterns need quadratic time.

It is a drop-in replacement for [node-re2](docs/node-re2.md), and also for `RegExp`, except for
[what RE2 does differently](docs/regexp.md).

It is written in Rust with [Node-API](https://nodejs.org/api/n-api.html), so one binary works in every
version of Node.js from 22.14 on, and in Bun.

## Use

```sh
npm install re2-napi
```

```js
const RE2 = require('re2-napi'); // or: import RE2 from 're2-napi'

new RE2('a(?<rest>b*)').exec('abbc').groups.rest; // 'bb'
'abbc'.replace(new RE2('b', 'g'), 'x'); // 'axxc'
```

It also does what `RegExp` cannot:

```js
new RE2.Set(['^/users', '^/posts']).match('/posts/1'); // [1]: which of many patterns match
new RE2('b', 'g').offsets('abcb'); // Int32Array [1, 2, 3, 4]: only the positions
new RE2('b').replace(Buffer.from('abc'), 'x'); // Buffer 'axc': no conversion to a string
```

- [API](docs/api.md)
- [Moving from `RegExp`](docs/regexp.md): RE2 has no lookaround and no backreferences, and some
  patterns match something else, for example `\s`
- [Moving from node-re2](docs/node-re2.md)

## Supported systems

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

In this build, each worker thread has its own `RE2.unicodeWarningLevel`. It can crash a program that
embeds Node.js and ends one of several environments in the same V8 isolate. Worker threads are fine.

For full speed, build the addon from source, and install its directory: `npm install ../re2-napi`.

## Performance

`RegExp` is faster for most calls, so use this package where a pattern or a text can be hostile, not
for speed. These are results on an AMD Ryzen 7 7840HS with Linux and Node.js 26:

| Call                                           | `RegExp` |  `RE2` |
| ---------------------------------------------- | -------: | -----: |
| `test()` on a short string                     |    23 ns | 136 ns |
| `exec()` on a short string                     |    47 ns | 364 ns |
| `replace()` on a short string                  |    88 ns | 467 ns |
| `match()` with `/\d+/g` on 120 KB              |    38 µs | 313 µs |
| `/[a-z]+\d[A-Z]{3}/` on 120 KB without a match |   469 µs | 130 µs |

- Create an `RE2` object once and use it again: `new RE2()` takes a few microseconds.
- If you need only the positions of all matches, use `offsets()`: on a long text it is 3.5x as fast as
  a loop over `exec()`, and 11x on a `Buffer`.
- To match many patterns, use `RE2.Set`.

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
