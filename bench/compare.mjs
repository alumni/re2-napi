// Compares this addon with node-re2, the `re2` package.
//
// Every benchmark in this directory imports `../re2.js`. A child process for
// each engine runs it, and a loader hook gives node-re2 to one of them. The
// children take turns, so both see the same state of the machine.
//
// Run: node bench/compare.mjs [--json] [--baseline <path of node-re2>] [name...]

import { fork } from 'node:child_process';
import fs from 'node:fs';
import { createRequire, registerHooks } from 'node:module';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { parseArgs } from 'node:util';

const SAMPLES = 11;
const SAMPLE_MS = 8;
// slow cases get fewer samples, but never fewer than this
const MIN_SAMPLES = 5;
const CASE_MS = 400;

const self = fileURLToPath(import.meta.url);
const directory = path.dirname(self);

// other engines, which some benchmarks include for reference
const isReference = (name) => /^(RegExp|Linear|subarray\(\) alone)/.test(name);

const loadCases = async (file) => {
    const { default: exported, params } = await import(
        pathToFileURL(file).href
    );
    if (typeof exported !== 'function') return exported;
    const cases = {};
    for (const param of params) {
        for (const [name, run] of Object.entries(exported(param))) {
            cases[`${name} (${param})`] = run;
        }
    }
    return cases;
};

const measure = (run, count) => {
    const start = process.hrtime.bigint();
    run(count);
    return Number(process.hrtime.bigint() - start);
};

const child = async (engine, file, baseline) => {
    if (engine === 'node-re2') {
        const url = pathToFileURL(
            createRequire(import.meta.url).resolve(baseline),
        ).href;
        registerHooks({
            resolve: (specifier, context, next) =>
                specifier === '../re2.js'
                    ? { url, shortCircuit: true }
                    : next(specifier, context),
        });
    }
    const cases = await loadCases(file);
    const counts = {};
    process.on('message', (name) => {
        const run = cases[name];
        if (!counts[name]) {
            let count = 1;
            while (measure(run, count) < (SAMPLE_MS / 4) * 1e6) count *= 2;
            // warmed up: now calibrate
            const time = measure(run, count) / count;
            counts[name] = Math.max(1, Math.round((SAMPLE_MS * 1e6) / time));
        }
        process.send(measure(run, counts[name]) / counts[name]);
    });
    process.send(Object.keys(cases).filter((name) => !isReference(name)));
};

const median = (values) => {
    const sorted = [...values].sort((a, b) => a - b);
    return sorted[sorted.length >> 1];
};

const formatTime = (ns) => {
    if (ns < 1e3) return `${ns.toFixed(0)} ns`;
    if (ns < 1e6) return `${(ns / 1e3).toFixed(2)} µs`;
    return `${(ns / 1e6).toFixed(2)} ms`;
};

const ask = (worker, message) =>
    new Promise((resolve, reject) => {
        const fail = (code) =>
            reject(new Error(`A benchmark exited with ${code}`));
        worker.once('exit', fail);
        worker.once('message', (answer) => {
            worker.off('exit', fail);
            resolve(answer);
        });
        if (message !== undefined) worker.send(message);
    });

const parent = async () => {
    const { values: options, positionals: filters } = parseArgs({
        allowPositionals: true,
        options: {
            json: { type: 'boolean' },
            baseline: { type: 'string', default: 're2' },
        },
    });
    const isJson = options.json;
    const files = fs
        .readdirSync(directory)
        .filter((name) => name.endsWith('.mjs') && name !== path.basename(self))
        .filter(
            (name) =>
                !filters.length ||
                filters.some((filter) => name.includes(filter)),
        );

    const report = {};
    for (const name of files) {
        const workers = [];
        let names;
        for (const engine of ['node-re2', 're2-napi']) {
            const worker = fork(
                self,
                [
                    '--child',
                    engine,
                    path.join(directory, name),
                    options.baseline,
                ],
                {
                    stdio: ['ignore', 'ignore', 'ignore', 'ipc'],
                },
            );
            names = await ask(worker);
            workers.push(worker);
        }
        if (!isJson) {
            console.log(`\n${name}`);
            console.log(
                `  ${''.padEnd(30)} ${'node-re2'.padStart(10)} ${'re2-napi'.padStart(10)}   speed`,
            );
        }
        report[name] = {};
        for (const key of names) {
            const samples = workers.map(() => []);
            const deadline = performance.now() + CASE_MS;
            for (
                let i = 0;
                i < SAMPLES &&
                (i < MIN_SAMPLES || performance.now() < deadline);
                ++i
            ) {
                for (const [index, worker] of workers.entries()) {
                    samples[index].push(await ask(worker, key));
                }
            }
            const [theirs, ours] = samples.map(median);
            report[name][key] = { theirs, ours };
            if (!isJson) {
                console.log(
                    `  ${key.padEnd(30)} ${formatTime(theirs).padStart(10)} ${formatTime(ours).padStart(10)}   ${(theirs / ours).toFixed(2)}x`,
                );
            }
        }
        for (const worker of workers) worker.kill();
    }
    if (isJson) console.log(JSON.stringify(report, null, 2));
};

if (process.argv[2] === '--child') {
    await child(...process.argv.slice(3));
} else {
    await parent();
}
