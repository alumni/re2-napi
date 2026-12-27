// Makes the npm packages from the binaries in artifacts/: one for each system, and `re2-napi`,
// which has them as optional dependencies.
//
// Run: node scripts/make-packages.mjs [--allow-missing]

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const allowMissing = process.argv.includes('--allow-missing');
const root = fileURLToPath(new URL('..', import.meta.url));
const inRoot = (...parts) => path.join(root, ...parts);
const readJson = (file) => JSON.parse(fs.readFileSync(file, 'utf8'));
const writeJson = (file, data) =>
    fs.writeFileSync(file, JSON.stringify(data, null, 2) + '\n');

const cli = path.join(
    path.dirname(createRequire(import.meta.url).resolve('@napi-rs/cli')),
    'cli.js',
);
const napi = (...args) =>
    execFileSync(process.execPath, [cli, ...args], {
        cwd: root,
        stdio: 'inherit',
    });

const WASM = 'wasm32-wasip1';

// the first bytes of the files: ELF, Mach-O of 64 bits, and PE
const MAGIC = { linux: '7f454c46', darwin: 'cffaedfe', win32: '4d5a' };
// where the header has the type of the processor, and its value
const MACHINE = {
    linux: { at: () => 18, x64: 0x3e, arm64: 0xb7 },
    darwin: { at: () => 4, x64: 0x0007, arm64: 0x000c },
    win32: {
        at: (data) => data.readUInt32LE(60) + 4,
        x64: 0x8664,
        arm64: 0xaa64,
    },
};

const findProblem = (file, system) => {
    if (!fs.existsSync(file)) return 'is missing';
    if (system === WASM) return null;
    const [platform, arch] = system.split('-');
    const data = fs.readFileSync(file);
    const machine = MACHINE[platform];
    return data.toString('hex', 0, 4).startsWith(MAGIC[platform]) &&
        data.readUInt16LE(machine.at(data)) === machine[arch]
        ? null
        : 'is for another system';
};

const packageFile = inRoot('package.json');
const original = fs.readFileSync(packageFile);
const { version, napi: config, devDependencies } = readJson(packageFile);
const output = inRoot('packages');
fs.rmSync(output, { recursive: true, force: true });
fs.rmSync(inRoot('npm'), { recursive: true, force: true });
fs.mkdirSync(output);

napi('create-npm-dirs');
const systems = fs.readdirSync(inRoot('npm'));
if (systems.length !== config.targets.length) {
    throw new Error('Not every target has a package');
}
const optionalDependencies = {};
const readmeFilename = 'README.md';
const pack = (directory) =>
    // the shell is for Windows, where pnpm can be a .cmd file
    execFileSync('pnpm', ['pack', '--pack-destination', output], {
        cwd: directory,
        stdio: ['ignore', 'ignore', 'inherit'],
        shell: process.platform === 'win32',
    });

let isBroken = false;
for (const system of systems) {
    const isWasm = system === WASM;
    const name = `${config.binaryName}.${system}.${isWasm ? 'wasm' : 'node'}`;
    const problem = findProblem(inRoot('artifacts', name), system);
    console.log(`${problem ? '✗' : '✓'} ${name} ${problem ?? ''}`);
    if (problem) {
        isBroken ||= !(allowMissing && problem === 'is missing');
        continue;
    }
    const directory = inRoot('npm', system);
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
        manifest.main = 'index.js';
        manifest.files = ['index.js', name, ...notices];
        for (const field of ['browser', 'exports', 'module', 'types', 'type']) {
            delete manifest[field];
        }
        manifest.dependencies = Object.fromEntries(
            ['@emnapi/core', '@emnapi/runtime'].map((dependency) => [
                dependency,
                devDependencies[dependency],
            ]),
        );
        fs.copyFileSync(
            inRoot('wasm', 'index.js'),
            path.join(directory, 'index.js'),
        );
    }
    fs.writeFileSync(
        path.join(directory, readmeFilename),
        `# ${manifest.name}\n\nThe binary of [re2-napi](https://www.npmjs.com/package/re2-napi) for ${system}. Install \`re2-napi\` instead.\n`,
    );
    manifest.readmeFilename = readmeFilename;
    writeJson(manifestFile, manifest);
    fs.copyFileSync(inRoot('artifacts', name), path.join(directory, name));
    optionalDependencies[manifest.name] = version;
    pack(directory);
}
if (isBroken) {
    console.error('The "Release" workflow on GitHub builds all binaries.');
    process.exit(1);
}

try {
    const manifest = {
        ...readJson(packageFile),
        optionalDependencies,
        readmeFilename,
    };
    // only for development
    for (const field of ['devDependencies', 'napi', 'scripts']) {
        delete manifest[field];
    }
    writeJson(packageFile, manifest);
    pack(root);
} finally {
    fs.writeFileSync(packageFile, original);
}
console.log(fs.readdirSync(output).join('\n'));
