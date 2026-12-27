# Performance

`RegExp` is faster for most calls, so use this package where a pattern or a text can be hostile, not
for speed.

- Create an `RE2` object once and use it again: `new RE2()` takes a few microseconds.
- If you need only the positions of all matches, use [`offsets()`](api.md#offsets): on a long text it
  is 3.3x as fast as a loop over `exec()`, and 10x on a `Buffer`.
- To match many patterns, use [`RE2.Set`](api.md#re2set).

All results here are from 27 December 2026, on an AMD Ryzen 7 7840HS with Linux and Node.js 26.15.1,
with the `performance` power profile. Short calls differ by up to 25% between copies and builds of the
same code, so all numbers are medians of eight, and a difference of less than 10% means little. See
[Benchmarks](../bench/README.md) to run the comparison with `node-re2` yourself.

## Compared with `RegExp`

The short strings have about 50 characters, and each call gets another one:

| Call                                           | `RegExp` |  `RE2` |
| ---------------------------------------------- | -------: | -----: |
| `test()` on a short string                     |    27 ns | 109 ns |
| `exec()` on a short string                     |    37 ns | 252 ns |
| `replace()` on a short string                  |    49 ns | 261 ns |
| `match()` with `/\d+/g` on 120 KB              |    87 µs | 587 µs |
| `/[a-z]+\d[A-Z]{3}/` on 120 KB without a match |   358 µs | 129 µs |

## Compared with `node-re2`

These are single calls, on a short string unless the row says otherwise. Only the time of `RE2.Set` is
for 200 calls:

| Call                              | node-re2 1.28.0 | re2-napi | Speed |
| --------------------------------- | --------------: | -------: | ----: |
| `test()`, the same string again   |          104 ns |   101 ns | 1.02x |
| `test()`, another string          |          112 ns |   109 ns | 1.02x |
| `test()` on a `Buffer`            |           84 ns |    97 ns | 0.86x |
| `search()`, the same string again |          156 ns |   148 ns | 1.05x |
| `exec()`, the same string again   |          659 ns |   248 ns |  2.7x |
| `exec()`, another string          |          673 ns |   252 ns |  2.7x |
| `exec()`, named groups            |         1.42 µs |   401 ns |  3.5x |
| `exec()` on a `Buffer`            |         1.12 µs |   762 ns |  1.5x |
| `match()` with the `g` flag       |         1.43 µs |  1.06 µs |  1.4x |
| `replace()` with a string         |          275 ns |   258 ns | 1.06x |
| `replace()` with a template       |          411 ns |   460 ns | 0.90x |
| `replace()` with a function       |         2.57 µs |  2.10 µs |  1.2x |
| `split()`                         |         1.33 µs |  1.00 µs |  1.3x |
| `new RE2()`                       |         3.68 µs |  3.60 µs | 1.02x |
| `lastIndex`                       |           64 ns |    79 ns | 0.81x |
| `offsets()`, 3 matches            |         1.00 µs |  1.08 µs | 0.93x |
| `RE2.Set`, 10,000 patterns        |           53 µs |    51 µs | 1.04x |

These find all 6,000 matches in a text of 120 KB:

| Call                              | node-re2 1.28.0 | re2-napi | Speed |
| --------------------------------- | --------------: | -------: | ----: |
| `offsets()`                       |         0.56 ms |  0.49 ms |  1.1x |
| `offsets()` on a `Buffer`         |         0.55 ms |  0.48 ms |  1.2x |
| `matchAll()`                      |         3.85 ms |  1.75 ms |  2.2x |
| `matchAll()` on a `Buffer`        |         7.05 ms |  4.51 ms |  1.6x |
| `exec()` in a loop                |         3.65 ms |  1.63 ms |  2.2x |
| `exec()` in a loop, on a `Buffer` |         6.97 ms |  5.00 ms |  1.4x |

Matching with hundreds or thousands of `RE2` objects, one after the other, can be slower than in
`node-re2`: 0.7x - 0.8x. A call through Node-API has a fixed cost that direct access to V8 does not
have, and it shows in calls that do little else.

## The WebAssembly build

It is slower than the native one:

- Calls on short strings take 3 to 10 times as long, and reading `lastIndex` or `source` 12 to 13
  times.
- `new RE2()` takes almost twice as long.
- Long texts take up to 9 times as long, but only 1.5 times with `offsets()`. `RE2.Set` takes up to 8
  times as long.
- `test()` on a `Buffer` takes 13 times as long, and `exec()` 3 times.
