# Performance

`RegExp` is faster for most calls, so use this package where a pattern or a text can be hostile, not
for speed.

- Create an `RE2` object once and use it again: `new RE2()` takes a few microseconds.
- If you need only the positions of all matches, use [`offsets()`](api.md#offsets): on a long text it
  is 3.6x as fast as a loop over `exec()`, and 11x on a `Buffer`.
- To match many patterns, use [`RE2.Set`](api.md#re2set).

All results here are from 27 December 2026, on an AMD Ryzen 7 7840HS with Linux and Node.js 26.15.1,
with the `performance` power profile. Exact copies of one binary differ by up to 25% in short calls,
so all numbers are medians of eight copies, and a difference of less than 10% means little. See
[Benchmarks](../bench/README.md) to run the comparison with node-re2 yourself.

## Compared with RegExp

The short strings have about 50 characters, and each call gets another one:

| Call                                           | `RegExp` |  `RE2` |
| ---------------------------------------------- | -------: | -----: |
| `test()` on a short string                     |    25 ns | 110 ns |
| `exec()` on a short string                     |    36 ns | 278 ns |
| `replace()` on a short string                  |    47 ns | 289 ns |
| `match()` with `/\d+/g` on 120 KB              |    85 µs | 594 µs |
| `/[a-z]+\d[A-Z]{3}/` on 120 KB without a match |   357 µs | 129 µs |

## Compared with node-re2

| Call                              | node-re2 1.28.0 | re2-napi | Speed |
| --------------------------------- | --------------: | -------: | ----: |
| `test()`, the same string again   |          104 ns |   104 ns | 1.00x |
| `test()`, another string          |          112 ns |   111 ns | 1.01x |
| `test()` on a `Buffer`            |           84 ns |   106 ns | 0.79x |
| `search()`, the same string again |          155 ns |   159 ns | 0.98x |
| `exec()`, the same string again   |          658 ns |   264 ns |  2.5x |
| `exec()`, another string          |          660 ns |   266 ns |  2.5x |
| `exec()`, named groups            |         1.40 µs |   444 ns |  3.2x |
| `exec()` on a `Buffer`            |         1.13 µs |   790 ns |  1.4x |
| `match()` with the `g` flag       |         1.38 µs |  1.10 µs |  1.3x |
| `replace()` with a string         |          279 ns |   262 ns |  1.1x |
| `replace()` with a template       |          402 ns |   476 ns | 0.84x |
| `replace()` with a function       |         2.56 µs |  2.15 µs |  1.2x |
| `split()`                         |         1.33 µs |  1.10 µs |  1.2x |
| `new RE2()`                       |         3.50 µs |  3.52 µs | 0.99x |
| `lastIndex`                       |           64 ns |    87 ns | 0.74x |
| `offsets()`, 3 matches            |         1.02 µs |  1.13 µs | 0.90x |
| `RE2.Set`, 10,000 patterns        |           53 µs |    55 µs | 0.96x |

These find all 6,000 matches in a text of 120 KB:

| Call                              | node-re2 1.28.0 | re2-napi | Speed |
| --------------------------------- | --------------: | -------: | ----: |
| `offsets()`                       |         0.56 ms |  0.48 ms |  1.2x |
| `offsets()` on a `Buffer`         |         0.56 ms |  0.48 ms |  1.2x |
| `matchAll()`                      |         3.87 ms |  1.86 ms |  2.1x |
| `matchAll()` on a `Buffer`        |         7.07 ms |  4.75 ms |  1.5x |
| `exec()` in a loop                |         3.65 ms |  1.74 ms |  2.1x |
| `exec()` in a loop, on a `Buffer` |         7.07 ms |  5.23 ms |  1.4x |

Matching with hundreds or thousands of `RE2` objects, one after the other, can be slower than in
node-re2: 0.8x. A call through Node-API has a fixed cost that direct access to V8 does not have, and
it shows in calls that do little else.

## The WebAssembly build

It is slower than the native one:

- Calls on short strings take 3 to 9 times as long, and reading `lastIndex` or `source` 13 to 15
  times.
- `new RE2()` takes almost twice as long.
- Long texts take up to 8 times as long, but only 1.5 times with `offsets()`. `RE2.Set` takes up to 7
  times as long.
- `test()` on a `Buffer` takes 9 to 12 times as long, and `exec()` 3 times.
