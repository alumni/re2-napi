// All matches of a text: where they are with offsets(), and what they are with matchAll() and with
// a loop over exec().
//
// node-re2 before 1.28.0 has neither offsets() nor a matchAll() method. There, a loop over exec()
// does the same work, which is what a program has to do without them.

import { RE2 } from '../re2.js';

const line = 'GET /users/1234 200 17ms, the quick brown fox jumps over it\n';
const long = line.repeat(2000);
const nonAscii = '€' + long;
const buffer = Buffer.from(long);

const numbers = new RE2('\\d+', 'g');
const groups = new RE2('/(\\w+)/(\\d+)', 'g');

const loop = (re, input, visit) => {
    re.lastIndex = 0;
    for (let match; (match = re.exec(input));) visit(match);
};

// the matches here are ASCII, so their length is the same in characters and in bytes
const offsets = RE2.prototype.offsets
    ? (re, input, options) => re.offsets(input, options)
    : (re, input, { groups = 0 } = {}) => {
          const found = [];
          loop(re, input, (match) => {
              let from = match.index;
              found.push(from, from + match[0].length);
              for (let i = 1; i <= groups; ++i) {
                  from = match.index + match[0].indexOf(match[i]);
                  found.push(from, from + match[i].length);
              }
          });
          return Int32Array.from(found);
      };

const matchAll = RE2.prototype.matchAll
    ? (re, input) => {
          let count = 0;
          for (const match of re.matchAll(input)) count += match.length;
          return count;
      }
    : (re, input) => {
          let count = 0;
          loop(re, input, (match) => (count += match.length));
          return count;
      };

const drain = (re, input) => {
    let count = 0;
    loop(re, input, (match) => (count += match.length));
    return count;
};

const repeat = (fn) => (n) => {
    let out;
    for (let i = 0; i < n; ++i) out = fn();
    return out;
};

export default {
    'offsets() short': repeat(() => offsets(numbers, line)),
    'offsets() long': repeat(() => offsets(numbers, long)),
    'offsets() long non-ASCII': repeat(() => offsets(numbers, nonAscii)),
    'offsets() long Buffer': repeat(() => offsets(numbers, buffer)),
    'offsets() long 2 groups': repeat(() =>
        offsets(groups, long, { groups: 2 }),
    ),
    'exec() loop long': repeat(() => drain(numbers, long)),
    'exec() loop long Buffer': repeat(() => drain(numbers, buffer)),
    'matchAll() long': repeat(() => matchAll(numbers, long)),
    'matchAll() long Buffer': repeat(() => matchAll(numbers, buffer)),
};
