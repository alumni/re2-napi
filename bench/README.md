# Benchmarks

`npm run bench` compares the speed with the node-re2 that npm installed. To compare with another
version, build that and run `node bench/compare.mjs --baseline <path of node-re2>`.

## Results

These results compare this package with the latest commit of node-re2, `767a16d`, which is not
released yet. They were measured on an AMD Ryzen 7 7840HS with Linux and Node.js 26.15.1, with the
`performance` power profile. Exact copies of one binary differ by up to 25% in short calls, so all
numbers here are medians of eight copies, and a difference of less than 10% means little.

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
