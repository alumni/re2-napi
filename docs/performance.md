# Performance

`RegExp` is faster for most calls, so use this package where a pattern or a text can be hostile, not
for speed.

- Create an `RE2` object once and use it again: `new RE2()` takes a few microseconds.
- If you need only the positions of all matches, use [`offsets()`](api.md#offsets): on a long text it
  is 3.4x as fast as a loop over `exec()`, and 11x on a `Buffer`.
- To match many patterns, use [`RE2.Set`](api.md#re2set).

All results here are from 25 December 2026, on an AMD Ryzen 7 7840HS with Linux and Node.js 26.15.1,
with the `performance` power profile. Exact copies of one binary differ by up to 25% in short calls,
so all numbers are medians of eight copies, and a difference of less than 10% means little. See
[Benchmarks](../bench/README.md) to run the comparison with node-re2 yourself.

## Compared with RegExp

The short strings have about 50 characters, and each call gets another one:

| Call                                           | `RegExp` |  `RE2` |
| ---------------------------------------------- | -------: | -----: |
| `test()` on a short string                     |    24 ns | 124 ns |
| `exec()` on a short string                     |    36 ns | 258 ns |
| `replace()` on a short string                  |    45 ns | 274 ns |
| `match()` with `/\d+/g` on 120 KB              |    79 µs | 579 µs |
| `/[a-z]+\d[A-Z]{3}/` on 120 KB without a match |   342 µs | 130 µs |

## Compared with node-re2

This is the latest commit of node-re2, `767a16d`, which is not released yet:

| Call                              | node-re2 `767a16d` | re2-napi | Speed |
| --------------------------------- | -----------------: | -------: | ----: |
| `test()`, the same string again   |             101 ns |   116 ns | 0.87x |
| `test()`, another string          |             111 ns |   121 ns | 0.91x |
| `test()` on a `Buffer`            |              85 ns |   109 ns | 0.78x |
| `search()`, the same string again |             156 ns |   153 ns | 1.02x |
| `exec()`, the same string again   |             668 ns |   242 ns |  2.8x |
| `exec()`, another string          |             685 ns |   251 ns |  2.7x |
| `exec()`, named groups            |            1.36 µs |   397 ns |  3.4x |
| `exec()` on a `Buffer`            |            1.11 µs |   769 ns |  1.4x |
| `match()` with the `g` flag       |            1.32 µs |  1.04 µs |  1.3x |
| `replace()` with a string         |             299 ns |   256 ns |  1.2x |
| `replace()` with a template       |             406 ns |   462 ns | 0.88x |
| `replace()` with a function       |            2.49 µs |  2.10 µs |  1.2x |
| `split()`                         |            1.26 µs |   995 ns |  1.3x |
| `new RE2()`                       |            3.56 µs |  3.44 µs | 1.03x |
| `lastIndex`                       |              62 ns |    84 ns | 0.74x |
| `offsets()`, 3 matches            |             955 ns |  1.09 µs | 0.88x |
| `RE2.Set`, 10,000 patterns        |              48 µs |    51 µs | 0.96x |

These find all 6,000 matches in a text of 120 KB:

| Call                              | node-re2 `767a16d` | re2-napi | Speed |
| --------------------------------- | -----------------: | -------: | ----: |
| `offsets()`                       |            0.52 ms |  0.46 ms |  1.1x |
| `offsets()` on a `Buffer`         |            0.51 ms |  0.45 ms |  1.1x |
| `matchAll()`                      |            3.77 ms |  1.68 ms |  2.2x |
| `matchAll()` on a `Buffer`        |            6.85 ms |  4.48 ms |  1.5x |
| `exec()` in a loop                |            3.67 ms |  1.56 ms |  2.3x |
| `exec()` in a loop, on a `Buffer` |            6.84 ms |  4.99 ms |  1.4x |

Matching with hundreds or thousands of `RE2` objects, one after the other, is slower than in
node-re2: 0.7x. A call through Node-API has a fixed cost that direct access to V8 does not have, and
it shows in calls that do little else.

Compared with the released node-re2 1.27.3:

- `test()`, `search()`, `exec()`, and `replace()` on another string are 4.6x to 6.3x as fast.
- `RE2.Set` with thousands of patterns is 2.5x to 3.7x as fast.
- Hundreds or thousands of `RE2` objects, one after the other, are 4.4x to 5.2x as fast.
- `offsets()` on a long text is 7x to 13x as fast as a loop over `exec()` there, which has no
  `offsets()`.
- Calls that build no result, on a string or a buffer that node-re2 has just seen, are slower: 0.5x
  to 0.8x.

## The WebAssembly build

It is slower than the native one:

- Calls on short strings take 2 to 8 times as long, and reading `lastIndex` or `source` 13 to 14
  times.
- `new RE2()` takes almost twice as long.
- Long texts take up to 8 times as long, but only 1.5 times with `offsets()`. `RE2.Set` takes up to 7
  times as long.
- `test()` on a `Buffer` takes 9 to 12 times as long, and `exec()` 3 times.
