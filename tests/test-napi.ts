// What this addon does in its own way, because Node-API differs from V8.

import t from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { createRequire } from 'node:module';
import test from 'node:test';
import { runInNewContext } from 'node:vm';
import { isWasm } from './platform.ts';
import { RE2 } from 're2-napi';

const re2Path = createRequire(import.meta.url).resolve('re2-napi');

// An object that another addon wrapped. The binary of node-re2 works only in the version of
// Node.js that installed it, and never in Bun.
const makeForeign = () => {
    if (process.versions['bun']) {
        return [];
    }
    try {
        const NodeRE2 = createRequire(import.meta.url)('re2');
        return [new NodeRE2('a', 'u')];
    } catch (error) {
        if ((error as NodeJS.ErrnoException).code === 'ERR_DLOPEN_FAILED') {
            return [];
        }
        throw error;
    }
};

const isIllegal = (fn: () => unknown) => {
    try {
        fn();
    } catch (error) {
        return error instanceof TypeError;
    }
    return false;
};

test('test methods reject other receivers', () => {
    const re = new RE2('a', 'u');
    const set = new RE2.Set(['a'], 'u');
    const receivers = [
        ...makeForeign(),
        undefined,
        null,
        1,
        'a',
        {},
        () => {},
        /a/,
        Buffer.from('a'),
        RE2.prototype,
    ];
    for (const name of [
        'exec',
        'test',
        'match',
        'matchAll',
        'offsets',
        'replace',
        'search',
        'split',
    ]) {
        for (const receiver of [...receivers, set]) {
            t.ok(
                isIllegal(() =>
                    (RE2.prototype as any)[name].call(receiver, 'a', 'b'),
                ),
            );
        }
    }
    for (const name of ['test', 'match', 'toString']) {
        for (const receiver of [...receivers, re]) {
            t.ok(
                isIllegal(() =>
                    (RE2.Set.prototype as any)[name].call(receiver, 'a'),
                ),
            );
        }
    }
});

test('test properties of other receivers are undefined', () => {
    const set = new RE2.Set(['a'], 'u');
    const getter = (object: object, name: string) =>
        Object.getOwnPropertyDescriptor(object, name)!.get;
    for (const receiver of [undefined, null, 1, {}, /a/g, set]) {
        t.equal(getter(RE2.prototype, 'global')!.call(receiver), undefined);
        t.equal(getter(RE2.prototype, 'lastIndex')!.call(receiver), undefined);
        t.equal(getter(RE2.prototype, 'groupNames')!.call(receiver), undefined);
    }
    t.equal(getter(RE2.Set.prototype, 'size')!.call(new RE2('a')), undefined);
    const { set: setLastIndex } = Object.getOwnPropertyDescriptor(
        RE2.prototype,
        'lastIndex',
    )!;
    t.ok(isIllegal(() => setLastIndex!.call(set, 1)));
});

test('test properties are inherited', () => {
    const derived = Object.create(new RE2('a', 'gu'));
    t.equal(derived.source, 'a');
    t.equal(derived.flags, 'gu');
    class Derived extends (RE2 as new (
        pattern: string,
        flags: string,
    ) => RegExp) {}
    const re = new Derived('b', 'u');
    t.ok(re instanceof RE2);
    t.equal(re.source, 'b');
    t.ok(re.test('abc'));
});

test('test calls that alternate between objects', () => {
    const list = Array.from({ length: 50 }, (_, i) => new RE2(`^${i}$`, 'gu'));
    for (let round = 0; round < 3; ++round) {
        for (const [i, re] of list.entries()) {
            re.lastIndex = 0;
            t.ok(re.test(String(i)));
            t.equal(re.source, `^${i}$`);
        }
    }
});

test('test a RegExp from another realm', () => {
    const re = new RE2(runInNewContext('/a.c/gis'));
    t.equal(re.source, 'a.c');
    t.equal(re.flags, 'gisu');
    t.ok(new RE2.Set([runInNewContext('/a/iu')]).test('A'));
});

test('test more groups than fit in one call', () => {
    for (const count of [7, 8, 9, 85, 86, 255, 256, 257, 600]) {
        const text = 'a'.repeat(count);
        const native = new RegExp('(a)'.repeat(count) + '(b)?', 'du').exec(
            text,
        );
        const actual = new RE2('(a)'.repeat(count) + '(b)?', 'du').exec(text);
        t.deepEqual([...actual!], [...native!]);
        t.deepEqual([...actual!.indices!], [...native!.indices!]);
        t.equal(actual!.length, count + 2);
    }
    const named = new RE2('(a)'.repeat(300) + '(?<last>b)', 'u');
    let groups;
    ('a'.repeat(300) + 'b').replace(named, (...args) => {
        groups = args.at(-1);
        return '';
    });
    t.equal(groups!.last, 'b');
});

test('test more items than fit in one call', () => {
    const text = 'a,'.repeat(5000);
    t.deepEqual(text.split(new RE2(',', 'u')), text.split(','));
    t.deepEqual(text.match(new RE2('a', 'gu')), text.match(/a/gu));
});

test(
    'test patched built-ins do not break the helpers',
    { skip: isWasm && 'emnapi uses the built-ins that this breaks' },
    () => {
        const script = `
    const RE2 = require(${JSON.stringify(re2Path)});
    const {stdout} = process; // Node.js needs the original built-ins to make it
    const fail = () => { throw new Error('patched'); };
    for (const name of ['push', 'slice', 'map', 'concat']) {
      Array.prototype[name] = fail;
    }
    Array.isArray = Object.defineProperty = Reflect.apply = fail;
    Array.prototype[Symbol.iterator] = fail;
    Function.prototype.call = Function.prototype.apply = fail;
    Object.defineProperties(RegExp.prototype, {flags: {get: fail}, source: {get: fail}});
    const re = new RE2(/(?<x>b)/du);
    const {index, groups, indices} = re.exec('abc');
    const parts = 'a,b'.split(new RE2(',', 'u'));
    const set = new RE2.Set([/a/u, 'c']).match('ac');
    const [start, end] = re.offsets('abc');
    stdout.write([index, groups.x, indices[0][1], parts.length, set.length, start, end].join());
  `;
        const child = spawnSync(process.execPath, ['-e', script], {
            encoding: 'utf8',
        });
        t.equal(child.stderr, '');
        t.equal(child.stdout, '1,b,2,2,2,1,2');
    },
);

test('test GC releases the strings of the cache', () => {
    const script = `
    const RE2 = require(${JSON.stringify(re2Path)});
    const tick = () => new Promise(resolve => setImmediate(resolve));
    const measure = async () => {
      for (let i = 0; i < 5; ++i) {
        gc();
        await tick();
      }
      const {heapUsed, external} = process.memoryUsage();
      // the memory of WebAssembly is external in some versions of Node.js, and never shrinks
      return heapUsed + (process.env.NAPI_RS_FORCE_WASI ? 0 : external);
    };
    (async () => {
      const re = new RE2('b', 'gu');
      const size = 1 << 24;
      re.test('b'.repeat(100));
      const before = await measure();
      for (let i = 0; i < 3; ++i) re.test('a'.repeat(size) + i);
      const after = await measure();
      // it works again after that
      const text = 'ab'.repeat(5000);
      const count = text.match(re).length;
      process.stdout.write([after - before < size / 2, count].join());
    })();
  `;
    const child = spawnSync(process.execPath, ['--expose-gc', '-e', script], {
        encoding: 'utf8',
    });
    t.equal(child.stderr, '');
    t.equal(child.stdout, 'true,5000');
});

test('test a module that loads twice', () => {
    const require = createRequire(import.meta.url);
    const { load } = require('../dist/cjs/load.js');
    const { helpers } = require('../dist/cjs/helpers.js');
    // the paths of local builds are relative to an entry point
    t.equal(load(createRequire(re2Path)).create(helpers), RE2);
});

test('test offsets() when the package loads twice', () => {
    const script = `
    const path = ${JSON.stringify(re2Path)};
    const RE2 = require(path);
    const directory = require('node:path').dirname(path);
    for (const file of Object.keys(require.cache)) {
      if (file.startsWith(directory)) delete require.cache[file];
    }
    require(path);
    process.stdout.write(new RE2('(a)').offsets('ba', {groups: 1}).join());
  `;
    const child = spawnSync(process.execPath, ['-e', script], {
        encoding: 'utf8',
    });
    t.equal(child.stderr, '');
    t.equal(child.stdout, '1,2,1,2');
});

test('test offsets() reads the options before the input', () => {
    const re = new RE2('b', 'g');
    const bytes = new Uint8Array(new ArrayBuffer(4096)).fill(98);
    const options = {
        get groups() {
            structuredClone(bytes.buffer, { transfer: [bytes.buffer] });
            return 0;
        },
    };
    t.equal(re.offsets(bytes, options).length, 0);
    t.throws(() => re.offsets('b', null as any), TypeError);
    t.deepEqual([...re.offsets('b', { limit: Infinity })], [0, 1]);
});

test('test offsets() with a limit on a long text', () => {
    const text = 'é😀b'.repeat(5000);
    const re = new RE2('b|(?:)', 'g');
    const all = [...re.offsets(text)];
    const parts = [];
    for (let part; (part = re.offsets(text, { limit: 700 })).length;) {
        parts.push(...part);
    }
    t.deepEqual(parts, all);
    t.deepEqual(
        all.filter((_, i) => i % 2 === 0),
        Array.from(text.matchAll(/b|(?:)/gu), ({ index }) => index),
    );
});

test('test lastIndex larger than 2 GiB', () => {
    const re = new RE2('a', 'g');
    for (const index of [2 ** 31 - 1, 2 ** 31, 3 * 2 ** 30]) {
        re.lastIndex = index;
        t.equal(re.lastIndex, index);
        t.equal(re.exec('a'), null);
        t.equal(re.lastIndex, 0);
    }
    re.lastIndex = Infinity;
    t.ok(re.lastIndex > 2 ** 31);
    t.ok(!re.test('a'));
    for (const index of [-1, NaN, -Infinity]) {
        re.lastIndex = 1;
        re.lastIndex = index;
        t.equal(re.lastIndex, 0);
    }
});

test('test lastIndex inside a surrogate pair', () => {
    const text = '\u{1F600}bcb';
    const re = new RE2('b|c', 'gu');
    re.lastIndex = 1;
    const found = [...text.matchAll(re)].map(({ index }) => index);
    t.deepEqual(found, [2, 3, 4]);
    const sticky = new RE2('b', 'uy');
    for (const method of ['test', 'exec', 'match']) {
        sticky.lastIndex = 1;
        t.ok((sticky as any)[method](text));
        t.equal(sticky.lastIndex, 3);
    }
    sticky.lastIndex = 1;
    t.equal(text.replace(sticky, 'x'), '\u{1F600}xcb');
    t.equal(sticky.lastIndex, 3);
});

test('test a group between "$<" and ">" without named groups', () => {
    for (const template of ['$<$1>', '$<[$1]$<x>', '$<$1']) {
        t.equal(
            'xay'.replace(new RE2('(a)', 'u'), template),
            'xay'.replace(/(a)/u, template),
        );
    }
});

test('strings keep a byte order mark', () => {
    for (const length of [1, 12, 13, 14, 40, 5000]) {
        const text = '\ufeff' + 'x'.repeat(length);
        t.equal(new RE2('.+').exec(text)![0], text);
        t.equal(new RE2('y').replace(text, ''), text);
        t.equal(new RE2('.+').exec('\ufeff' + text)![0], '\ufeff' + text);
    }
});

test('malformed UTF-8 in a template becomes replacement characters', () => {
    const decoder = new TextDecoder('utf-8', { ignoreBOM: true });
    for (const bytes of [
        [0xc3],
        [0xe2, 0x82],
        [0xf0, 0x9f, 0x98],
        [0xff],
        [0x80],
    ]) {
        for (const length of [0, 11, 12, 13, 14, 15, 40]) {
            const template = Buffer.from([
                ...Buffer.alloc(length, 120),
                ...bytes,
            ]);
            t.equal(
                new RE2('a').replace('aé', template),
                decoder.decode(template) + 'é',
            );
            t.equal(
                new RE2('a').replace('éa', template),
                'é' + decoder.decode(template),
            );
        }
    }
});
