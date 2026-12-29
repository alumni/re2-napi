// All matches of a text: where they are with offsets(), and what they are with matchAll() and with
// a loop over exec().

import type { Cases } from './compare.ts';
import type RE2Object from 're2-napi';
import { RE2 } from 're2-napi';

const line = 'GET /users/1234 200 17ms, the quick brown fox jumps over it\n';
const long = line.repeat(2000);
const nonAscii = '€' + long;
const buffer = Buffer.from(long);

const numbers = new RE2('\\d+', 'g');
const groups = new RE2('/(\\w+)/(\\d+)', 'g');

type Input = string | Buffer;

const matchAll = (re: RE2Object, input: Input) => {
    let count = 0;
    for (const match of re.matchAll(input as string)) {
        count += match.length;
    }
    return count;
};

const drain = (re: RegExp, input: Input) => {
    let count = 0;
    re.lastIndex = 0;
    for (let match; (match = re.exec(input as string));) {
        count += match.length;
    }
    return count;
};

const repeat = (fn: () => unknown) => (n: number) => {
    let out;
    for (let i = 0; i < n; ++i) {
        out = fn();
    }
    return out;
};

export default {
    'offsets() short': repeat(() => numbers.offsets(line)),
    'offsets() long': repeat(() => numbers.offsets(long)),
    'offsets() long non-ASCII': repeat(() => numbers.offsets(nonAscii)),
    'offsets() long Buffer': repeat(() => numbers.offsets(buffer)),
    'offsets() long 2 groups': repeat(() =>
        groups.offsets(long, { groups: 2 }),
    ),
    'exec() loop long': repeat(() => drain(numbers, long)),
    'exec() loop long Buffer': repeat(() => drain(numbers, buffer)),
    'matchAll() long': repeat(() => matchAll(numbers, long)),
    'matchAll() long Buffer': repeat(() => matchAll(numbers, buffer)),
} satisfies Cases;
