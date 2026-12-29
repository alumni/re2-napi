// Finds the addon: a local build first, then the package with the binary for this system.

import fs from 'node:fs';
import type { Helpers } from './helpers.js';
import type { RE2Constructor } from './types.js';

export interface Addon {
    /** Makes the class once. After that it returns the same one. */
    create(helpers: Helpers): RE2Constructor;
}

const isMusl = () => {
    try {
        return fs.readFileSync('/usr/bin/ldd', 'latin1').includes('musl');
    } catch {
        // no ldd: ask the runtime
    }
    const report = process.report as
        | (NodeJS.ProcessReport & { excludeNetwork?: boolean })
        | undefined;
    if (!report) {
        return false;
    }
    report.excludeNetwork = true; // it can be slow
    const { header } = report.getReport() as {
        header: { glibcVersionRuntime?: string };
    };
    return !header.glibcVersionRuntime;
};

// the names that napi-rs gives to systems
const getSystem = () => {
    const { platform, arch } = process;
    if (platform === 'linux') {
        return `linux-${arch}-${isMusl() ? 'musl' : 'gnu'}`;
    }
    if (platform === 'win32') {
        return `win32-${arch}-msvc`;
    }
    return `${platform}-${arch}`;
};

interface Candidate {
    module: string;
    /** The file that tells if the module is there, if it is not the module itself. */
    binary?: string;
}

// Slower, but it works everywhere. npm installs it only for processors without native binaries.
const WASM: Candidate[] = [
    {
        module: '../wasm/index.cjs',
        binary: '../wasm/re2.wasm32-wasip1.wasm',
    },
    { module: '@re2-napi/wasm32-wasip1' },
];

const isNotFound = (error: unknown) =>
    (error as NodeJS.ErrnoException).code === 'MODULE_NOT_FOUND';

/** `require` must be the one of an entry point: local builds are at paths relative to that. */
export const load = (require: NodeJS.Require): Addon => {
    // Node.js 20 crashes instead of refusing an addon that needs a later version
    if (!(Number(process.versions['napi']) >= 10)) {
        throw new Error(
            `re2-napi needs Node-API 10 (Node.js 22.14 or later), but this is ${process.version}`,
        );
    }

    const system = getSystem();
    const name = `@re2-napi/${system}`;
    const native: Candidate[] = [
        { module: `../native/re2.${system}.node` },
        { module: name },
    ];
    const isWasmForced = !!process.env['NAPI_RS_FORCE_WASI'];

    let cause: unknown;
    for (const { module, binary = module } of isWasmForced
        ? WASM
        : [...native, ...WASM]) {
        try {
            require.resolve(binary);
        } catch (error) {
            if (!isNotFound(error)) {
                throw error;
            }
            cause = error;
            continue;
        }
        return require(module);
    }
    throw new Error(
        `Cannot find ${isWasmForced ? '@re2-napi/wasm32-wasip1' : name}, the binary of re2-napi for this system. If the system is supported, install again with optional dependencies. If not, see "Other systems" in the README: https://github.com/alumni/re2-napi#other-systems`,
        { cause },
    );
};
