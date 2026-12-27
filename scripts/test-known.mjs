// Runs every test file in a runtime where some tests cannot pass, and fails unless exactly those
// fail.
//
// Run: bun scripts/test-known.mjs bun
//      node scripts/test-known.mjs wasm [project directory]

import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const KNOWN = {
    // These expect the limit of V8 for the length of a string, 2^29 - 24. Strings of Bun can have
    // 2^31 - 1 characters, so there is no RangeError to throw.
    bun: {
        'test-replace.mjs': [
            'test replace amplified template throws RangeError',
            'test replace amplified function result throws RangeError',
            'test replace rejects an amplified result before allocating it',
        ],
    },
    wasm: {
        // the constructor is a JavaScript function there, not native code
        'test-general.mjs': ['general ctr'],
        // the runtime of WebAssembly, emnapi, uses the built-ins that these tests break
        'test-napi.mjs': ['test patched built-ins do not break the helpers'],
        'test-reentry.mjs': [
            'test results ignore setters of Array.prototype',
            'test results ignore a Proxy among the prototypes of arrays',
        ],
        // it limits the memory of the process to less than WebAssembly reserves
        'test-replace.mjs': [
            'test replace rejects an amplified result before allocating it',
        ],
        // each thread has its own copy of the addon, so it warns once for each thread
        'test-unicode-warning.mjs': [
            'test warnOnce warns once per reset across threads: RE2',
            'test warnOnce warns once per reset across threads: RE2.Set',
        ],
    },
};

// These depend on when the garbage collector runs, so they can pass or fail.
const UNSTABLE = {
    // emnapi does not tell V8 how much memory the objects of RE2 use
    wasm: ['test dropped objects that scanned a long text are collected'],
};

// How to run a file, and what the output has for a failed test and for a run that got to the end.
const NODE = {
    args: ['--test-reporter=tap'],
    failure: /^not ok \d+ - (.+)$/gm,
    end: /^# tests [1-9]/m,
};
const BUN = {
    args: ['test'],
    failure: /^\(fail\) (.+?)(?: \[[\d.]+ ?m?s\])?$/gm,
    end: /^Ran [1-9]\d* tests? /m,
};

const runtime = process.argv[2];
const known = KNOWN[runtime];
const unstable = UNSTABLE[runtime] ?? [];
if (!known) {
    console.error(`Use one of: ${Object.keys(KNOWN).join(', ')}`);
    process.exit(1);
}
const runner = runtime === 'bun' ? BUN : NODE;
const root = fileURLToPath(new URL('..', import.meta.url));
const directory = path.join(process.argv[3] ?? root, 'tests');
const env = { ...process.env };
if (runtime === 'wasm' && !process.argv[3]) env.NAPI_RS_FORCE_WASI = '1';

const files = fs
    .readdirSync(directory)
    .filter((name) => /^test-.*\.mjs$/.test(name));

let failed = 0;
let isBroken = false;
for (const name of files) {
    const { status, stdout, stderr } = spawnSync(
        process.execPath,
        [...runner.args, path.join(directory, name)],
        { encoding: 'utf8', maxBuffer: 1 << 28, env },
    );
    const expected = known[name] ?? [];
    const output = stdout + stderr;
    const failures = [
        ...new Set(
            Array.from(output.matchAll(runner.failure), ([, test]) => test),
        ),
    ];
    failed += failures.length;
    if (
        failures.some(
            (test) => !expected.includes(test) && !unstable.includes(test),
        ) ||
        (status !== 0 && !failures.length) ||
        !runner.end.test(output)
    ) {
        isBroken = true;
        console.error(`${name} failed:\n${output}`);
    }
    for (const test of expected) {
        if (failures.includes(test)) continue;
        isBroken = true;
        console.error(`Passes now, remove it from the list: ${test}`);
    }
}
console.log(
    `${files.length} files, ${failed} failed tests, all known: ${!isBroken}`,
);
process.exit(isBroken ? 1 : 0);
