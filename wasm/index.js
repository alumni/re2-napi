'use strict';

// Loads the addon as WebAssembly, for systems without a native binary.

const fs = require('node:fs');
const path = require('node:path');
const { webcrypto } = require('node:crypto');
const { types } = require('node:util');
const { instantiateAddonSync } = require('@emnapi/core');
const { getDefaultContext } = require('@emnapi/runtime');

const memory = new WebAssembly.Memory({ initial: 1000, maximum: 65536 });
const view = () => new DataView(memory.buffer);

const SUCCESS = 0;
const BAD_FILE = 8;
const NOT_SUPPORTED = 52;

// statuses of Node-API
const INVALID_ARGUMENT = 1;
const GENERIC_FAILURE = 9;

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
    proc_exit: (code) => {
        throw new Error(`re2-napi: WebAssembly exited with code ${code}`);
    },
    fd_prestat_get: () => BAD_FILE,
    fd_prestat_dir_name: () => BAD_FILE,
    fd_close: () => BAD_FILE,
    fd_fdstat_get: () => BAD_FILE,
    fd_pread: () => BAD_FILE,
    fd_seek: () => BAD_FILE,
    poll_oneoff: () => NOT_SUPPORTED,
};

const context = getDefaultContext();
let native; // the exports of the WebAssembly module

// These run no code of the user, unlike the properties of a value.
const getterOf = (prototype, name) =>
    Object.getOwnPropertyDescriptor(prototype, name).get;
const gettersOf = (prototype) => ({
    buffer: getterOf(prototype, 'buffer'),
    byteOffset: getterOf(prototype, 'byteOffset'),
    byteLength: getterOf(prototype, 'byteLength'),
});
const { isView } = ArrayBuffer;
const { apply } = Reflect;
const { isDataView } = types;
const dataViewGetters = gettersOf(DataView.prototype);
const typedArrayGetters = gettersOf(
    Object.getPrototypeOf(Uint8Array.prototype),
);

// The bytes of a view, undefined if there are none or its memory is detached.
const bytesOf = (value) => {
    const getters = isDataView(value) ? dataViewGetters : typedArrayGetters;
    try {
        const size = apply(getters.byteLength, value, []);
        if (!size) return undefined;
        const buffer = apply(getters.buffer, value, []);
        return new Uint8Array(
            buffer,
            apply(getters.byteOffset, value, []),
            size,
        );
    } catch {
        return undefined;
    }
};

// Memory for copies of views. A call uses two views at most: the text and the replacement of
// `replace()`. So the blocks take turns, and a copy lasts until the second one after it.
const KEPT_SIZE = 65536;
const blocks = [
    { pointer: 0, size: 0 },
    { pointer: 0, size: 0 },
];

const copyToBlock = (bytes) => {
    const block = blocks[0];
    blocks.reverse();
    // a block for a long text is not kept for a short one
    if (block.size < bytes.length || block.size > KEPT_SIZE) {
        native.free(block.pointer);
        block.size = Math.max(bytes.length, 1024);
        block.pointer = native.malloc(block.size) >>> 0;
        if (!block.pointer) block.size = 0;
    }
    if (block.pointer) {
        new Uint8Array(memory.buffer, block.pointer, bytes.length).set(bytes);
    }
    return block.pointer;
};

// The function of emnapi copies all memory behind a view: for a small `Buffer` that is the whole
// pool of Node.js. It also reports the size of a typed array in elements, not in bytes.
const napi_get_buffer_info = (env, handle, data, size) => {
    const value = context.jsValueFromNapiValue(handle);
    if (!isView(value)) return INVALID_ARGUMENT;
    const bytes = bytesOf(value);
    const pointer = bytes ? copyToBlock(bytes) : 0;
    if (bytes && !pointer) return GENERIC_FAILURE;
    view().setUint32(data >>> 0, pointer, true);
    view().setUint32(size >>> 0, bytes ? bytes.length : 0, true);
    return SUCCESS;
};

const file = path.join(__dirname, 're2.wasm32-wasip1.wasm');
const { addonModule, instance } = instantiateAddonSync(fs.readFileSync(file), {
    context,
    overwriteImports: (imports) => ({
        ...imports,
        env: {
            ...imports.env,
            ...imports.napi,
            ...imports.emnapi,
            napi_get_buffer_info,
            memory,
        },
        wasi_snapshot_preview1: system,
    }),
});

native = instance.exports;
module.exports = addonModule.exports;
