import t from 'node:assert/strict';
import test from 'node:test';
import { isWasm } from './platform.ts';
import { RE2 } from 're2-napi';

const COUNT = 2000;

const nextTick = () => new Promise((resolve) => setImmediate(resolve));

const countCollected = async (make: (index: number) => object) => {
    let collected = 0;
    const registry = new FinalizationRegistry(() => ++collected);
    for (let i = 0; i < COUNT; ++i) {
        registry.register(make(i), undefined);
        if (i % 100 === 99) {
            await nextTick();
        }
    }
    await nextTick();
    return collected;
};

// tests

const options = {
    skip: isWasm && 'emnapi does not report the memory of RE2 to V8',
};

test(
    'test dropped objects that scanned a long text are collected',
    options,
    async () => {
        const text = Buffer.alloc(100_000, 'b');
        const collected = await countCollected((i) => {
            const re = new RE2('a' + i, 'u');
            re.test(text);
            return re;
        });
        t.ok(collected > COUNT / 2);
    },
);

test(
    'test dropped objects with a large compiled pattern are collected',
    options,
    async () => {
        const collected = await countCollected(() => new RE2('^\\p{L}+$', 'u'));
        t.ok(collected > COUNT / 2);
    },
);

test(
    'test dropped sets that scanned a long text are collected',
    options,
    async () => {
        const text = Buffer.alloc(100_000, 'b');
        const collected = await countCollected((i) => {
            const set = new RE2.Set(['a' + i, 'c'], 'u');
            set.test(text);
            return set;
        });
        t.ok(collected > COUNT / 2);
    },
);

test('test dropped sets of many patterns are collected', options, async () => {
    const filler = 'filler'.repeat(40);
    const patterns = Array.from({ length: 20 }, (_, i) => 'a' + i + filler);
    const collected = await countCollected(() => new RE2.Set(patterns, 'u'));
    t.ok(collected > COUNT / 2);
});

test('test copies share a long pattern', () => {
    // a class of one character: the compiled pattern is small
    const re = new RE2('[' + 'a'.repeat(200_000) + ']', 'gu');
    const before = process.memoryUsage.rss();
    const copies = Array.from({ length: COUNT }, () => new RE2(re));
    const growth = process.memoryUsage.rss() - before;
    t.equal(copies.at(-1)!.source, re.source);
    t.ok(growth < 100 * 1024 * 1024, `grew by ${growth} bytes`);
});
