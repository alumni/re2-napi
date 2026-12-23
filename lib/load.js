'use strict';

// Finds the addon: a local build first, then the package with the binary for this system.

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

// the names that napi-rs gives to systems
const getSystem = () => {
  const {platform, arch} = process;
  if (platform === 'linux') return `linux-${arch}-${isMusl() ? 'musl' : 'gnu'}`;
  if (platform === 'win32') return `win32-${arch}-msvc`;
  return `${platform}-${arch}`;
};

const load = () => {
  // Node.js 20 crashes instead of refusing an addon that needs a later version
  if (!(process.versions.napi >= 10)) {
    throw new Error(
      `re2-napi needs Node-API 10 (Node.js 22.14 or later), but this is ${process.version}`
    );
  }

  const system = getSystem();
  const local = path.join(__dirname, '..', `re2.${system}.node`);
  if (fs.existsSync(local)) return require(local);

  const name = `@re2-napi/${system}`;
  try {
    return require(name);
  } catch (cause) {
    if (cause.code !== 'MODULE_NOT_FOUND') throw cause;
    throw new Error(
      `Cannot find ${name}, the binary of re2-napi for this system. If the system is supported, install again with optional dependencies. If not, see "Other systems" in the README: https://github.com/alumni/re2-napi#other-systems`,
      {cause}
    );
  }
};

module.exports = load();
