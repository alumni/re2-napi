// Installs the npm package under the name `re2` in an empty project, without install scripts, and
// runs the tests with it.
//
// Run: node scripts/test-package.mjs <directory with one .tgz file>

import {execSync} from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import {fileURLToPath} from 'node:url';

const root = fileURLToPath(new URL('..', import.meta.url));
const directory = path.resolve(process.argv[2] ?? '.');
const [name, ...others] = fs
  .readdirSync(directory)
  .filter(name => name.endsWith('.tgz'));
if (!name || others.length) {
  console.error(`Need exactly one .tgz file in ${directory}`);
  process.exit(1);
}

const project = fs.mkdtempSync(path.join(os.tmpdir(), 're2-napi-'));
try {
  const {devDependencies} = JSON.parse(
    fs.readFileSync(path.join(root, 'package.json'), 'utf8')
  );
  // the tests import ../re2.js, so they get one that loads the installed package
  fs.writeFileSync(
    path.join(project, 'package.json'),
    JSON.stringify({
      private: true,
      dependencies: {re2: `file:${path.join(directory, name)}`},
      devDependencies: {'tape-six': devDependencies['tape-six']},
      tape6: {tests: ['/tests/test-*.mjs']}
    })
  );
  fs.writeFileSync(
    path.join(project, 're2.js'),
    `const RE2 = require('re2');\nmodule.exports = RE2;\nmodule.exports.RE2 = RE2;\n`
  );
  fs.cpSync(path.join(root, 'tests'), path.join(project, 'tests'), {
    recursive: true,
    filter: source => !source.includes('multi-env')
  });
  // it tests the files of the repository
  fs.rmSync(path.join(project, 'tests', 'test-napi.mjs'));

  const run = command =>
    execSync(command, {cwd: project, stdio: 'inherit', env: process.env});
  run('npm install --ignore-scripts --no-audit --no-fund');
  const installed = path.join(project, 'node_modules', 're2');
  if (fs.existsSync(path.join(installed, 'build'))) {
    throw new Error('The package contains a local build');
  }
  run('npx tape6 --flags FO');
} finally {
  fs.rmSync(project, {recursive: true, force: true, maxRetries: 5});
}
