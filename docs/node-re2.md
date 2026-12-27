# Moving from node-re2

This package is a drop-in replacement for [node-re2](https://github.com/uhop/node-re2) 1.28.0, and
passes its tests: replace `re2` with `re2-napi` in your imports.

Unlike node-re2, one binary works in all versions of Node.js from 22.14 on, and in Bun. node-re2 does
not work in Bun at all: with Bun 1.5.0 on Linux it fails to load.

## Dependencies that use `re2`

Only if one of your dependencies loads `re2` itself, and you want it to use this package, add an
override to the `package.json` of your project, and run `npm install`:

```json
{
    "overrides": {
        "re2": "npm:re2-napi@^0.5.0"
    }
}
```

If `re2` is an optional peer dependency there, npm does not install it on its own. Then add the
override, and also run `npm install re2@npm:re2-napi@^0.5.0`.

## Differences

In most of these, this package does what `RegExp` does:

- `source`, `flags`, and the other properties are accessors of the prototype, as in `RegExp`, and so
  is `lastIndex`. In node-re2 each object has its own. You can see that only with
  `Object.keys()`, `hasOwnProperty()`, and when you assign to a read-only property in strict mode,
  which throws here.
- `[\b]` is a backspace, and a number can be the pattern. In node-re2 1.28.0 both throw.
- `RE2.escape()`, which node-re2 does not have.
- `console.log()` shows an object as its pattern, like `/a+/gu`.
- The names in the `groups` argument of a replacer function are in the order of the pattern, not
  of the alphabet.
- `$<$1>` in a replacement replaces `$1` if the pattern has no named groups, like `RegExp`.
  node-re2 leaves `$1` as it is.
- A `lastIndex` of 2³¹ or more stays large. In node-re2 it becomes 0, so there `matchAll()` can
  repeat a match forever in a buffer of more than 2 GiB.
- `matchAll()` copies the object and its `lastIndex` when you call it, like `RegExp`. node-re2 does
  that when the loop starts, so using the object in between changes the matches.
