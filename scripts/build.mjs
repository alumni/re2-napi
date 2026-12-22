// Builds the addon and puts it where re2.js looks for it.
//
// Run: node scripts/build.mjs [--debug] [--target <triple>]

import {spawnSync} from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import {parseArgs} from 'node:util';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');

const {values: options} = parseArgs({
  options: {debug: {type: 'boolean'}, target: {type: 'string'}}
});

const args = ['build', '--message-format=json-render-diagnostics'];
if (!options.debug) args.push('--release');
if (options.target) args.push('--target', options.target);

const cargo = spawnSync('cargo', args, {
  cwd: root,
  encoding: 'utf8',
  maxBuffer: 1 << 28,
  stdio: ['ignore', 'pipe', 'inherit']
});
if (cargo.error) {
  console.error(
    cargo.error.code === 'ENOENT'
      ? 'Cannot find cargo. Install Rust: https://rustup.rs'
      : cargo.error.message
  );
  process.exit(1);
}
if (cargo.status !== 0) process.exit(cargo.status ?? 1);

// cargo reports the files it made, wherever its target directory is
const library = cargo.stdout
  .split('\n')
  .filter(line => line.startsWith('{'))
  .map(line => JSON.parse(line))
  .filter(
    message =>
      message.reason === 'compiler-artifact' &&
      message.target.name === 're2_napi' &&
      message.target.kind.includes('cdylib')
  )
  .flatMap(message => message.filenames)
  .find(name => /\.(so|dylib|dll)$/.test(name));
if (!library) {
  console.error('Cannot find the library in the output of cargo.');
  process.exit(1);
}

const output = path.join(root, 'build', 'Release', 're2.node');
fs.mkdirSync(path.dirname(output), {recursive: true});
// remove it first: overwriting a library that a process has loaded crashes it
fs.rmSync(output, {force: true});
fs.copyFileSync(library, output);
console.log(`Built ${path.relative(root, output)}`);
