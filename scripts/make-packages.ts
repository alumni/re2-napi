// Makes the npm packages in dist/packages from the binaries in dist/native and dist/wasm: one for each system, and `re2-napi`,
// which has them as optional dependencies.
//
// Run: node scripts/make-packages.ts [--allow-missing]

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const allowMissing = process.argv.includes('--allow-missing');
const root = fileURLToPath(new URL('..', import.meta.url));
const inRoot = (...parts: string[]) => path.join(root, ...parts);
const readJson = (file: string) => JSON.parse(fs.readFileSync(file, 'utf8'));
const writeJson = (file: string, data: unknown) =>
    fs.writeFileSync(file, JSON.stringify(data, null, 2) + '\n');

const cli = path.join(
    path.dirname(createRequire(import.meta.url).resolve('@napi-rs/cli')),
    'cli.js',
);
const napi = (...args: string[]) =>
    execFileSync(process.execPath, [cli, ...args], {
        cwd: root,
        stdio: 'inherit',
    });

const WASM = 'wasm32-wasip1';

// the first bytes of the files: ELF, Mach-O of 64 bits, and PE
type Platform = 'linux' | 'darwin' | 'win32';

const MAGIC: Record<Platform, string> = {
    linux: '7f454c46',
    darwin: 'cffaedfe',
    win32: '4d5a',
};
// where the header has the type of the processor, and its value
const MACHINE: Record<
    Platform,
    { at(data: Buffer): number; x64: number; arm64: number }
> = {
    linux: { at: () => 18, x64: 0x3e, arm64: 0xb7 },
    darwin: { at: () => 4, x64: 0x0007, arm64: 0x000c },
    win32: {
        at: (data) => data.readUInt32LE(60) + 4,
        x64: 0x8664,
        arm64: 0xaa64,
    },
};

// what the README of the main package says about the systems
const REQUIREMENTS: Record<string, string> = {
    'linux-gnu': 'Linux with glibc 2.28 or later',
    'linux-musl': 'Linux with musl 1.2 (for example Alpine)',
    darwin: 'macOS 11 or later',
    'win32-msvc': 'Windows',
};

const makeReadme = (name: string, system: string) => {
    const [platform, arch, libc] = system.split('-');
    const requirement =
        REQUIREMENTS[libc ? `${platform}-${libc}` : `${platform}`];
    if (system !== WASM && !requirement) {
        throw new Error(`The README has no requirements for ${system}`);
    }
    const about =
        system === WASM
            ? `The WebAssembly build of [re2-napi](https://www.npmjs.com/package/re2-napi), which is \`RegExp\` for
untrusted text with Google's [RE2](https://github.com/google/re2).

Do not install this package directly. Install \`re2-napi\`: on processors without a native binary, npm
adds this package to it. For other systems that need it, see
[Other systems](https://github.com/alumni/re2-napi#other-systems).

It gives the same results as the native binaries, but it is slower. It needs Node.js 22.14 or later.`
            : `The native binary of [re2-napi](https://www.npmjs.com/package/re2-napi) for ${system}. \`re2-napi\` is
\`RegExp\` for untrusted text with Google's [RE2](https://github.com/google/re2).

Do not install this package directly. Install \`re2-napi\`: npm adds the package for your system to it.

This one needs ${requirement} on ${arch}, and Node.js 22.14 or later, or Bun. It has no install script.`;
    return `# ${name}

${about}

## Source

The "Release" workflow of [alumni/re2-napi](https://github.com/alumni/re2-napi) builds this package
and publishes it with [provenance](https://docs.npmjs.com/generating-provenance-statements). To
verify that for the packages in your project, run \`npm audit signatures\`.

To report a vulnerability, see the
[security policy](https://github.com/alumni/re2-napi/blob/main/SECURITY.md).

## License

BSD 3-Clause. \`THIRD-PARTY-LICENSES.md\` has the licenses of RE2, Abseil, and everything else in the
binary.
`;
};

const findProblem = (file: string, system: string) => {
    if (!fs.existsSync(file)) {
        return 'is missing';
    }
    if (system === WASM) {
        return null;
    }
    const [platform, arch] = system.split('-') as [Platform, 'x64' | 'arm64'];
    const data = fs.readFileSync(file);
    const machine = MACHINE[platform];
    return data.toString('hex', 0, 4).startsWith(MAGIC[platform]) &&
        data.readUInt16LE(machine.at(data)) === machine[arch]
        ? null
        : 'is for another system';
};

// the packages have what this makes from the TypeScript sources
execFileSync(process.execPath, [inRoot('scripts', 'build-ts.ts')], {
    stdio: 'inherit',
});

// `scripts` is only for development too
const {
    devDependencies,
    napi: config,
    scripts: _,
    ...manifest
} = readJson(inRoot('package.json'));
const { name, version } = manifest;
const staging = inRoot('dist', 'npm');
const output = inRoot('dist', 'packages');
for (const directory of [staging, output]) {
    fs.rmSync(directory, { recursive: true, force: true });
}
fs.mkdirSync(output);

napi('create-npm-dirs', '--npm-dir', 'dist/npm');
const systems = fs.readdirSync(staging);
if (systems.length !== config.targets.length) {
    throw new Error('Not every target has a package');
}
const optionalDependencies: Record<string, string> = {};
const pack = (directory: string) =>
    execFileSync('pnpm', ['pack', '--pack-destination', output], {
        cwd: directory,
        stdio: ['ignore', 'ignore', 'inherit'],
        // for Windows, where pnpm can be a .cmd file
        shell: process.platform === 'win32',
    });

let isBroken = false;
for (const system of systems) {
    const isWasm = system === WASM;
    const binary = `${config.binaryName}.${system}.${isWasm ? 'wasm' : 'node'}`;
    const source = inRoot('dist', isWasm ? 'wasm' : 'native', binary);
    const problem = findProblem(source, system);
    console.log(`${problem ? '✗' : '✓'} ${binary} ${problem ?? ''}`);
    if (problem) {
        isBroken ||= !(allowMissing && problem === 'is missing');
        continue;
    }
    const directory = path.join(staging, system);
    const manifestFile = path.join(directory, 'package.json');
    const manifest = readJson(manifestFile);
    // napi-rs can only add a suffix to a name
    manifest.name = `@re2-napi/${system}`;
    // the licenses of the code in the binary require their text next to it
    const notices = ['LICENSE', 'THIRD-PARTY-LICENSES.md'];
    for (const notice of notices) {
        fs.copyFileSync(inRoot(notice), path.join(directory, notice));
    }
    manifest.files.push(...notices);
    if (isWasm) {
        // npm installs it only where there is no native binary for the processor
        manifest.cpu = ['!x64', '!arm64'];
        const loader = ['index.cjs', 'system.cjs'];
        manifest.main = 'index.cjs';
        manifest.files = [...loader, binary, ...notices];
        for (const field of ['browser', 'exports', 'module', 'types', 'type']) {
            delete manifest[field];
        }
        manifest.dependencies = Object.fromEntries(
            ['@emnapi/core', '@emnapi/runtime'].map((dependency) => [
                dependency,
                devDependencies[dependency],
            ]),
        );
        for (const file of loader) {
            fs.copyFileSync(
                inRoot('dist', 'wasm', file),
                path.join(directory, file),
            );
        }
    }
    fs.writeFileSync(
        path.join(directory, 'README.md'),
        makeReadme(manifest.name, system),
    );
    writeJson(manifestFile, manifest);
    fs.copyFileSync(source, path.join(directory, binary));
    optionalDependencies[manifest.name] = version;
    pack(directory);
}
if (isBroken) {
    console.error('The "Release" workflow on GitHub builds all binaries.');
    process.exit(1);
}

const directory = path.join(staging, name);
fs.mkdirSync(directory);
for (const file of ['LICENSE', 'README.md', ...manifest.files]) {
    fs.cpSync(inRoot(file), path.join(directory, file), { recursive: true });
}
writeJson(path.join(directory, 'package.json'), {
    ...manifest,
    optionalDependencies,
});
pack(directory);
console.log(fs.readdirSync(output).join('\n'));
