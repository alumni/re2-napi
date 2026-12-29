import t from 'node:assert/strict';
import { Buffer } from 'node:buffer';
import test from 'node:test';
import { RE2 } from 're2-napi';

test('test set basics', () => {
    const set = new RE2.Set(['foo', 'bar'], 'im');

    t.ok(set instanceof Object);
    t.equal(typeof set.match, 'function');
    t.equal(set.size, 2);
    t.equal(set.flags, 'imu');
    t.equal(set.anchor, 'unanchored');
    t.ok(Array.isArray(set.sources));
    t.equal(set.sources[0], 'foo');
    t.equal(set.source, 'foo|bar');
    t.equal(set.toString(), '/foo|bar/imu');
});

test('test set matching', () => {
    const set = new RE2.Set(['foo', 'bar'], 'i');

    const result = set.match('xxFOOxxbar');
    t.equal(result.length, 2);
    result.sort((a, b) => a - b);
    t.deepEqual(result, [0, 1]);
    t.equal(set.test('nothing here'), false);
    t.equal(set.match('nothing here').length, 0);
});

test('test set anchors', () => {
    const start = new RE2.Set(['abc'], { anchor: 'start' });
    const both = new RE2.Set(['abc'], { anchor: 'both' });

    t.equal(start.test('zabc'), false);
    t.equal(start.test('abc'), true);
    t.ok(both.test('abc'));
    t.ok(!both.test('abc1'));
});

test('test set iterable', () => {
    function* gen() {
        yield 'cat';
        yield 'dog';
    }

    const set = new RE2.Set(gen());
    t.equal(set.size, 2);
    const result = set.match('hotdog');
    t.equal(result.length, 1);
    t.equal(result[0], 1);
});

test('test set flags override', () => {
    const set = new RE2.Set([/abc/], 'i');
    t.ok(set.test('ABC'));
    t.equal(set.flags, 'iu');
});

test('test set unicode inputs', () => {
    const patterns = ['🙂', '猫', '🍣+', '東京', '\\p{Hiragana}+'];
    const set = new RE2.Set(patterns, 'u');
    const input = 'prefix🙂と猫と🍣🍣を食べる東京ひらがな';

    const result = set.match(input);
    t.equal(result.length, 5);
    t.notEqual(result.indexOf(0), -1);
    t.notEqual(result.indexOf(1), -1);
    t.notEqual(result.indexOf(2), -1);
    t.notEqual(result.indexOf(3), -1);
    t.notEqual(result.indexOf(4), -1);

    const buf = Buffer.from(input);
    const bufResult = set.match(buf);
    t.equal(bufResult.length, 5);
    t.ok(set.test(buf));

    const miss = new RE2.Set(['🚀', '漢字'], 'u');
    t.ok(!miss.test(input));
    t.equal(miss.match(input).length, 0);
});

test('test set empty and duplicates', () => {
    const emptySet = new RE2.Set([]);
    t.equal(emptySet.size, 0);
    t.equal(emptySet.test('anything'), false);

    const dup = new RE2.Set(['foo', 'foo', 'bar']);
    const r = dup.match('foo bar');
    // two foo entries plus bar
    t.equal(r.length, 3);
    r.sort((a, b) => a - b);
    t.deepEqual(r, [0, 1, 2]);
});

test('test set inconsistent flags', () => {
    try {
        new RE2.Set([/abc/i, /abc/m]);
        t.fail();
    } catch (e) {
        t.ok(e instanceof TypeError);
    }
});

test('test set invalid flags char', () => {
    try {
        new RE2.Set(['foo'], 'q');
        t.fail();
    } catch (e) {
        t.ok(e instanceof TypeError);
    }
});

test('test set anchor option with flags', () => {
    const set = new RE2.Set(['^foo', '^bar'], 'i', { anchor: 'both' });
    t.equal(set.anchor, 'both');
    t.equal(set.match('foo').length, 1);
    t.equal(set.match('xfoo').length, 0);
});

test('test set invalid', () => {
    try {
        new RE2.Set([null as any]);
        t.fail();
    } catch (e) {
        t.ok(e instanceof TypeError);
    }
});

test('test set maxMem default', () => {
    const set = new RE2.Set(['foo', 'bar']);
    t.equal(set.maxMem, 8 << 20); // RE2's kDefaultMaxMem is 8 MiB
});

test('test set maxMem accepted and exposed', () => {
    const set = new RE2.Set(['foo', 'bar'], { maxMem: 64 * 1024 * 1024 });
    t.equal(set.maxMem, 64 * 1024 * 1024);
    t.ok(set.test('foo bar'));
});

test('test set maxMem with flags arg', () => {
    const set = new RE2.Set(['foo'], 'i', {
        maxMem: 16 * 1024 * 1024,
        anchor: 'start',
    });
    t.equal(set.maxMem, 16 * 1024 * 1024);
    t.equal(set.anchor, 'start');
});

test('test set maxMem rejects invalid values', () => {
    const bad = [0, -1, 1.5, 'huge', NaN, Infinity, 2 ** 53];
    for (const v of bad) {
        try {
            new RE2.Set(['foo'], { maxMem: v as any });
            t.fail(`accepted ${v}`);
        } catch (e) {
            t.ok(e instanceof TypeError, `rejected ${v}`);
        }
    }
});

test('test set maxMem raises compile ceiling', () => {
    // Random-prefix 8-char tokens — no shared prefix structure for the DFA
    // to factor. At N=14000 the default 8 MiB budget rejects compilation;
    // bumping maxMem to 64 MiB lets it through.
    const alpha = 'abcdefghijklmnopqrstuvwxyz';
    let seed = 0xc0ffee;
    const rand = () => {
        seed = (seed + 0x6d2b79f5) | 0;
        let t = seed;
        t = Math.imul(t ^ (t >>> 15), t | 1);
        t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
        return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
    };
    const N = 14000;
    const patterns = [];
    for (let i = 0; i < N; ++i) {
        let s = '';
        for (let k = 0; k < 8; ++k) {
            s += alpha[(rand() * 26) | 0];
        }
        patterns.push(s);
    }

    let defaultFailed = false;
    try {
        new RE2.Set(patterns);
    } catch {
        defaultFailed = true;
    }
    t.ok(
        defaultFailed,
        'default 8 MiB budget rejects N=14000 random-prefix patterns',
    );

    const bigger = new RE2.Set(patterns, { maxMem: 64 * 1024 * 1024 });
    t.equal(bigger.size, N);
    t.equal(bigger.maxMem, 64 * 1024 * 1024);
    t.ok(bigger.test(patterns[0]!));
});

test('test set without a match returns a new array', () => {
    const set = new RE2.Set(['foo', 'bar'], 'u');
    const first = set.match('nothing');
    const second = set.match('nothing');
    t.ok(Array.isArray(first));
    t.equal(Object.getPrototypeOf(first), Array.prototype);
    t.deepEqual(first, [] as number[]);
    first.push(1);
    t.deepEqual(second, []);
    t.deepEqual(set.match('nothing'), []);
});
