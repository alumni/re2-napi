import t from 'node:assert/strict';
import test from 'node:test';
import { inspect } from 'node:util';
import { RE2 } from 're2-napi';

test('test inspect', () => {
    t.equal(inspect(new RE2('a/b+', 'g')), '/a\\/b+/gu');
    t.equal(inspect({ list: [new RE2('a')] }), '{ list: [ /a/u ] }');
    t.equal(
        inspect(new RE2('a'), { colors: true }),
        inspect(/a/u, { colors: true }),
    );

    // these are not patterns
    t.equal(typeof inspect(RE2.prototype), 'string');
    t.equal(typeof inspect(new Proxy(new RE2('a'), {})), 'string');

    const re = Object.assign(new RE2('a'), { name: 'letter' });
    t.ok(inspect(re).includes("name: 'letter'"));
});
