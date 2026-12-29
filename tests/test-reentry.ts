import t from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import test from 'node:test';
import { setFlagsFromString } from 'node:v8';
import { runInNewContext } from 'node:vm';
import { isWasm } from './platform.ts';
import { RE2 } from 're2-napi';

setFlagsFromString('--expose-gc');
const gc = runInNewContext('gc');

const SIZE = 100_000;

const bytes = (options?: { maxByteLength: number }) => {
    const buffer = new ArrayBuffer(SIZE, options);
    new Uint8Array(buffer).fill(0x61);
    return buffer;
};

const release = (buffer: ArrayBuffer) => {
    buffer.transfer(0);
    gc();
    return Buffer.alloc(SIZE, 0x53);
};

// tests

test('test a replacer that reuses its RE2 object on another string', () => {
    const run = (Engine: RegExpConstructor) => {
        const re = new Engine('a', 'gu');
        const text = 'a'.repeat(SIZE) + 'é';
        text.replace(re, '');
        const kept = [];
        return text.replace(re, () => {
            if (kept.length < 8) {
                'other'.replace(re, '');
                gc();
                kept.push(Buffer.alloc(SIZE + 2, 0x53));
            }
            return 'b';
        });
    };
    t.ok(run(RE2) === run(RegExp));
});

test('test a replacer that reuses its RE2 object on the same string', () => {
    const run = (Engine: RegExpConstructor) => {
        const re = new Engine('a', 'gu');
        const text = 'a'.repeat(SIZE) + 'é';
        text.replace(re, '');
        const kept = [];
        return text.replace(re, () => {
            if (kept.length < 8) {
                text.search(re);
                gc();
                kept.push(Buffer.alloc(SIZE + 2, 0x53));
            }
            return 'b';
        });
    };
    t.ok(run(RE2) === run(RegExp));
});

test('test a nested replace keeps the type of its subject', () => {
    const re = new RE2('a', 'u');
    t.equal(
        'aa'.replace(re, () => (re.test(Buffer.from('bbbb')), 'b')),
        'ba',
    );
    const result = re.replace(Buffer.from('aa'), () => (re.test('bbbb'), 'b'));
    t.ok(Buffer.isBuffer(result));
    t.equal(result.toString(), 'ba');
});

test('test a replacer that detaches or resizes its subject', () => {
    const re = new RE2('a', 'gu');
    const expected = Buffer.alloc(SIZE, 0x62);

    const detached = bytes();
    // holds the new buffer, so that it stays alive
    // oxlint-disable-next-line no-unused-vars
    let kept: Buffer | undefined;
    t.ok(
        re
            .replace(detached, () => ((kept ||= release(detached)), 'b'))
            .equals(expected),
    );

    const resized = bytes({ maxByteLength: SIZE });
    t.ok(re.replace(resized, () => (resized.resize(0), 'b')).equals(expected));
});

test('test a replacement is converted before the subject is read', () => {
    const re = new RE2('a', 'gu');

    const forObject = bytes({ maxByteLength: SIZE });
    const replacement = { toString: () => (forObject.resize(2), 'b') };
    t.equal(re.replace(forObject, replacement as any).toString(), 'bb');

    const forFlag = bytes({ maxByteLength: SIZE });
    const replacer = () => 'b';
    Object.defineProperty(replacer, 'useBuffers', {
        get: () => (forFlag.resize(2), true),
    });
    t.equal(re.replace(forFlag, replacer).toString(), 'bb');
});

test('test conversions run in the order of RegExp', () => {
    const run = (Engine: RegExpConstructor) => {
        const order: string[] = [];
        const subject: any = { toString: () => (order.push('subject'), 'a') };
        const replacement: any = {
            toString: () => (order.push('replacement'), 'b'),
        };
        const re = new Engine('a', 'u');
        order.push(re[Symbol.replace](subject, replacement));
        re[Symbol.replace](
            subject,
            (...args: any[]) => (order.push(args.at(-1)), 'b'),
        );
        return order;
    };
    t.deepEqual(run(RE2), run(RegExp));
});

test('test an exception from useBuffers reaches the caller', () => {
    const replacer = () => 'b';
    Object.defineProperty(replacer, 'useBuffers', {
        get() {
            throw new RangeError('useBuffers');
        },
    });
    t.throws(() => new RE2('a', 'u').replace('a', replacer), RangeError);
});

test('test a replacer result keeps its NUL characters', () => {
    t.equal(
        'a-b'.replace(new RE2('-', 'u'), () => '\0+\0'),
        'a\0+\0b',
    );
});

test(
    'test results ignore setters of Array.prototype',
    { skip: isWasm && 'emnapi uses the built-ins that this breaks' },
    () => {
        const names = ['0', '1', 'index', 'input', 'groups', 'indices'];
        let calls = 0;
        const set = () => ++calls;
        const collect = () => {
            const subject = () => Buffer.from('ab');
            return [
                new RE2('(?<x>a)(b)', 'du').exec(subject()),
                new RE2('(?<x>a)(b)', 'du').exec('ab'),
                new RE2('(?<x>a)(b)', 'du').match('ab'),
                new RE2('(a)(b)', 'du').match(subject()),
                new RE2('.', 'gu').match(subject()),
                new RE2('', 'u').split(subject()),
                new RE2('', 'u').split('ab'),
                new RE2('x', 'u').split(''),
                new RE2.Set(['a', 'b'], 'u').match('ab'),
                new RE2.Set(['a', 'b'], 'u').sources,
            ];
        };
        const expected = collect();
        let actual;
        for (const name of names) {
            Object.defineProperty(Array.prototype, name, {
                configurable: true,
                set,
            });
        }
        try {
            actual = collect();
        } finally {
            for (const name of names) {
                delete (Array.prototype as any)[name];
            }
        }
        t.equal(calls, 0);
        t.deepEqual(actual, expected);
    },
);

// The traps of a Proxy run JavaScript, which could free the memory of a subject in the middle of
// a call. More than 256 items take several calls of a helper, with reads of the subject between.
test(
    'test results ignore a Proxy among the prototypes of arrays',
    { skip: isWasm && 'emnapi uses the built-ins that this breaks' },
    () => {
        const count = 300;
        const text = 'a'.repeat(count);
        const subject = Buffer.from(text);
        const repeat = (group: (_: unknown, index: number) => string) =>
            Array.from({ length: count }, group).join('');
        const groups = repeat(() => '(a)');
        const namedGroups = repeat((_, index) => `(?<g${index}>a)`);
        const patterns = Array.from(
            { length: count },
            (_, index) => `a|${index}`,
        );

        const collect = () => [
            new RE2('a', 'gu').match(subject),
            new RE2('a', 'gu').match(text),
            new RE2('', 'u').split(subject),
            new RE2('', 'u').split(text),
            new RE2(groups, 'u').exec(subject),
            new RE2(groups, 'du').exec(subject),
            new RE2(namedGroups, 'u').exec(subject),
            new RE2(namedGroups, 'du').exec(text),
            new RE2(namedGroups, 'u').groupNames,
            new RE2('(?<x>a)(a)', 'du').exec(subject),
            new RE2('(?<x>a)(a)', 'u').exec(text),
            new RE2.Set(patterns, 'u').match(text),
            new RE2.Set(patterns, 'u').sources,
        ];
        const expected = collect();
        let actual;
        let calls = 0;
        const counted =
            (run: Function) =>
            (...args: unknown[]) => (++calls, run(...args));
        Object.setPrototypeOf(
            Array.prototype,
            new Proxy(Object.prototype, {
                has: counted(Reflect.has),
                get: counted(Reflect.get),
                set: counted(Reflect.set),
            }),
        );
        try {
            actual = collect();
        } finally {
            Object.setPrototypeOf(Array.prototype, Object.prototype);
        }
        t.equal(calls, 0);
        t.equal((expected[0] as any).length, count);
        t.deepEqual(actual, expected);
    },
);

// a child process, because the warning level is global to the process
const warningProbe = async (path: string) => {
    const { RE2 } = (await import(path)).default;
    const pattern = new ArrayBuffer(100_000);
    new Uint8Array(pattern).fill(0x61);
    let kept: Buffer;
    console.error = () => {
        pattern.transfer(0);
        globalThis.gc!();
        kept = Buffer.alloc(100_000, 0x53);
    };
    RE2.unicodeWarningLevel = 'warn';
    const re = new RE2(new Uint8Array(pattern, 0, 1000));
    const found = [1000, 999].map((size) => re.test('a'.repeat(size)));
    console.log(JSON.stringify([kept!.length, ...found]));
};

test('test a warning handler that detaches a binary pattern', () => {
    const path = JSON.stringify(import.meta.resolve('re2-napi'));
    const child = spawnSync(
        process.execPath,
        ['--expose-gc', '-e', `(${String(warningProbe)})(${path})`],
        { encoding: 'utf8' },
    );
    t.equal(child.status, 0);
    t.equal(child.stdout.trim(), '[100000,true,false]');
});
