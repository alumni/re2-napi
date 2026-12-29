// Calls on short inputs, where the binding costs more than the match.

import type { Cases } from './compare.ts';
import { RE2 } from 're2-napi';

const text = 'The quick brown fox jumps over the lazy dog';
const nonAscii = 'Ünïcödé quick text, ждём 😀 fox';
const buffer = Buffer.from(text);

const plain = new RE2('fox', 'u');
const miss = new RE2('cat', 'u');
const sticky = new RE2('\\w+', 'uy');
const groups = new RE2('(\\w+) (fox) (\\w+)', 'u');
const named = new RE2('(?<adjective>\\w+) (?<animal>fox)', 'u');
const indices = new RE2('(\\w+) (fox)', 'du');
const words = new RE2('\\w+', 'gu');
const space = new RE2('\\s+', 'u');

const repeat = (fn: () => unknown) => (n: number) => {
    let out;
    for (let i = 0; i < n; ++i) {
        out = fn();
    }
    return out;
};

// an application rarely matches the same string object twice in a row
const texts = Array.from(
    { length: 1024 },
    (_, i) => `The quick brown fox no. ${i} jumps over the lazy dog`,
);
const each = (fn: (text: string) => unknown) => (n: number) => {
    let out;
    for (let i = 0; i < n; ++i) {
        out = fn(texts[i & 1023]!);
    }
    return out;
};

export default {
    'test() new string': each((text) => plain.test(text)),
    'search() new string': each((text) => text.search(plain)),
    'exec() new string': each((text) => plain.exec(text)),
    'replace() new string': each((text) => text.replace(plain, 'cat')),
    'test()': repeat(() => plain.test(text)),
    'test() miss': repeat(() => miss.test(text)),
    'test() non-ASCII': repeat(() => plain.test(nonAscii)),
    'test() Buffer': repeat(() => plain.test(buffer)),
    'test() sticky': repeat(() => sticky.test(text)),
    'search()': repeat(() => text.search(plain)),
    'exec()': repeat(() => plain.exec(text)),
    'exec() miss': repeat(() => miss.exec(text)),
    'exec() non-ASCII': repeat(() => plain.exec(nonAscii)),
    'exec() Buffer': repeat(() => plain.exec(buffer)),
    'exec() 3 groups': repeat(() => groups.exec(text)),
    'exec() named groups': repeat(() => named.exec(text)),
    'exec() indices': repeat(() => indices.exec(text)),
    'match() global': repeat(() => text.match(words)),
    'replace() string': repeat(() => text.replace(plain, 'cat')),
    'replace() template': repeat(() => text.replace(groups, '$3 $2 $1')),
    'replace() function': repeat(() => text.replace(words, (word) => word)),
    'split()': repeat(() => text.split(space)),
    'new RE2()': repeat(() => new RE2('(\\w+) (fox)', 'u')),
    // reads and writes it
    // oxlint-disable-next-line no-self-assign
    lastIndex: repeat(() => (sticky.lastIndex = sticky.lastIndex)),
    source: repeat(() => plain.source),
} satisfies Cases;
