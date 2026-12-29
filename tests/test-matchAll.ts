import t from 'node:assert/strict';
import { Buffer } from 'node:buffer';
import test from 'node:test';
import type RE2Object from 're2-napi';
import { RE2 } from 're2-napi';

// tests

// These tests are copied from MDN:
// https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/String/matchAll

test('test matchAll', () => {
    const str = 'test1test2';
    const re = new RE2(/t(e)(st(\d?))/g);
    const result = Array.from(str.matchAll(re));

    t.equal(result.length, 2);
    t.equal(result[0]!.input, str);
    t.equal(result[0]!.index, 0);
    t.equal(result[0]!.length, 4);
    t.equal(result[0]![0], 'test1');
    t.equal(result[0]![1], 'e');
    t.equal(result[0]![2], 'st1');
    t.equal(result[0]![3], '1');
    t.equal(result[1]!.input, str);
    t.equal(result[1]!.index, 5);
    t.equal(result[1]!.length, 4);
    t.equal(result[1]![0], 'test2');
    t.equal(result[1]![1], 'e');
    t.equal(result[1]![2], 'st2');
    t.equal(result[1]![3], '2');
});

test('test matchAll iterator', () => {
    const str = 'table football, foosball';
    const re = new RE2('foo[a-z]*', 'g');

    const expected = [
        { start: 6, finish: 14 },
        { start: 16, finish: 24 },
    ];
    let i = 0;
    for (const match of str.matchAll(re)) {
        t.equal(match.index, expected[i]!.start);
        t.equal(match.index + match[0].length, expected[i]!.finish);
        ++i;
    }
});

test('test matchAll non global', () => {
    const re = RE2('b');

    try {
        'abc'.matchAll(re);
        t.fail(); // shouldn't be here
    } catch (e) {
        t.ok(e instanceof TypeError);
    }
});

test('test matchAll lastIndex', () => {
    const re = RE2('[a-c]', 'g');
    re.lastIndex = 1;

    const expected = ['b', 'c'];
    let i = 0;
    for (const match of 'abc'.matchAll(re)) {
        t.equal(re.lastIndex, 1);
        t.equal(match[0], expected[i]);
        ++i;
    }
});

test('test matchAll empty match', () => {
    const str = 'foo';
    // Matches empty strings, but should not cause an infinite loop
    const re = new RE2('(?:)', 'g');
    const result = Array.from(str.matchAll(re));

    t.equal(result.length, str.length + 1);
    for (let i = 0; i < result.length; ++i) {
        t.equal(result[i]![0], '');
    }
});

test('test matchAll empty match steps over surrogate pairs', () => {
    const str = '😀a😀';
    const indices = Array.from(
        str.matchAll(new RE2('b*', 'g')),
        (m) => m.index,
    );
    const expected = Array.from(str.matchAll(/b*/gu), (m) => m.index);

    t.deepEqual(indices, expected);
    t.deepEqual(indices, [0, 2, 3, 5]);
});

test('test matchAll converts a non-string argument to a string', () => {
    const buffer = Buffer.from('a1b😀');
    const result = Array.from(
        new RE2('\\d*', 'g')[Symbol.matchAll](buffer as any),
    );
    const expected = Array.from(
        RegExp.prototype[Symbol.matchAll].call(/\d*/gu, buffer as any),
    );

    t.deepEqual(
        result.map((m) => [m.index, m[0]]),
        expected.map((m) => [m.index, m[0]]),
    );
    for (const m of result) {
        t.equal(typeof m[0], 'string');
        t.equal(m.input, 'a1b😀');
    }
});

// RE2.prototype.matchAll() takes strings and bytes

const toBytes = (str: string) => new TextEncoder().encode(str);

const inputs = (bytes: Uint8Array) => {
    const padded = new Uint8Array(bytes.length + 5);
    padded.set(bytes, 3);
    const shared = new SharedArrayBuffer(bytes.length);
    new Uint8Array(shared).set(bytes);
    return {
        Buffer: Buffer.from(bytes),
        Uint8Array: bytes,
        'offset Uint8Array': padded.subarray(3, 3 + bytes.length),
        DataView: new DataView(padded.buffer, 3, bytes.length),
        ArrayBuffer: bytes.slice().buffer,
        SharedArrayBuffer: shared,
    };
};

test('test matchAll method on strings', () => {
    for (const [pattern, str] of [
        ['t(e)(st(\\d?))', 'test1test2'],
        ['b*', '😀a😀'],
        ['матч', 'тест матч тест'],
    ] as const) {
        const re = new RE2(pattern, 'g');
        t.deepEqual(Array.from(re.matchAll(str)), Array.from(str.matchAll(re)));
    }
    t.equal(Array.from(new RE2('\\d', 'g').matchAll(123 as any)).length, 3);
});

test('test matchAll method on bytes', () => {
    const bytes = toBytes('тест матч1 матч2');
    for (const [name, input] of Object.entries(inputs(bytes))) {
        const re = new RE2('матч(?<digit>\\d)', 'g');
        const result: any[] = Array.from(re.matchAll(input));

        t.deepEqual(
            result.map((m) => m.index),
            [9, 19],
            name,
        );
        t.deepEqual(result.map(String), ['матч1,1', 'матч2,2'], name);
        t.ok(
            result.every((m) => Buffer.isBuffer(m[0]) && Buffer.isBuffer(m[1])),
            name,
        );
        t.equal(String(result[1].groups.digit), '2', name);
        t.ok(
            result.every((m) => m.input === input),
            name,
        );
    }
});

test('test matchAll method on bytes with empty matches', () => {
    const cut = toBytes('a😀').slice(0, 3);
    for (const bytes of [
        toBytes(''),
        toBytes('abc'),
        toBytes('бbя€😀b'),
        cut,
        Uint8Array.of(0x80, 0xff, 0x62),
    ]) {
        for (const [name, input] of Object.entries(inputs(bytes))) {
            const expected = Array.from(
                new RE2('b*', 'g').match(input) as any,
                String,
            );
            const result = Array.from(new RE2('b*', 'g').matchAll(input));
            t.deepEqual(
                result.map((m) => String(m[0])),
                expected,
                name,
            );
        }
    }

    const re = new RE2('b*', 'g');
    const indices = Array.from(re.matchAll(toBytes('😀a😀')), (m) => m.index);
    t.deepEqual(indices, [0, 4, 5, 9]);
});

test('test matchAll method keeps lastIndex', () => {
    const re = new RE2('[a-c]', 'g');
    re.lastIndex = 1;
    t.deepEqual(Array.from(re.matchAll(toBytes('abc')), String), ['b', 'c']);
    t.equal(re.lastIndex, 1);

    const sticky = new RE2('[a-c]', 'gy');
    t.deepEqual(Array.from(sticky.matchAll(toBytes('ab-c')), String), [
        'a',
        'b',
    ]);
});

test('test matchAll copies lastIndex when it is called', () => {
    for (const start of [
        (re: RE2Object) => re.matchAll('aaa'),
        (re: RE2Object) => re.matchAll(toBytes('aaa')),
        (re: RE2Object) => 'aaa'.matchAll(re),
    ]) {
        const re = new RE2('a', 'g');
        const matches = start(re);
        re.exec('aaa');
        re.lastIndex = 2;
        t.deepEqual(
            Array.from<{ index: number }, number>(matches, (m) => m.index),
            [0, 1, 2],
        );
        t.equal(re.lastIndex, 2);
    }
});

test('test matchAll method requires the g flag', () => {
    t.throws(() => new RE2('b').matchAll('abc'), TypeError);
    t.throws(() => new RE2('b', 'y').matchAll(toBytes('abc')), TypeError);
});
