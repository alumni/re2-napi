// The package has a CommonJS and an ESM build. Both must give the same class.

import t from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { createRequire } from 'node:module';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import DefaultRE2, { RE2 } from 're2-napi';

const require = createRequire(import.meta.url);

test('the exports are the same class', () => {
    const required: typeof RE2 = require('re2-napi');
    t.equal(DefaultRE2, RE2);
    t.equal(required, RE2);
    t.equal(required.RE2, RE2);
});

test('each format has its own build', () => {
    t.match(fileURLToPath(import.meta.resolve('re2-napi')), /index\.mjs$/);
    t.match(require.resolve('re2-napi'), /index\.cjs$/);
});

const LOADERS = {
    import: "(await import('re2-napi')).default",
    require:
        "process.getBuiltinModule('node:module').createRequire(import.meta.url)('re2-napi')",
};

for (const [first, second] of [
    ['import', 'require'],
    ['require', 'import'],
] as const) {
    test(`${second} after ${first} changes nothing`, () => {
        const script = `
            const First = ${LOADERS[first]};
            const patch = First.prototype.matchAll = First.prototype[Symbol.match] = () => 'patched';
            const before = Object.getOwnPropertyDescriptors(First.prototype);
            const Second = ${LOADERS[second]};
            const after = Object.getOwnPropertyDescriptors(Second.prototype);
            const isSame = Reflect.ownKeys(after).every(
                (key) => after[key].value === before[key]?.value && after[key].get === before[key]?.get,
            );
            process.stdout.write([First === Second, isSame, Second.prototype.matchAll === patch].join());
        `;
        const child = spawnSync(
            process.execPath,
            ['--input-type=module', '-e', script],
            { encoding: 'utf8', cwd: import.meta.dirname },
        );
        t.equal(child.stderr, '');
        t.equal(child.stdout, 'true,true,true');
    });
}
