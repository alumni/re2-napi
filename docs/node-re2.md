# Moving from node-re2

This package is a drop-in replacement for [node-re2](https://github.com/uhop/node-re2) 1.27.3, and
passes its tests: replace `re2` with `re2-napi` in your imports.

Unlike node-re2, one binary works in all versions of Node.js from 22.14 on, and in Bun.

## Dependencies that use `re2`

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

## Differences

In most of these, this package does what `RegExp` does:

- `source`, `flags`, and the other properties are accessors of the prototype, as in `RegExp`, and so
  is `lastIndex`. In node-re2 each object has its own. You can see that only with
  `Object.keys()`, `hasOwnProperty()`, and when you assign to a read-only property in strict mode,
  which throws here.
- `[\b]` is a backspace, and a number can be the pattern. In node-re2 both throw.
- `RE2.escape()`, which node-re2 does not have.
- `console.log()` shows an object as its pattern, like `/a+/gu`.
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
