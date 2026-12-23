'use strict';

// Finds the addon: a local build first, then the prebuilt binary for this system.

const fs = require('node:fs');
const path = require('node:path');

const isMusl = () => {
  try {
    return fs.readFileSync('/usr/bin/ldd', 'latin1').includes('musl');
  } catch {
    // no ldd: ask the runtime
  }
  const {report} = process;
  if (!report) return false;
  report.excludeNetwork = true; // it can be slow
  return !report.getReport().header.glibcVersionRuntime;
};

const root = path.join(__dirname, '..');

const load = () => {
  // Node.js 20 crashes instead of refusing an addon that needs a later version
  if (!(process.versions.napi >= 10)) {
    throw new Error(
      `re2-napi needs Node-API 10 (Node.js 22.14 or later), but this is ${process.version}`
    );
  }

  const local = path.join(root, 'build', 'Release', 're2.node');
  if (fs.existsSync(local)) return require(local);

  const {platform, arch} = process;
  const libc = platform === 'linux' && isMusl() ? '-musl' : '';
  const system = `${platform}-${arch}${libc}`;
  const prebuilt = path.join(root, 'prebuilds', system, 're2.node');
  if (fs.existsSync(prebuilt)) return require(prebuilt);

  throw new Error(
    `re2-napi has no binary for ${system}. To build it, install Rust and a C++20 compiler, then run: node "${path.join(root, 'scripts', 'build.mjs')}"`
  );
};

module.exports = load();
