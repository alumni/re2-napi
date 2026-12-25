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
- [Performance](docs/performance.md)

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
is [slower](docs/performance.md#the-webassembly-build), and it keeps the memory that the longest text
needed.

On x64 and arm64, npm cannot tell that it is needed, for example on FreeBSD. Ask for it with
`cpu=wasm32` in the `.npmrc` of your project, or once with
`npm install --cpu=wasm32 re2-napi`.

In this build, each worker thread has its own `RE2.unicodeWarningLevel`. It can crash a program that
embeds Node.js and ends one of several environments in the same V8 isolate. Worker threads are fine.

For full speed, build the addon from source, and install its directory: `npm install ../re2-napi`.

## Performance

`RegExp` is faster for most calls, so use this package where a pattern or a text can be hostile, not
for speed. The WebAssembly build is slower than the native one: most calls take 2 to 8 times as long.
See [Performance](docs/performance.md) for results and advice.

## Development

See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

BSD 3-Clause, the license of [node-re2](https://github.com/uhop/node-re2). This is a port of node-re2
by Eugene Lazutkin and its contributors: the tests, the types, and most of the benchmarks come from
there.

RE2 has a BSD license too, and Abseil has the Apache License 2.0. `THIRD-PARTY-LICENSES.md` has the
licenses of these two, and of everything else in the binaries.
