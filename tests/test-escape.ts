import t from 'node:assert/strict';
import test from 'node:test';
import { RE2 } from 're2-napi';

test('test escape()', () => {
    t.equal(RE2.escape(''), '');
    t.equal(RE2.escape('a.b'), '\\x61\\.b');
    t.equal(RE2.escape('1a'), '\\x31a');
    t.equal(RE2.escape('_a1'), '_a1');
    t.equal(
        RE2.escape('^$\\.*+?()[]{}|/'),
        '\\^\\$\\\\\\.\\*\\+\\?\\(\\)\\[\\]\\{\\}\\|\\/',
    );
    t.equal(RE2.escape('\t\n\v\f\r'), '\\t\\n\\v\\f\\r');
    t.equal(
        RE2.escape('é -😀\u2028\ufeff\xa0'),
        'é\\x20\\x2d😀\\u2028\\ufeff\\xa0',
    );

    for (const value of [undefined, null, 1, {}, /a/, new String('a')]) {
        t.throws(() => RE2.escape(value as any), TypeError);
    }
});

const characters: string[] = [];
for (let code = 0; code < 0x3100; ++code) {
    characters.push(String.fromCharCode(code));
}
characters.push('\ufeff', '\ufffd', '\uffff', '😀', '\u{10ffff}');

test('test escape() like RegExp', (context) => {
    // newer than the library that TypeScript uses here
    const { escape } = RegExp as { escape?: (text: string) => string };
    if (!escape) {
        context.skip('no RegExp.escape()');
        return;
    }
    const differences = characters.filter(
        (character) =>
            RE2.escape(character) !== escape(character) ||
            RE2.escape('_' + character) !== escape('_' + character),
    );
    t.deepEqual(differences, []);
});

test('test escape() finds the text', () => {
    const finds = (text: string) => {
        const pattern = RE2.escape(text);
        return (
            new RE2(`^${pattern}$`).test(text) &&
            new RE2(`^[${RE2.escape(text)}]+$`).test(text) &&
            // the first character does not become a part of an escape before it
            new RE2(`^\\0${pattern}$`).test('\0' + text)
        );
    };
    t.deepEqual(
        characters.filter((character) => !finds(character)),
        [],
    );
    const all = characters.join('');
    t.ok(new RE2(`^${RE2.escape(all)}$`).test(all));
    t.ok(new RE2(`^${RE2.escape('a\ud800b')}$`).test('a\ud800b'));
});
