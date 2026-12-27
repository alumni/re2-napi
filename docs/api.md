# API

`RE2` has the constructor, the properties, and the methods of
[`RegExp`](https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/RegExp),
and works with the methods of strings. This page has what `RE2` adds, and a short reference of the
rest. See [Moving from RegExp](regexp.md) before you move a pattern from `RegExp`.

- [Create](#create)
- [Properties](#properties)
- [Methods](#methods)
- [`offsets()`](#offsets)
- [Binary input](#binary-input)
- [`RE2.Set`](#re2set)
- [Static members](#static-members)
- [TypeScript](#typescript)

## Create

```js
const RE2 = require('re2-napi'); // or: import RE2 from 're2-napi'

String(new RE2('b+', 'g')); // '/b+/gu'
String(new RE2(/b+/gi)); // '/b+/giu'
String(new RE2(/b+/gi, 'm')); // '/b+/mu'
```

`new RE2(pattern, flags, options)` takes a string, a `RegExp`, another `RE2`, or
[binary data](#binary-input) in UTF-8 as the pattern. A number counts as a string. Flags in the
second argument replace those of the pattern, unless they are `undefined`. `new` is optional.

The only option is `maxMem`, the largest amount of memory for the compiled pattern, in bytes. It is
8 MiB by default. A pattern that repeats a large class many times, such as `\p{L}{2,100}`, needs
more. A copy of an `RE2` object keeps it.

It throws a `SyntaxError` for a pattern that RE2 does not support, so compile patterns once, when
your program starts. Compiling costs much more than matching.

| Flag | Property     | Meaning                                                           |
| ---- | ------------ | ----------------------------------------------------------------- |
| `d`  | `hasIndices` | Results have `indices`                                            |
| `g`  | `global`     | Find all matches                                                  |
| `i`  | `ignoreCase` | Ignore case                                                       |
| `m`  | `multiline`  | `^` and `$` also match at line breaks                             |
| `s`  | `dotAll`     | `.` also matches `\n`                                             |
| `u`  | `unicode`    | Match characters, not UTF-16 code units. This is always on in RE2 |
| `y`  | `sticky`     | Match only at `lastIndex`                                         |

## Properties

`source`, `flags`, `lastIndex`, and the properties in the table above are those of `RegExp`. There
are two more:

- `groupNames` has the name of each group by its number, with `''` for the whole match and for
  groups without a name.
- `internalSource` is the pattern that RE2 gets, after the translation from the syntax of `RegExp`.

```js
new RE2('(\\d+)-(?<month>\\d+)').groupNames; // ['', '', 'month']
new RE2('(?<letter>\\p{Letter})').internalSource; // '(?P<letter>\\pL)'
```

## Methods

`exec()`, `test()`, and `toString()` are those of `RegExp`. An `RE2` object also works in `match()`,
`matchAll()`, `replace()`, `replaceAll()`, `search()`, and `split()` of a string:

```js
new RE2('(?<rest>b+)').exec('abbc').groups.rest; // 'bb'
new RE2('b').test('abc'); // true

'2026-12-25'.match(new RE2('\\d+', 'g')); // ['2026', '12', '25']
'2026-12-25'.replace(new RE2('(\\d+)-(\\d+)-(\\d+)'), '$3.$2.$1'); // '25.12.2026'
'abc'.replace(new RE2('b'), (match) => match.toUpperCase()); // 'aBc'
'a, b,c'.split(new RE2(', ?')); // ['a', 'b', 'c']
'abc'.search(new RE2('c')); // 2
```

The same methods are on the `RE2` object too, with the string as the first argument. There they also
take [binary input](#binary-input):

| Method                           | Like                             |
| -------------------------------- | -------------------------------- |
| `re.match(input)`                | `input.match(re)`                |
| `re.matchAll(input)`             | `input.matchAll(re)`             |
| `re.replace(input, replacement)` | `input.replace(re, replacement)` |
| `re.search(input)`               | `input.search(re)`               |
| `re.split(input, limit)`         | `input.split(re, limit)`         |

## `offsets()`

`re.offsets(input, options)` tells where the matches are, without a copy of their text. It is the
fastest way to find all matches in a long text. The result is an `Int32Array` with the start and the
end of each match:

```js
new RE2('b', 'g').offsets('abcb'); // Int32Array [1, 2, 3, 4]
new RE2('x', 'g').offsets('abcb'); // Int32Array []
```

| Option   | Default  | Meaning                                               |
| -------- | -------- | ----------------------------------------------------- |
| `groups` | `0`      | How many groups to add after each match               |
| `limit`  | no limit | The largest number of matches, only with the `g` flag |

Each match takes `2 * (groups + 1)` numbers. A group that is not part of the match has `-1, -1`:

```js
const re = new RE2('(\\w)=(\\d)?', 'g');
re.offsets('a=1 b=', { groups: 2 }); // Int32Array [0, 3, 0, 1, 2, 3, 4, 6, 4, 5, -1, -1]
```

Without the `g` flag it returns only the first match. With `g` it starts at `lastIndex`. With a
`limit`, it also sets `lastIndex` to where the next call continues, and to 0 when nothing is left:

```js
const re = new RE2('a', 'g');
re.offsets('aaa', { limit: 2 }); // Int32Array [0, 1, 1, 2]
re.offsets('aaa', { limit: 2 }); // Int32Array [2, 3]
re.offsets('aaa', { limit: 2 }); // Int32Array []
```

The offsets are 32-bit, so an input of 2 GiB or more throws a `RangeError`.

## Binary input

All methods of an `RE2` object, and of `RE2.Set`, also take UTF-8 text in a `Buffer`, any other
typed array, a `DataView`, an `ArrayBuffer`, or a `SharedArrayBuffer`. This saves the conversion of
data from a file or the network to a string.

- The parts of the text in a result are `Buffer` objects.
- `index`, `indices`, `lastIndex`, `search()`, and `offsets()` count bytes, not UTF-16 code units.

```js
const data = Buffer.from('é1é2');

new RE2('\\d').search('é1é2'); // 1
new RE2('\\d').search(data); // 2
new RE2('\\d').exec(data)[0]; // Buffer '1'
new RE2('\\d', 'g').replace(data, '#'); // Buffer 'é#é#'
```

Use the methods of the `RE2` object, because a `Buffer` has no `match()` or `replace()`.

A replacement can be binary too, also for a string. A function gets strings and a position in UTF-16
code units, even if the input is binary. Set its property `useBuffers` to `true` to get `Buffer`
objects and a position in bytes:

```js
const mark = (match, position) => `[${position}]`;
new RE2('\\d').replace(Buffer.from('é1'), mark); // Buffer 'é[1]'

mark.useBuffers = true;
new RE2('\\d').replace(Buffer.from('é1'), mark); // Buffer 'é[2]'
```

Bytes that are not valid UTF-8 match nothing, not even `.`, but the text around them still matches.

## `RE2.Set`

`RE2.Set` matches many patterns in one pass, and tells which of them match. This is much faster than
one `RE2` object for each, for example for routes or filter rules.

```js
const routes = new RE2.Set(['^/users', '^/posts', '^/posts/\\d+$']);

routes.match('/posts/1'); // [1, 2]
routes.match('/about'); // []
routes.test('/users'); // true
```

`match()` returns the indices of the patterns in ascending order. It has no positions and no groups:
use an `RE2` object with the pattern that matched for those.

`new RE2.Set(patterns, flags, options)` takes any iterable of patterns, each like the pattern of
`new RE2()`. You can leave out `flags` or `options`. Without `flags`, it uses those of the `RegExp`
and `RE2` objects in the list, which must have the same `i`, `m`, `s`, and `u` flags.

| Option   | Default        | Meaning                                                                 |
| -------- | -------------- | ----------------------------------------------------------------------- |
| `anchor` | `'unanchored'` | `'start'`: match only at the start. `'both'`: match only the whole text |
| `maxMem` | 8 MiB          | The largest amount of memory for the compiled patterns, in bytes        |

If the patterns do not fit in `maxMem`, the constructor throws an `Error`.

The properties `size`, `sources`, `source`, `flags`, `anchor`, and `maxMem` are read-only.

```js
new RE2.Set(['a', 'ab'], { anchor: 'both' }).match('ab'); // [1]
new RE2.Set([/a/i, /b/i]).flags; // 'iu'
new RE2.Set(['a', 'b']).sources; // ['a', 'b']
```

## Static members

- `RE2.escape(string)` escapes text for use in a pattern, like
  [`RegExp.escape()`](https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/RegExp/escape),
  but also in Node.js 22, which does not have that.
- `RE2.getUtf8Length(string)` returns the size of a string in UTF-8, in bytes.
- `RE2.getUtf16Length(data)` returns the length that UTF-8 data has as a string, or -1 if it is not
  binary.
- `RE2.unicodeWarningLevel` tells what happens when a pattern has no `u` flag, which `RE2` adds
  silently by default. The values are `'nothing'`, `'warnOnce'`, `'warn'`, and `'throw'`. It applies
  to the whole process, worker threads included, but in the WebAssembly build only to the current
  thread.

```js
RE2.escape('1.5 €'); // '\\x31\\.5\\x20€'
new RE2(RE2.escape('1.5 €') + '$').test('for 1.5 €'); // true
RE2.getUtf8Length('é'); // 2
RE2.getUtf16Length(Buffer.from('é')); // 1
```

## TypeScript

The package has its own types. The type `RE2` extends `RegExp`, so TypeScript accepts an `RE2`
object where a function wants a `RegExp`. At run time `instanceof RegExp` is `false`.
