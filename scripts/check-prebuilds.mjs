// Fails unless there is a prebuilt binary for every supported system. An npm package without them
// would install, but not load.
//
// Run: node scripts/check-prebuilds.mjs

import fs from 'node:fs';
import {fileURLToPath} from 'node:url';
import {SYSTEMS} from './systems.mjs';

// the first bytes of the files: ELF, Mach-O of 64 bits, and PE
const MAGIC = {linux: '7f454c46', darwin: 'cffaedfe', win32: '4d5a'};
// where the header has the type of the processor, and its value
const MACHINE = {
  linux: {at: () => 18, x64: 0x3e, arm64: 0xb7},
  darwin: {at: () => 4, x64: 0x0007, arm64: 0x000c},
  win32: {at: data => data.readUInt32LE(60) + 4, x64: 0x8664, arm64: 0xaa64}
};

const check = system => {
  const [platform, arch] = system.split('-');
  const file = new URL(`../prebuilds/${system}/re2.node`, import.meta.url);
  if (!fs.existsSync(file)) return 'is missing';
  const data = fs.readFileSync(fileURLToPath(file));
  const machine = MACHINE[platform];
  if (
    !data.toString('hex', 0, 4).startsWith(MAGIC[platform]) ||
    data.readUInt16LE(machine.at(data)) !== machine[arch]
  ) {
    return 'is for another system';
  }
  return null;
};

let isBroken = false;
for (const system of Object.values(SYSTEMS)) {
  const problem = check(system);
  if (problem) isBroken = true;
  console.log(`${problem ? '✗' : '✓'} ${system} ${problem ?? ''}`);
}
if (isBroken) {
  console.error('The "Release" workflow on GitHub makes a complete package.');
  process.exit(1);
}
