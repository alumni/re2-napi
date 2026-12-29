import t from 'node:assert/strict';
import { Buffer } from 'node:buffer';
import test from 'node:test';
import { RE2 } from 're2-napi';

// tests

// These tests are copied from MDN:
// https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/RegExp/test

test('test test from exec', () => {
    let re = new RE2('quick\\s(brown).+?(jumps)', 'i');

    t.equal(re.test('The Quick Brown Fox Jumps Over The Lazy Dog'), true);
    t.equal(re.test('tHE qUICK bROWN fOX jUMPS oVER tHE lAZY dOG'), true);
    t.equal(re.test('the quick brown fox jumps over the lazy dog'), true);
    t.equal(re.test('THE QUICK BROWN FOX JUMPS OVER THE LAZY DOG'), true);
    t.equal(re.test('THE KWIK BROWN FOX JUMPS OVER THE LAZY DOG'), false);

    re = new RE2('ab*', 'g');

    t.ok(re.test('abbcdefabh'));
    t.ok(!re.test('qwerty'));

    re = new RE2('(hello \\S+)');

    t.ok(re.test('This is a hello world!'));
    t.ok(!re.test('This is a Hello world!'));
});

test('test test successive', () => {
    const str = 'abbcdefabh';

    const re = new RE2('ab*', 'g');
    let result = re.test(str);

    t.ok(result);
    t.equal(re.lastIndex, 3);

    result = re.test(str);

    t.ok(result);
    t.equal(re.lastIndex, 9);

    result = re.test(str);

    t.ok(!result);
});

test('test test simple', () => {
    const str = 'abbcdefabh';

    const re1 = new RE2('ab*', 'g');
    t.ok(re1.test(str));

    const re2 = new RE2('ab*');
    t.ok(re2.test(str));

    const re3 = new RE2('abc');
    t.ok(!re3.test(str));
});

test('test test anchored to beginning', () => {
    const re = RE2('^hello', 'g');

    t.ok(re.test('hellohello'));
    t.ok(!re.test('hellohello'));
});

test('test test invalid', () => {
    const re = RE2('');

    try {
        re.test({
            toString() {
                throw 'corner';
            },
        } as any);
        t.fail(); // shouldn't be here
    } catch (e) {
        t.equal(e, 'corner');
    }
});

test('test test anchor 1', () => {
    const re = new RE2('b|^a', 'g');

    let result = re.test('aabc');
    t.ok(result);
    t.equal(re.lastIndex, 1);

    result = re.test('aabc');
    t.ok(result);
    t.equal(re.lastIndex, 3);

    result = re.test('aabc');
    t.ok(!result);
});

test('test test anchor 2', () => {
    const re = new RE2('(?:^a)', 'g');

    let result = re.test('aabc');
    t.ok(result);
    t.equal(re.lastIndex, 1);

    result = re.test('aabc');
    t.ok(!result);
});

// Unicode tests

test('test test unicode', () => {
    let re = new RE2('охотник\\s(желает).+?(где)', 'i');

    t.ok(re.test('Каждый Охотник Желает Знать Где Сидит Фазан'));
    t.ok(re.test('кАЖДЫЙ оХОТНИК жЕЛАЕТ зНАТЬ гДЕ сИДИТ фАЗАН'));
    t.ok(re.test('каждый охотник желает знать где сидит фазан'));
    t.ok(re.test('КАЖДЫЙ ОХОТНИК ЖЕЛАЕТ ЗНАТЬ ГДЕ СИДИТ ФАЗАН'));
    t.ok(!re.test('Кажный Стрелок Хочет Найти Иде Прячется Птица'));

    re = new RE2('аб*', 'g');

    t.ok(re.test('аббвгдеабё'));
    t.ok(!re.test('йцукен'));

    re = new RE2('(привет \\S+)');

    t.ok(re.test('Это просто привет всем.'));
    t.ok(!re.test('Это просто Привет всем.'));
});

test('test test unicode subsequent', () => {
    const str = 'аббвгдеабё';

    const re = new RE2('аб*', 'g');
    let result = re.test(str);

    t.ok(result);
    t.equal(re.lastIndex, 3);

    result = re.test(str);

    t.ok(result);
    t.equal(re.lastIndex, 9);

    result = re.test(str);

    t.ok(!result);
});

// Buffer tests

test('test test buffer', () => {
    let re = new RE2('охотник\\s(желает).+?(где)', 'i');

    t.ok(re.test(Buffer.from('Каждый Охотник Желает Знать Где Сидит Фазан')));
    t.ok(re.test(Buffer.from('кАЖДЫЙ оХОТНИК жЕЛАЕТ зНАТЬ гДЕ сИДИТ фАЗАН')));
    t.ok(re.test(Buffer.from('каждый охотник желает знать где сидит фазан')));
    t.ok(re.test(Buffer.from('КАЖДЫЙ ОХОТНИК ЖЕЛАЕТ ЗНАТЬ ГДЕ СИДИТ ФАЗАН')));
    t.ok(
        !re.test(Buffer.from('Кажный Стрелок Хочет Найти Иде Прячется Птица')),
    );

    re = new RE2('аб*', 'g');

    t.ok(re.test(Buffer.from('аббвгдеабё')));
    t.ok(!re.test(Buffer.from('йцукен')));

    re = new RE2('(привет \\S+)');

    t.ok(re.test(Buffer.from('Это просто привет всем.')));
    t.ok(!re.test(Buffer.from('Это просто Привет всем.')));
});

// Sticky tests

test('test test sticky', () => {
    const re = new RE2('\\s+', 'y');

    t.ok(!re.test('Hello world, how are you?'));

    re.lastIndex = 5;

    t.ok(re.test('Hello world, how are you?'));
    t.equal(re.lastIndex, 6);

    const re2 = new RE2('\\s+', 'gy');

    t.ok(!re2.test('Hello world, how are you?'));

    re2.lastIndex = 5;

    t.ok(re2.test('Hello world, how are you?'));
    t.equal(re2.lastIndex, 6);
});

test('test many objects in any order', () => {
    const count = 50;
    let list = Array.from({ length: count }, (_, i) => new RE2(`^${i}$`, 'u'));
    const isRight = (i: number, j: number) =>
        list[i]!.test(String(j)) === (i === j);
    let errors = 0;
    for (let i = 0; i < count; ++i) {
        for (let j = 0; j < count; ++j) {
            if (!isRight(j, i)) {
                ++errors;
            } // another object for each call
        }
        for (let j = 0; j < count; ++j) {
            if (!isRight(i, j)) {
                ++errors;
            } // the same object again
        }
    }
    t.equal(errors, 0);
    t.throws(() => list[0]!.test.call({}, '0'));
    t.throws(() => list[0]!.test.call(RE2.prototype, '0'));
    t.ok(list[0]!.test('0'));
});
