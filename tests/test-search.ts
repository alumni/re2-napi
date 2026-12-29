import t from 'node:assert/strict';
import { Buffer } from 'node:buffer';
import test from 'node:test';
import { RE2 } from 're2-napi';

// tests

test('test search', () => {
    const str = 'Total is 42 units.';

    let re = new RE2(/\d+/i);
    let result = re.search(str);
    t.equal(result, 9);

    re = new RE2('\\b[a-z]+\\b');
    result = re.search(str);
    t.equal(result, 6);

    re = new RE2('\\b\\w+\\b');
    result = re.search(str);
    t.equal(result, 0);

    re = new RE2('z', 'gm');
    result = re.search(str);
    t.equal(result, -1);
});

test('test search invalid', () => {
    const re = RE2('');

    try {
        re.search({
            toString() {
                throw 'corner';
            },
        } as any);
        t.fail(); // shouldn't be here
    } catch (e) {
        t.equal(e, 'corner');
    }
});

test('test search unicode', () => {
    const str = 'Всего 42 штуки.';

    let re = new RE2(/\d+/i);
    let result = re.search(str);
    t.equal(result, 6);

    re = new RE2('\\s[а-я]+');
    result = re.search(str);
    t.equal(result, 8);

    re = new RE2('[а-яА-Я]+');
    result = re.search(str);
    t.equal(result, 0);

    re = new RE2('z', 'gm');
    result = re.search(str);
    t.equal(result, -1);
});

test('test search buffer', () => {
    const buf = Buffer.from('Всего 42 штуки.');

    let re = new RE2(/\d+/i);
    let result = re.search(buf);
    t.equal(result, 11);

    re = new RE2('\\s[а-я]+');
    result = re.search(buf);
    t.equal(result, 13);

    re = new RE2('[а-яА-Я]+');
    result = re.search(buf);
    t.equal(result, 0);

    re = new RE2('z', 'gm');
    result = re.search(buf);
    t.equal(result, -1);
});

test('test search sticky', () => {
    const str = 'Total is 42 units.';

    let re = new RE2(/\d+/y);
    let result = re.search(str);
    t.equal(result, -1);

    re = new RE2('\\b[a-z]+\\b', 'y');
    result = re.search(str);
    t.equal(result, -1);

    re = new RE2('\\b\\w+\\b', 'y');
    result = re.search(str);
    t.equal(result, 0);

    re = new RE2('z', 'gmy');
    result = re.search(str);
    t.equal(result, -1);
});
