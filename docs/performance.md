# Performance

`RegExp` is faster for most calls, so use this package where a pattern or a text can be hostile, not
for speed.

- Create an `RE2` object once and use it again: `new RE2()` takes a few microseconds.
- If you need only the positions of all matches, use [`offsets()`](api.md#offsets): on a long text it
  is 3.4x as fast as a loop over `exec()`, and 10x on a `Buffer`.
- To match many patterns, use [`RE2.Set`](api.md#re2set).

All results here are from 27 December 2026, on an AMD Ryzen 7 7840HS with Linux and Node.js 26.15.1,
with the `performance` power profile. Short calls differ by up to 25% between copies and builds of the
same code, so all numbers are medians of eight, and a difference of less than 10% means little. See
[Benchmarks](../bench/README.md) to run the comparison with `node-re2` yourself.

## Compared with `RegExp`

The short strings have about 50 characters, and each call gets another one:

| Call                                           | `RegExp` |  `RE2` |
| ---------------------------------------------- | -------: | -----: |
| `test()` on a short string                     |    27 ns | 104 ns |
| `exec()` on a short string                     |    34 ns | 251 ns |
| `replace()` on a short string                  |    44 ns | 259 ns |
| `match()` with `/\d+/g` on 120 KB              |    93 µs | 597 µs |
| `/[a-z]+\d[A-Z]{3}/` on 120 KB without a match |   361 µs | 131 µs |

## Compared with `node-re2`

| Call                              | node-re2 1.28.0 | re2-napi | Speed |
| --------------------------------- | --------------: | -------: | ----: |
| `test()`, the same string again   |          104 ns |    99 ns | 1.05x |
| `test()`, another string          |          111 ns |   104 ns | 1.06x |
| `test()` on a `Buffer`            |           84 ns |   100 ns | 0.84x |
| `search()`, the same string again |          154 ns |   144 ns | 1.07x |
| `exec()`, the same string again   |          654 ns |   246 ns |  2.7x |
| `exec()`, another string          |          659 ns |   251 ns |  2.6x |
| `exec()`, named groups            |         1.40 µs |   409 ns |  3.4x |
| `exec()` on a `Buffer`            |         1.12 µs |   751 ns |  1.5x |
| `match()` with the `g` flag       |         1.40 µs |  1.10 µs |  1.3x |
| `replace()` with a string         |          273 ns |   261 ns | 1.05x |
| `replace()` with a template       |          398 ns |   481 ns | 0.83x |
| `replace()` with a function       |         2.57 µs |  2.35 µs | 1.09x |
| `split()`                         |         1.32 µs |  1.06 µs |  1.3x |
| `new RE2()`                       |         3.60 µs |  3.54 µs | 1.02x |
| `lastIndex`                       |           63 ns |    88 ns | 0.72x |
| `offsets()`, 3 matches            |         1.03 µs |  1.11 µs | 0.93x |
| `RE2.Set`, 10,000 patterns        |           52 µs |    50 µs | 1.02x |

These find all 6,000 matches in a text of 120 KB:

| Call                              | node-re2 1.28.0 | re2-napi | Speed |
| --------------------------------- | --------------: | -------: | ----: |
| `offsets()`                       |         0.56 ms |  0.48 ms |  1.2x |
| `offsets()` on a `Buffer`         |         0.55 ms |  0.49 ms |  1.1x |
| `matchAll()`                      |         3.78 ms |  1.73 ms |  2.2x |
| `matchAll()` on a `Buffer`        |         7.06 ms |  4.67 ms |  1.5x |
| `exec()` in a loop                |         3.62 ms |  1.64 ms |  2.2x |
| `exec()` in a loop, on a `Buffer` |         7.02 ms |  5.03 ms |  1.4x |

Matching with hundreds or thousands of `RE2` objects, one after the other, can be slower than in
`node-re2`: 0.7x - 0.8x. A call through Node-API has a fixed cost that direct access to V8 does not
have, and it shows in calls that do little else.

## The WebAssembly build

It is slower than the native one:

- Calls on short strings take 3 to 9 times as long, and reading `lastIndex` or `source` 13 to 15
  times.
- `new RE2()` takes almost twice as long.
- Long texts take up to 8 times as long, but only 1.5 times with `offsets()`. `RE2.Set` takes up to 7
  times as long.
- `test()` on a `Buffer` takes 9 to 12 times as long, and `exec()` 3 times.
