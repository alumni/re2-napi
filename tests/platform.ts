// Where the tests run, for those that cannot pass everywhere.

import { createRequire } from 'node:module';
import 're2-napi';

export const isBun = !!process.versions['bun'];

// which addon got loaded: the WebAssembly one can be there without NAPI_RS_FORCE_WASI
export const isWasm = Object.keys(createRequire(import.meta.url).cache).some(
    (file) => /wasm32-wasip1|[\\/]wasm[\\/]index\.cjs$/.test(file),
);
