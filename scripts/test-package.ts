// Installs `re2-napi` in an empty project, like a user does, but from the packages in a directory.
// Then it runs the tests with it, which import both the ESM and the CommonJS build.
//
// With --wasm, it does so as if the processor had no native binary.
//
// Run: node scripts/test-package.ts [--wasm] [directory]

import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import { startRegistry } from './local-registry.ts';

const { values: options, positionals } = parseArgs({
    allowPositionals: true,
    options: { wasm: { type: 'boolean' } },
});
const root = fileURLToPath(new URL('..', import.meta.url));
const registry = await startRegistry(
    path.resolve(positionals[0] ?? path.join(root, 'dist', 'packages')),
);
const project = fs.mkdtempSync(path.join(os.tmpdir(), 're2-napi-'));

const run = (command: string) =>
    new Promise<void>((resolve, reject) => {
        spawn(command, { cwd: project, stdio: 'inherit', shell: true })
            .on('error', reject)
            .on('exit', (code) =>
                code === 0
                    ? resolve()
                    : reject(new Error(`${command}: exit ${code}`)),
            );
    });

try {
    fs.writeFileSync(
        path.join(project, 'package.json'),
        JSON.stringify({
            private: true,
            type: 'module',
            dependencies: { 're2-napi': '*' },
        }),
    );
    fs.cpSync(path.join(root, 'tests'), path.join(project, 'tests'), {
        recursive: true,
        filter: (source) => !source.includes('multi-env'),
    });
    // it tests the files of the repository
    fs.rmSync(path.join(project, 'tests', 'test-napi.ts'));

    await run(
        `npm install --ignore-scripts --no-audit --no-fund --registry=${registry.url} --cache=.npm-cache${options.wasm ? ' --cpu=riscv64' : ''}`,
    );
    const binaries = fs.readdirSync(
        path.join(project, 'node_modules', '@re2-napi'),
    );
    console.log(
        `Installed ${binaries.join(', ')} of ${registry.names.length - 1}`,
    );
    if (binaries.length !== 1) {
        throw new Error('Need exactly one binary');
    }
    if (binaries[0]!.startsWith('wasm') !== !!options.wasm) {
        throw new Error('This is the wrong one');
    }
    if (options.wasm) {
        // process.arch is not writable
        const pretend = path.join(project, 'pretend.cjs');
        fs.writeFileSync(
            pretend,
            "Object.defineProperty(process, 'arch', {value: 'riscv64'});\n",
        );
        process.env['NODE_OPTIONS'] = `--require=${JSON.stringify(pretend)}`;
    }
    await run('node --test "tests/test-*.{ts,cts}"');
} finally {
    registry.close();
    fs.rmSync(project, { recursive: true, force: true, maxRetries: 5 });
}
