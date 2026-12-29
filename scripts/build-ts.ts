// Compiles the library in ts/ to dist/esm and dist/cjs, and the loader in wasm/ to dist/wasm.
//
// Run: node scripts/build-ts.ts

import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('..', import.meta.url));
const dist = path.join(root, 'dist');
const tsc = path.join(
    path.dirname(
        createRequire(import.meta.url).resolve('typescript/package.json'),
    ),
    'bin',
    'tsc',
);

// dist/wasm can have a binary too, so only these two are emptied
for (const format of ['esm', 'cjs']) {
    fs.rmSync(path.join(dist, format), { recursive: true, force: true });
}

for (const project of [
    'ts/tsconfig.cjs.json',
    'ts/tsconfig.esm.json',
    'wasm/tsconfig.json',
]) {
    const { status, error } = spawnSync(
        process.execPath,
        [tsc, '--project', project],
        { cwd: root, stdio: 'inherit' },
    );
    if (error) {
        throw error;
    }
    if (status !== 0) {
        process.exit(status ?? 1);
    }
}

// the type in the package.json of the root is for the other build
fs.writeFileSync(
    path.join(dist, 'cjs', 'package.json'),
    JSON.stringify({ type: 'commonjs' }) + '\n',
);
