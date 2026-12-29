import t from 'node:assert/strict';
import test from 'node:test';
import { RE2 } from 're2-napi';

// tests

test('test source identity', () => {
    let re = new RE2('a\\cM\\u34\\u1234\\u10abcdz');
    t.equal(re.source, 'a\\cM\\u34\\u1234\\u10abcdz');

    re = new RE2('a\\cM\\u34\\u1234\\u{10abcd}z');
    t.equal(re.source, 'a\\cM\\u34\\u1234\\u{10abcd}z');

    re = new RE2('');
    t.equal(re.source, '(?:)');

    re = new RE2('foo/bar');
    t.equal(re.source, 'foo\\/bar');

    re = new RE2('foo\\/bar');
    t.equal(re.source, 'foo\\/bar');

    re = new RE2('(?<foo>bar)', 'u');
    t.equal(re.source, '(?<foo>bar)');
});

test('test source translation', () => {
    let re = new RE2('a\\cM\\u34\\u1234\\u10abcdz');
    t.equal(re.internalSource, 'a\\x0D\\x{34}\\x{1234}\\x{10ab}cdz');

    re = new RE2('a\\cM\\u34\\u1234\\u{10abcd}z');
    t.equal(re.internalSource, 'a\\x0D\\x{34}\\x{1234}\\x{10abcd}z');

    re = new RE2('');
    t.equal(re.internalSource, '(?:)');

    re = new RE2('foo/bar');
    t.equal(re.internalSource, 'foo\\/bar');

    re = new RE2('foo\\/bar');
    t.equal(re.internalSource, 'foo\\/bar');

    re = new RE2('(?<foo>bar)', 'u');
    t.equal(re.internalSource, '(?P<foo>bar)');

    re = new RE2('foo\\/bar', 'm');
    t.equal(re.internalSource, '(?m)foo\\/bar');

    re = new RE2('\\cM\\cm\\cZ\\cz');
    t.equal(re.internalSource, '\\x0D\\x0D\\x1A\\x1A');
});

test('test source: escaped surrogate pairs', () => {
    const compare = (source: string, internalSource: string) =>
        t.equal(new RE2(source, 'u').internalSource, internalSource);

    compare('\\ud83d\\ude00', '\\x{1F600}');
    compare('\\uD800\\uDC00\\uDBFF\\uDFFF', '\\x{10000}\\x{10FFFF}');
    compare('[\\ud83d\\ude00-\\ud83d\\ude02]', '[\\x{1F600}-\\x{1F602}]');

    // no pair
    compare('\\ud83d', '\\x{d83d}');
    compare('\\ud83da', '\\x{d83d}a');
    compare('\\ud83d\\u0061', '\\x{d83d}\\x{0061}');
    compare('\\ude00\\ud83d', '\\x{de00}\\x{d83d}');
    compare('\\ud83d\\u{de00}', '\\x{d83d}\\x{de00}');
    compare('\\ud83d\\ude0', '\\x{d83d}\\x{de0}');
    compare('\\\\ud83d\\ude00', '\\\\ud83d\\x{de00}');

    t.deepEqual('x😀'.match(new RE2('\\ud83d\\ude00', 'gu')), ['😀']);
    t.ok(new RE2.Set(['\\ud83d\\ude00'], 'u').test('x😀'));
});

test('test source backslashes', () => {
    const compare = (source: string, expected: string) => {
        const s = new RE2(source).source;
        t.equal(s, expected);
    };

    // the needless escapes are what this tests
    /* oxlint-disable no-useless-escape */
    compare('a/b', 'a\\/b');
    compare('a\/b', 'a\\/b');
    compare('a\\/b', 'a\\/b');
    compare('a\\\/b', 'a\\/b');
    compare('a\\\\/b', 'a\\\\\\/b');
    compare('a\\\\\/b', 'a\\\\\\/b');
    /* oxlint-enable no-useless-escape */

    compare('/a/b', '\\/a\\/b');
    compare('\\/a/b', '\\/a\\/b');
    compare('\\/a\\/b', '\\/a\\/b');
    compare('\\/a\\\\/b', '\\/a\\\\\\/b');
});

test('test source: backspace in a class', () => {
    t.equal(new RE2('[\\b]').internalSource, '[\\x08]');
    t.equal(new RE2(/[\b]/).source, '[\\b]');
    t.ok(new RE2('^[\\b]$').test('\b'));
    t.ok(!new RE2('[\\b]').test('b \\'));
    t.equal('a b'.replace(new RE2('\\bb[^\\b]?'), '-'), 'a -');
    t.ok(new RE2.Set(['[\\b]']).test('\b'));
});

test('test source: a bracket at the start of a class', () => {
    // RE2 takes it as a character, and RegExp as the end of the class
    t.deepEqual(']a-'.match(new RE2('[]a]', 'g')), [']', 'a']);
    t.deepEqual(']a-'.match(new RE2('[^]a]', 'g')), ['-']);
    t.deepEqual('é]a'.match(new RE2('[]\\p{ASCII}]+'))!.slice(), [']a']);
});
