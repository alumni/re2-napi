// Copies of an object, which share its compiled pattern. matchAll() makes one for each call.

import type { Cases } from './compare.ts';
import { RE2 } from 're2-napi';

const text = 'ab 12';

const simple = new RE2('\\d+', 'g');
const large = new RE2('\\p{L}+', 'g');
const named = new RE2('(?<number>\\d+)', 'g');

const repeat = (fn: () => unknown) => (n: number) => {
    let out;
    for (let i = 0; i < n; ++i) {
        out = fn();
    }
    return out;
};

export default {
    'new RE2(re)': repeat(() => new RE2(simple)),
    'new RE2(re) large class': repeat(() => new RE2(large)),
    'matchAll()': repeat(() => [...text.matchAll(simple)]),
    'matchAll() large class': repeat(() => [...text.matchAll(large)]),
    'matchAll() named group': repeat(() => [...text.matchAll(named)]),
} satisfies Cases;
