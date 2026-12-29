import t from 'node:assert/strict';
import test from 'node:test';
import { RE2 } from 're2-napi';

type Operation = (re: RegExp, str: string) => any;

const operations: Record<string, Operation> = {
    exec: (re, str) => re.exec(str),
    test: (re, str) => re.test(str),
    match: (re, str) => str.match(re),
    search: (re, str) => str.search(re),
    split: (re, str) => str.split(re),
    'replace with a template': (re, str) => str.replace(re, '<$&>'),
    'replace with a function': (re, str) =>
        str.replace(re, (...args: any[]) => '<' + args.at(-2) + '>'),
};

const outcome = (
    re: RegExp,
    operation: Operation,
    str: string,
    lastIndex: number,
) => {
    re.lastIndex = lastIndex;
    const result = operation(re, str);
    return {
        result: Array.isArray(result) ? [...result] : result,
        index: result?.index,
        lastIndex: re.lastIndex,
    };
};

test('test lastIndex inside a surrogate pair: the next character', () => {
    const at = (pattern: string, flags: string, lastIndex: number) => {
        const re = new RE2(pattern, flags);
        re.lastIndex = lastIndex;
        return re;
    };

    for (const [str, index] of [
        ['😀a', 2],
        ['é😀a', 3],
        ['😀'.repeat(1000) + 'a', 2000],
    ] as const) {
        for (const flags of ['dgu', 'duy', 'dguy']) {
            let re = at('(a)', flags, index - 1);
            const result = re.exec(str);
            t.equal(result!.index, index);
            t.deepEqual(
                [...result!.indices!],
                Array(2).fill([index, index + 1]),
            );
            t.equal(re.lastIndex, index + 1);

            re = at('a', flags, index - 1);
            t.ok(re.test(str));
            t.equal(re.lastIndex, index + 1);
        }

        let re = at('a', 'duy', index - 1);
        const result = str.match(re);
        t.equal(result!.index, index);
        t.deepEqual([...result!.indices!], [[index, index + 1]]);
        t.equal(re.lastIndex, index + 1);

        for (const replacement of ['-', () => '-'] as string[]) {
            re = at('a', 'uy', index - 1);
            t.equal(str.replace(re, replacement), str.slice(0, -1) + '-');
            t.equal(re.lastIndex, index + 1);
        }
    }
});

test('test lastIndex: ++ after an empty match ends the loop', () => {
    const re = new RE2('x*', 'gu');
    const found = [];
    for (let match; (match = re.exec('😀xx😀')) && found.length < 9;) {
        found.push([match.index, match[0]]);
        if (!match[0]) {
            ++re.lastIndex;
        }
    }
    t.deepEqual(found, [
        [0, ''],
        [2, 'xx'],
        [4, ''],
        [6, ''],
    ]);
});

for (const [name, operation] of Object.entries(operations)) {
    test('test lastIndex like RegExp: ' + name, () => {
        for (const flags of ['u', 'gu', 'uy', 'guy']) {
            for (const pattern of ['a', '(b)|x', 'none', 'c?']) {
                for (const str of ['abca', 'éaбb', 'a'.repeat(1500)]) {
                    for (const lastIndex of [0, 1, 2, 4, 9, 2000]) {
                        t.deepEqual(
                            outcome(
                                new RE2(pattern, flags),
                                operation,
                                str,
                                lastIndex,
                            ),
                            outcome(
                                new RegExp(pattern, flags),
                                operation,
                                str,
                                lastIndex,
                            ),
                            [pattern, flags, str.length, lastIndex].join(' '),
                        );
                    }
                }
            }
        }
    });
}

test('test loops at two places of a long text', () => {
    // walking from one place to the other each time takes about a minute
    const size = 400_000;
    const text = 'é'.repeat(size);
    const first = new RE2('é', 'g');
    const second = new RE2('é', 'g');
    second.lastIndex = size / 2;
    const start = performance.now();
    for (let i = 0; i < size / 2; ++i) {
        first.test(text);
        second.test(text);
    }
    const time = performance.now() - start;
    t.equal(first.lastIndex, size / 2);
    t.equal(second.lastIndex, size);
    t.ok(time < 10_000, `took ${Math.round(time)} ms`);
});
