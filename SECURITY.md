# Security policy

## Reporting a vulnerability

Do not report a vulnerability in a public issue, pull request, or discussion. Report it privately:
[Report a vulnerability](https://github.com/alumni/re2-napi/security/advisories/new). Only you and
the maintainers can see such a report. Please do not publish details before there is a fix.

Please include:

- the versions of re2-napi and of Node.js or Bun, and the system
- if you use the native binary or the WebAssembly build
- the pattern, its flags, the call, and the kind of input: a string, a `Buffer`, or something else
- what happens, and code that shows it

## Supported versions

Only the latest version on npm gets security fixes.

## What counts as a vulnerability

This package is made for matching untrusted text with patterns that you trust. These are
vulnerabilities:

- A pattern or a text that makes a call crash the process, read or write memory outside its input,
  or return data that is not in the input.
- A text that makes the time or the memory of a call grow faster than the length of the text and of
  the result, except for the time that RE2 needs to find all matches.
- A package on npm that does not match the source. The "Release" workflow publishes all packages
  with [provenance](https://docs.npmjs.com/generating-provenance-statements), and
  `npm audit signatures` verifies that.

These are not:

- The time to find all matches. RE2 takes linear time for each search, but with
  [some patterns](docs/regexp.md#time-to-find-all-matches) quadratic time for all of them. Limit the
  length of untrusted text for such a pattern.
- The cost of compiling an untrusted pattern. One search takes linear time with any pattern, but a
  long pattern with many Unicode classes can take hundreds of megabytes before RE2 rejects it. Limit
  the length of patterns that you do not trust.
- Failures that need your own code to change built-in prototypes, or to detach or resize the input
  during a call. They are bugs, so please open an
  [issue](https://github.com/alumni/re2-napi/issues).

For a vulnerability in RE2 itself, see [its policy](https://github.com/google/re2/security/policy).
If it affects this package, please report it here too, so that there is a release with the fix.
