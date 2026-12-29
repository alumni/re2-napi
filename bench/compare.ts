// Compares this addon with node-re2, the `re2` package.
//
// Every benchmark in this directory imports `re2-napi`. A child process for
// each engine runs it, and a loader hook gives node-re2 to one of them. The
// children take turns, so both see the same state of the machine.
//
// Run: node bench/compare.ts [--json] [--baseline <path of node-re2>] [name...]

import { type ChildProcess, fork } from 'node:child_process';
import fs from 'node:fs';
import { createRequire, registerHooks } from 'node:module';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { parseArgs } from 'node:util';

/** What a benchmark exports: each function repeats its case `n` times. */
export type Case = (n: number) => unknown;
export type Cases = Record<string, Case>;

const SAMPLES = 11;
const SAMPLE_MS = 8;
// slow cases get fewer samples, but never fewer than this
const MIN_SAMPLES = 5;
const CASE_MS = 400;

const self = fileURLToPath(import.meta.url);
const directory = path.dirname(self);

// other engines, which some benchmarks include for reference
const isReference = (name: string) =>
    /^(RegExp|Linear|subarray\(\) alone)/.test(name);

const loadCases = async (file: string): Promise<Cases> => {
    const { default: exported, params } = await import(
        pathToFileURL(file).href
    );
    if (typeof exported !== 'function') {
        return exported;
    }
    const cases: Cases = {};
    for (const param of params) {
        for (const [name, run] of Object.entries<Case>(exported(param))) {
            cases[`${name} (${param})`] = run;
        }
    }
    return cases;
};

const measure = (run: Case, count: number) => {
    const start = process.hrtime.bigint();
    run(count);
    return Number(process.hrtime.bigint() - start);
};

const child = async (engine: string, file: string, baseline: string) => {
    if (engine === 'node-re2') {
        const url = pathToFileURL(
            createRequire(import.meta.url).resolve(baseline),
        ).href;
        registerHooks({
            resolve: (specifier, context, next) =>
                specifier === 're2-napi'
                    ? { url, shortCircuit: true }
                    : next(specifier, context),
        });
    }
    const cases = await loadCases(file);
    const counts: Record<string, number> = {};
    process.on('message', (name: string) => {
        const run = cases[name]!;
        let count = counts[name];
        if (!count) {
            count = 1;
            while (measure(run, count) < (SAMPLE_MS / 4) * 1e6) {
                count *= 2;
            }
            // warmed up: now calibrate
            const time = measure(run, count) / count;
            count = counts[name] = Math.max(
                1,
                Math.round((SAMPLE_MS * 1e6) / time),
            );
        }
        process.send!(measure(run, count) / count);
    });
    process.send!(Object.keys(cases).filter((name) => !isReference(name)));
};

const median = (values: number[]) => {
    const sorted = [...values].sort((a, b) => a - b);
    return sorted[sorted.length >> 1]!;
};

const formatTime = (ns: number) => {
    if (ns < 1e3) {
        return `${ns.toFixed(0)} ns`;
    }
    if (ns < 1e6) {
        return `${(ns / 1e3).toFixed(2)} µs`;
    }
    return `${(ns / 1e6).toFixed(2)} ms`;
};

const ask = <T>(worker: ChildProcess, message?: string) =>
    new Promise<T>((resolve, reject) => {
        const fail = (code: number | null) =>
            reject(new Error(`A benchmark exited with ${code}`));
        worker.once('exit', fail);
        worker.once('message', (answer) => {
            worker.off('exit', fail);
            resolve(answer as T);
        });
        if (message !== undefined) {
            worker.send(message);
        }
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
        .filter((name) => name.endsWith('.ts') && name !== path.basename(self))
        .filter(
            (name) =>
                !filters.length ||
                filters.some((filter) => name.includes(filter)),
        );

    const report: Record<
        string,
        Record<string, { theirs: number; ours: number }>
    > = {};
    for (const name of files) {
        const workers: ChildProcess[] = [];
        let names: string[] = [];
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
            names = await ask<string[]>(worker);
            workers.push(worker);
        }
        if (!isJson) {
            console.log(`\n${name}`);
            console.log(
                `  ${''.padEnd(30)} ${'node-re2'.padStart(10)} ${'re2-napi'.padStart(10)}   speed`,
            );
        }
        const results: (typeof report)[string] = (report[name] = {});
        for (const key of names) {
            const samples = workers.map((): number[] => []);
            const deadline = performance.now() + CASE_MS;
            for (
                let i = 0;
                i < SAMPLES &&
                (i < MIN_SAMPLES || performance.now() < deadline);
                ++i
            ) {
                for (const [index, worker] of workers.entries()) {
                    samples[index]!.push(await ask<number>(worker, key));
                }
            }
            const [theirs, ours] = samples.map(median) as [number, number];
            results[key] = { theirs, ours };
            if (!isJson) {
                console.log(
                    `  ${key.padEnd(30)} ${formatTime(theirs).padStart(10)} ${formatTime(ours).padStart(10)}   ${(theirs / ours).toFixed(2)}x`,
                );
            }
        }
        for (const worker of workers) {
            worker.kill();
        }
    }
    if (isJson) {
        console.log(JSON.stringify(report, null, 2));
    }
};

if (process.argv[2] === '--child') {
    const [engine, file, baseline] = process.argv.slice(3);
    await child(engine!, file!, baseline!);
} else {
    await parent();
}
