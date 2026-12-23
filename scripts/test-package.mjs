// Installs `re2-napi` under the name `re2` in an empty project, like a user does, but from the
// packages in a directory. Then it runs the tests with it.
//
// Run: node scripts/test-package.mjs [directory]

import {spawn} from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import {startRegistry} from './local-registry.mjs';

const root = fileURLToPath(new URL('..', import.meta.url));
const registry = await startRegistry(
  path.resolve(process.argv[2] ?? 'packages')
);
const project = fs.mkdtempSync(path.join(os.tmpdir(), 're2-napi-'));

const run = command =>
  new Promise((resolve, reject) => {
    spawn(command, {cwd: project, stdio: 'inherit', shell: true})
      .on('error', reject)
      .on('exit', code =>
        code === 0 ? resolve() : reject(new Error(`${command}: exit ${code}`))
      );
  });

try {
  const {devDependencies} = JSON.parse(
    fs.readFileSync(path.join(root, 'package.json'), 'utf8')
  );
  fs.writeFileSync(
    path.join(project, 'package.json'),
    JSON.stringify({
      private: true,
      dependencies: {re2: 'npm:re2-napi'},
      devDependencies: {'tape-six': devDependencies['tape-six']},
      tape6: {tests: ['/tests/test-*.mjs']}
    })
  );
  // the tests import ../re2.js, so they get one that loads the installed package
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

  await run(
    `npm install --ignore-scripts --no-audit --no-fund --registry=${registry.url} --cache=.npm-cache`
  );
  const binaries = fs.readdirSync(
    path.join(project, 'node_modules', '@re2-napi')
  );
  console.log(
    `Installed ${binaries.join(', ')} of ${registry.names.length - 1}`
  );
  if (binaries.length !== 1) throw new Error('Need exactly one binary');
  await run('npx tape6 --flags FO');
} finally {
  registry.close();
  fs.rmSync(project, {recursive: true, force: true, maxRetries: 5});
}
