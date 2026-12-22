// Runs every test file with Bun, and fails unless exactly the known tests fail.
//
// Run: bun scripts/test-bun.mjs

import {spawnSync} from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import {fileURLToPath} from 'node:url';

// These expect the limit of V8 for the length of a string, 2^29 - 24. Strings of Bun can have
// 2^31 - 1 characters, so there is no RangeError to throw.
const KNOWN = new Set([
  'test replace amplified template throws RangeError',
  'test replace amplified function result throws RangeError',
  'test replace rejects an amplified result before allocating it'
]);

const directory = fileURLToPath(new URL('../tests/', import.meta.url));
const files = fs
  .readdirSync(directory)
  .filter(name => /^test-.*\.mjs$/.test(name));

const failed = new Set();
let isBroken = false;
for (const name of files) {
  const {status, stdout, stderr} = spawnSync(
    process.execPath,
    [path.join(directory, name)],
    {encoding: 'utf8', maxBuffer: 1 << 28}
  );
  const failures = [...stdout.matchAll(/^✗ (.+?) {2}\d+ {2}\d+ /gm)];
  for (const [, test] of failures) failed.add(test);
  const isUnexpected =
    failures.some(([, test]) => !KNOWN.has(test)) ||
    (status !== 0 && !failures.length) ||
    !/tests: [1-9]/.test(stdout);
  if (isUnexpected) {
    isBroken = true;
    console.error(`${name} failed:\n${stdout}${stderr}`);
  }
}
for (const test of KNOWN) {
  if (!failed.has(test)) {
    isBroken = true;
    console.error(`Passes now, remove it from the list: ${test}`);
  }
}
console.log(
  `${files.length} files, ${failed.size} failed tests, ${KNOWN.size} known`
);
process.exit(isBroken ? 1 : 0);
