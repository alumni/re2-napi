# Moving from RegExp

`RE2` has the API of `RegExp`, but another engine, [RE2](https://github.com/google/re2). RE2 finds a
match in linear time because it leaves out what needs backtracking. Most code needs only another
constructor: replace `new RegExp(` with `new RE2(`, and `/a/g` with `new RE2(/a/g)`. This page has what
to check before that.

## Patterns that fail

These throw a `SyntaxError`, so you notice them when you create the object:

| Pattern                                                | What to do                                            |
| ------------------------------------------------------ | ----------------------------------------------------- |
| Lookahead and lookbehind: `(?=a)`, `(?!a)`, `(?<=a)`   | Match more, and use a group for the part you need     |
| Backreferences: `\1`, `\k<name>`                       | Compare the groups in your code                       |
| More than 1,000 repetitions: `a{1001}`                 | Check the length in your code. Nested counts multiply |
| `[^]` for any character, `[]` for none                 | `[\s\S]` for any character                            |
| `[\b]` for a backspace                                 | `\x08`                                                |
| Escapes of letters without a meaning, like `\q`        | Leave out the backslash                               |
| Two groups with the same name                          | Use two names                                         |
| `$` in the name of a group                             | Use letters, digits, and `_`                          |
| Sets and strings of the `v` flag, like `\p{RGI_Emoji}` | List the characters                                   |

RE2 also refuses a pattern that needs too much memory when it is compiled, such as `\p{L}{1000}`.

## Patterns that match something else

These do not fail, so look for them in your patterns:

| Pattern                    | In `RE2`                                                    | To get what `RegExp` does    |
| -------------------------- | ----------------------------------------------------------- | ---------------------------- |
| `\s`, `\S`                 | Only space, `\t`, `\n`, `\f`, and `\r`                      | `[\s\v\p{Z}\uFEFF]` for `\s` |
| `.` without the `s` flag   | Everything but `\n`                                         | `[^\n\r\u2028\u2029]`        |
| `^` and `$` with `m`       | Only `\n` ends a line                                       | `\r?$` for lines with `\r\n` |
| `\P{Ll}` with the `i` flag | Does not match `a`                                          | Leave out the `i` flag there |
| A group in a repetition    | Keeps its last match, like the `a` in `(?:(a)\|b)*` on `ab` | Do not rely on it            |

Some escapes have a meaning only in RE2. `RegExp` rejects most of them with the `u` flag:

| Pattern                 | Meaning in `RE2`                                  |
| ----------------------- | ------------------------------------------------- |
| `\A`, `\z`              | The start and the end of the text, even with `m`  |
| `\Q...\E`               | The text between them, without special characters |
| `\a`                    | The character U+0007                              |
| `\pL`, `\p{Greek}`      | `\p{L}`, `\p{Script=Greek}`                       |
| `[[:alpha:]]`           | ASCII letters. There are more such classes        |
| `(?i)`, `(?P<name>...)` | Flags for the rest of a group, and a named group  |

RE2 has a [full list of its syntax](https://github.com/google/re2/wiki/Syntax). `RE2` translates the
syntax of `RegExp` that RE2 lacks, for example `\u{1F600}`, `\cJ`, `(?<name>...)`, and
`\p{Script_Extensions=Greek}`.

## Flags

- The `u` flag is always on. So `.` matches a whole emoji, not half of it, `flags` always has a `u`,
  and the `i` flag knows all of Unicode: `s` matches `ſ`.
- `RE2` ignores unknown flags, also `v`, where `RegExp` throws. `RE2.Set` throws too.

## Text

RE2 works with UTF-8, which has no lone surrogates. In a string that has them, `RE2` replaces each
with U+FFFD, also in its results. Such strings are not valid Unicode and are rare: `isWellFormed()`
finds them.

## Time to find all matches

RE2 searches for one match in linear time. `replace()`, `split()`, `matchAll()`, and other calls or
loops that find all matches start a search after each match. Some patterns make each of these searches
read the rest of the text, so twice the text takes four times as long:

```js
// looks for a later character that is not a letter, before it takes a single letter
'A'.repeat(100_000).replace(new RE2('.*[^A-Z]|[A-Z]', 'g'), ''); // takes about 5 seconds
```

`RegExp` takes as long for this pattern. Limit the length of untrusted text if a pattern can match
something short, but has an alternative or an optional part that can read far ahead.

## Objects

- `re instanceof RegExp` and `util.types.isRegExp(re)` are `false`. Code that checks for a `RegExp`
  this way treats an `RE2` object as something else. `structuredClone()` and `postMessage()` make an
  empty object from it, so send `source` and `flags`.
- The pattern must be a string, a `RegExp`, an `RE2`, or binary data. `new RE2()` and `new RE2(12)`
  throw a `TypeError`.
- `new RE2(/a/g, undefined)` has no flags but `u`. `RegExp` keeps those of the pattern.
- `lastIndex` is always a whole number from 0 up. Other numbers get rounded down or become 0, and
  values that are not numbers are ignored.
- `lastIndex` is a property of the prototype, so `Object.keys()` and `console.log()` do not show it.
- The methods do not call an `exec()` that a subclass overrides.
- `RegExp.escape()`, `compile()`, and `RegExp.$1` have no counterpart. Where Node.js has
  `RegExp.escape()`, you can use it for the text in a pattern of `RE2`.
