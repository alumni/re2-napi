import t from 'node:assert/strict';
import { Buffer } from 'node:buffer';
import test from 'node:test';
import type RE2Object from 're2-napi';
import { RE2 } from 're2-napi';

const toBytes = (str: string) => new TextEncoder().encode(str);

const fromMatches = (
    pattern: string,
    flags: string,
    input: string | Uint8Array,
    groups: number,
) => {
    const result = [];
    for (const match of new RE2(pattern, flags + 'd').matchAll(
        input as string,
    )) {
        for (let i = 0; i <= groups; ++i) {
            result.push(...(match.indices![i] ?? [-1, -1]));
        }
    }
    return result;
};

test('test offsets layout', () => {
    const re = new RE2('b(\\d)', 'g');

    t.ok(re.offsets('a b1 b2') instanceof Int32Array);
    t.deepEqual([...re.offsets('a b1 b2')], [2, 4, 5, 7]);
    t.deepEqual(
        [...re.offsets('a b1 b2', { groups: 1 })],
        [2, 4, 3, 4, 5, 7, 6, 7],
    );
    t.equal(re.offsets('none').length, 0);
});

test('test offsets keeps the step it was asked for', () => {
    const re = new RE2('(a)|(b)', 'g');

    t.deepEqual(
        [...re.offsets('ab', { groups: 3 })],
        [0, 1, 0, 1, -1, -1, -1, -1, 1, 2, -1, -1, 1, 2, -1, -1],
    );
    t.deepEqual(
        [...new RE2('(x*)a').offsets('a', { groups: 1 })],
        [0, 1, 0, 0],
        'an empty group differs from a missing one',
    );
});

test('test offsets agrees with matchAll', () => {
    const patterns = [
        'b*',
        '(é)|(b)',
        '(?:)',
        '(.)(.)?',
        '^b',
        'b$',
        '\\B',
        'я(b*)',
    ];
    const strings = [
        '',
        'b',
        'abба',
        'é😀b😀',
        'b\nb',
        'яbbяb',
        'x'.repeat(2000) + 'éb',
    ];
    for (const pattern of patterns) {
        for (const flags of ['g', 'gm', 'gy', 'gi']) {
            for (const str of strings) {
                for (const input of [str, toBytes(str)]) {
                    t.deepEqual(
                        [
                            ...new RE2(pattern, flags).offsets(input, {
                                groups: 2,
                            }),
                        ],
                        fromMatches(pattern, flags, input, 2),
                        pattern + ' ' + flags,
                    );
                }
            }
        }
    }
});

test('test offsets on binary inputs', () => {
    const bytes = toBytes('__тест матч__');
    const shared = new SharedArrayBuffer(bytes.length);
    new Uint8Array(shared).set(bytes);
    const re = new RE2('матч', 'g');

    for (const input of [bytes, Buffer.from(bytes), bytes.buffer, shared]) {
        t.deepEqual([...re.offsets(input)], [11, 19]);
    }
    t.deepEqual([...re.offsets(new DataView(bytes.buffer, 2))], [9, 17]);
    t.deepEqual([...re.offsets('__тест матч__')], [7, 11]);
});

test('test offsets on cut and invalid bytes', () => {
    for (const bytes of [
        toBytes('a😀').slice(0, 3),
        Uint8Array.of(0x80, 0xff, 0x62),
    ]) {
        t.deepEqual(
            [...new RE2('b*', 'g').offsets(bytes)],
            fromMatches('b*', 'g', bytes, 0),
        );
    }
});

test('test offsets limit', () => {
    const loops = {
        'until empty': (
            re: RE2Object,
            input: string | Uint8Array,
            limit: number,
        ) => {
            const parts = [];
            for (let part; (part = re.offsets(input, { limit })).length;) {
                parts.push(part);
                if (parts.length > 100) {
                    break;
                }
            }
            return parts;
        },
        'until lastIndex is 0': (
            re: RE2Object,
            input: string | Uint8Array,
            limit: number,
        ) => {
            const parts = [];
            do {
                parts.push(re.offsets(input, { limit }));
            } while (re.lastIndex && parts.length <= 100);
            return parts;
        },
    };
    for (const [name, loop] of Object.entries(loops)) {
        for (const pattern of ['b', 'b*', '😀|(?:)', 'none']) {
            for (const input of ['ab😀bbéb', toBytes('ab😀bbéb'), 'bbb', '']) {
                const all = [...new RE2(pattern, 'g').offsets(input)];
                for (const limit of [1, 2, 3, 100]) {
                    const re = new RE2(pattern, 'g');
                    const parts = loop(re, input, limit);
                    t.ok(parts.every((part) => part.length <= 2 * limit));
                    t.deepEqual(
                        parts.flatMap((part) => [...part]),
                        all,
                        [name, pattern, limit].join(' '),
                    );
                    t.equal(re.lastIndex, 0);
                }
            }
        }
    }

    const re = new RE2('b', 'g');
    t.deepEqual([...re.offsets('bab')], [...re.offsets('bab')]);
});

test('test offsets lastIndex', () => {
    const re = new RE2('b', 'g');
    re.lastIndex = 1;
    t.deepEqual([...re.offsets('bab')], [2, 3]);
    t.equal(re.lastIndex, 0);
    re.lastIndex = 10;
    t.equal(re.offsets('bab').length, 0);
    t.equal(re.lastIndex, 0);

    const first = new RE2('b');
    first.lastIndex = 1;
    t.deepEqual([...first.offsets('bab')], [0, 1]);
    t.equal(first.lastIndex, 1);

    const sticky = new RE2('b', 'y');
    t.deepEqual([...sticky.offsets('bbab')], [0, 1]);
    t.equal(sticky.lastIndex, 1);
    t.deepEqual([...sticky.offsets('bbab')], [1, 2]);
    t.equal(sticky.offsets('bbab').length, 0);
    t.equal(sticky.lastIndex, 0);
});

test('test offsets arguments', () => {
    const re = new RE2('\\d', 'g');

    t.deepEqual([...re.offsets(12 as any)], [0, 1, 1, 2]);
    for (const groups of [-1, 1.5, NaN, '1', Infinity]) {
        t.throws(() => re.offsets('1', { groups: groups as any }), RangeError);
    }
    for (const limit of [0, -1, 1.5, NaN, '1']) {
        t.throws(() => re.offsets('1', { limit: limit as any }), RangeError);
    }
    t.throws(() => re.offsets('1', { groups: 0xffffffff }), RangeError);
    t.throws(() => re.offsets(Symbol() as any), TypeError);
    t.throws(() => re.offsets.call({}, '1'), TypeError);
});

test('test groupNames', () => {
    t.deepEqual(new RE2('a').groupNames, ['']);
    t.deepEqual(new RE2('(?<year>\\d+)-(\\d+)-(?<день>\\d+)').groupNames, [
        '',
        'year',
        '',
        'день',
    ]);
});
