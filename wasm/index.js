'use strict';

// Loads the addon as WebAssembly, for systems without a native binary.

const fs = require('node:fs');
const path = require('node:path');
const {webcrypto} = require('node:crypto');
const {instantiateAddonSync} = require('@emnapi/core');
const {getDefaultContext} = require('@emnapi/runtime');

const memory = new WebAssembly.Memory({initial: 1000, maximum: 65536});
const view = () => new DataView(memory.buffer);

const SUCCESS = 0;
const BAD_FILE = 8;
const NOT_SUPPORTED = 52;

// The system calls that the C++ library needs. RE2 does no input or output, so this is enough,
// and it does not need `node:wasi`, which prints a warning.
const system = {
  random_get: (pointer, size) => {
    const bytes = new Uint8Array(memory.buffer, pointer, size);
    for (let i = 0; i < size; i += 65536) {
      webcrypto.getRandomValues(bytes.subarray(i, i + 65536));
    }
    return SUCCESS;
  },
  clock_time_get: (id, precision, pointer) => {
    const time =
      id === 0
        ? BigInt(Date.now()) * 1000000n
        : BigInt(Math.round(performance.now() * 1e6));
    view().setBigUint64(pointer, time, true);
    return SUCCESS;
  },
  environ_sizes_get: (count, size) => {
    view().setUint32(count, 0, true);
    view().setUint32(size, 0, true);
    return SUCCESS;
  },
  environ_get: () => SUCCESS,
  sched_yield: () => SUCCESS,
  // only the message of a crash gets here
  fd_write: (file, chunks, count, written) => {
    if (file !== 1 && file !== 2) return BAD_FILE;
    let size = 0;
    for (let i = 0; i < count; ++i) {
      const pointer = view().getUint32(chunks + i * 8, true);
      const length = view().getUint32(chunks + i * 8 + 4, true);
      fs.writeSync(file, new Uint8Array(memory.buffer, pointer, length));
      size += length;
    }
    view().setUint32(written, size, true);
    return SUCCESS;
  },
  proc_exit: code => {
    throw new Error(`re2-napi: WebAssembly exited with code ${code}`);
  },
  fd_prestat_get: () => BAD_FILE,
  fd_prestat_dir_name: () => BAD_FILE,
  fd_close: () => BAD_FILE,
  fd_fdstat_get: () => BAD_FILE,
  fd_pread: () => BAD_FILE,
  fd_seek: () => BAD_FILE,
  poll_oneoff: () => NOT_SUPPORTED
};

const file = path.join(__dirname, 're2.wasm32-wasip1.wasm');
const {addonModule} = instantiateAddonSync(fs.readFileSync(file), {
  context: getDefaultContext(),
  overwriteImports: imports => ({
    ...imports,
    env: {...imports.env, ...imports.napi, ...imports.emnapi, memory},
    wasi_snapshot_preview1: system
  })
});

module.exports = addonModule.exports;
