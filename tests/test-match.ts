import t from 'node:assert/strict';
import { Buffer } from 'node:buffer';
import test from 'node:test';
import { RE2 } from 're2-napi';

// tests

// These tests are copied from MDN:
// https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/String/match

test('test match', () => {
    const str = 'For more information, see Chapter 3.4.5.1';

    const re = new RE2(/(chapter \d+(\.\d)*)/i);
    const result = re.match(str);

    t.equal(result!.input, str);
    t.equal(result!.index, 26);
    t.equal(result!.length, 3);
    t.equal(result![0], 'Chapter 3.4.5.1');
    t.equal(result![1], 'Chapter 3.4.5.1');
    t.equal(result![2], '.1');
});

test('test_matchGlobal', () => {
    const re = new RE2(/[A-E]/gi);
    const result = re.match(
        'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz',
    );

    t.deepEqual(result, ['A', 'B', 'C', 'D', 'E', 'a', 'b', 'c', 'd', 'e']);
});

test('test match fail', () => {
    const re = new RE2('(a+)?(b+)?');
    let result = re.match('aaabb');

    t.equal(result![1], 'aaa');
    t.equal(result![2], 'bb');

    result = re.match('aaacbb');

    t.equal(result![1], 'aaa');
    t.equal(result![2], undefined);
});

test('test match invalid', () => {
    const re = RE2('');

    try {
        re.match({
            toString() {
                throw 'corner';
            },
        } as any);
        t.fail(); // shouldn't be here
    } catch (e) {
        t.equal(e, 'corner');
    }
});

// Unicode tests

test('test match unicode', () => {
    const str = 'Это ГЛАВА 3.4.5.1';

    const re = new RE2(/(глава \d+(\.\d)*)/i);
    const result = re.match(str);

    t.equal(result!.input, str);
    t.equal(result!.index, 4);
    t.equal(result!.length, 3);
    t.equal(result![0], 'ГЛАВА 3.4.5.1');
    t.equal(result![1], 'ГЛАВА 3.4.5.1');
    t.equal(result![2], '.1');
});

// Buffer tests

test('test match buffer', () => {
    const buf = Buffer.from('Это ГЛАВА 3.4.5.1');

    const re = new RE2(/(глава \d+(\.\d)*)/i);
    const result: any = re.match(buf);

    t.ok(result!.input instanceof Buffer);
    t.equal(result!.length, 3);
    t.ok(result![0] instanceof Buffer);
    t.ok(result![1] instanceof Buffer);
    t.ok(result![2] instanceof Buffer);

    t.equal(result!.input, buf);
    t.equal(result!.index, 7);
    t.equal(result!.input.toString('utf8', result!.index), 'ГЛАВА 3.4.5.1');
    t.equal(result![0].toString(), 'ГЛАВА 3.4.5.1');
    t.equal(result![1].toString(), 'ГЛАВА 3.4.5.1');
    t.equal(result![2].toString(), '.1');
});

// Sticky tests

test('test match sticky', () => {
    const re = new RE2('\\s+', 'y');

    t.equal(re.match('Hello world, how are you?'), null);

    re.lastIndex = 5;

    const result = re.match('Hello world, how are you?');

    t.deepEqual(Array.from(result!), [' ']);
    t.equal(result!.index, 5);
    t.equal(re.lastIndex, 6);

    const re2 = new RE2('\\s+', 'gy');

    t.equal(re2.match('Hello world, how are you?'), null);

    re2.lastIndex = 5;

    t.equal(re2.match('Hello world, how are you?'), null);

    const re3 = new RE2(/[A-E]/giy);
    const result3 = re3.match(
        'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz',
    );

    t.deepEqual(result3, ['A', 'B', 'C', 'D', 'E']);
});

// empty-match global tests (GHSA-6hxr-mr5r-9836)

test('test match global empty match terminates', () => {
    // A zero-width match must advance the cursor, otherwise the global loop
    // spins forever growing native memory. Results must match the built-in engine.
    for (const [pattern, subject] of [
        ['a*', 'x'],
        ['a*', 'xxxx'],
        ['a*', ''],
        ['b?', 'bbb'],
        ['x{0,3}', 'xxxxx'],
        ['(a)|', 'aaa'],
        ['(?:)', 'abc'],
        ['c*d*', 'cccddd'],
    ] as const) {
        t.deepEqual(
            Array.from(subject.match(new RE2(pattern, 'g')) || []),
            subject.match(new RegExp(pattern, 'g')) || [],
            `${pattern} on "${subject}"`,
        );
    }

    // sticky + global, and a non-ASCII subject (must advance whole code points)
    t.deepEqual(
        Array.from('xxx'.match(new RE2('a*', 'gy'))!),
        'xxx'.match(/a*/gy),
    );
    t.deepEqual(
        Array.from('héllo'.match(new RE2('x*', 'g'))!),
        'héllo'.match(/x*/g),
    );
});

// hasIndices tests

test('test match has indices', () => {
    const re = new RE2('(aa)(?<b>b)?(?<c>ccc)', 'd'),
        str1 = '1aabccc2',
        str2 = '1aaccc2';

    t.deepEqual(str1.match(re), re.exec(str1));
    t.deepEqual(str2.match(re), re.exec(str2));
});

test('test match has indices after a sticky start', () => {
    for (const [text, start] of [
        ['xxab', 2],
        ['éé😀ab', 4],
        ['ab', 0],
    ] as const) {
        const re = new RE2('a(b)', 'yd'),
            native = /a(b)/duy;
        re.lastIndex = native.lastIndex = start;
        const result = text.match(re),
            expected = text.match(native);
        t.equal(result!.index, expected!.index, text);
        t.deepEqual([...result!.indices!], [...expected!.indices!], text);
    }

    for (const text of ['xxab', 'éé<ab']) {
        const re = new RE2('a(b)', 'yd'),
            buffer = Buffer.from(text),
            start = buffer.indexOf('a');
        re.lastIndex = start;
        const result: any = re.match(buffer);
        re.lastIndex = start;
        const expected = re.exec(buffer);
        t.equal(result!.index, expected!.index, text);
        t.deepEqual([...result!.indices], [...expected!.indices!], text);
    }
});

test('test match has indices global', () => {
    const re = new RE2('(?<zzz>a)', 'dg'),
        result = 'abca'.match(re);

    t.deepEqual(result, ['a', 'a']);
    t.ok(!('indices' in result!));
    t.ok(!('groups' in result!));
});

test('test match lastIndex', () => {
    const re = new RE2(/./g),
        pattern = 'Я123';

    re.lastIndex = 2;
    const result1 = pattern.match(re);
    t.deepEqual(result1, ['Я', '1', '2', '3']);
    t.equal(re.lastIndex, 0);

    const re2 = RE2(re);
    re2.lastIndex = 2;
    const result2: any = re2.match(Buffer.from(pattern));
    t.deepEqual(result2!.map(String), ['Я', '1', '2', '3']);
    t.equal(re2.lastIndex, 0);
});
