// Loads the addon as WebAssembly, for systems without a native binary.

import fs = require('node:fs');
import path = require('node:path');
import util = require('node:util');
import core = require('@emnapi/core');
import runtime = require('@emnapi/runtime');
import createSystem = require('./system.cjs');

/** The exports of the WebAssembly module that this file needs. */
interface Native {
    malloc(size: number): number;
    free(pointer: number): void;
}

// statuses of Node-API
const SUCCESS = 0;
const INVALID_ARGUMENT = 1;
const GENERIC_FAILURE = 9;

const { isDataView } = util.types;

const memory = new WebAssembly.Memory({ initial: 1000, maximum: 65536 });
const view = () => new DataView(memory.buffer);

const context = runtime.getDefaultContext();
let native: Native;

// These run no code of the user, unlike the properties of a value.
const getterOf = (prototype: object, name: string) =>
    Object.getOwnPropertyDescriptor(prototype, name)!.get!;
const gettersOf = (prototype: object) => ({
    buffer: getterOf(prototype, 'buffer'),
    byteOffset: getterOf(prototype, 'byteOffset'),
    byteLength: getterOf(prototype, 'byteLength'),
});
const { isView } = ArrayBuffer;
const { apply } = Reflect;
const dataViewGetters = gettersOf(DataView.prototype);
const typedArrayGetters = gettersOf(
    Object.getPrototypeOf(Uint8Array.prototype),
);

// The bytes of a view, undefined if there are none or its memory is detached.
const bytesOf = (value: ArrayBufferView) => {
    const getters = isDataView(value) ? dataViewGetters : typedArrayGetters;
    try {
        const size = apply(getters.byteLength, value, []);
        if (!size) {
            return undefined;
        }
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
interface Block {
    pointer: number;
    size: number;
}
const KEPT_SIZE = 65536;
const blocks: [Block, Block] = [
    { pointer: 0, size: 0 },
    { pointer: 0, size: 0 },
];

const copyToBlock = (bytes: Uint8Array) => {
    const block = blocks[0];
    blocks.reverse();
    // a block for a long text is not kept for a short one
    if (block.size < bytes.length || block.size > KEPT_SIZE) {
        native.free(block.pointer);
        block.size = Math.max(bytes.length, 1024);
        block.pointer = native.malloc(block.size) >>> 0;
        if (!block.pointer) {
            block.size = 0;
        }
    }
    if (block.pointer) {
        new Uint8Array(memory.buffer, block.pointer, bytes.length).set(bytes);
    }
    return block.pointer;
};

// The function of emnapi copies all memory behind a view: for a small `Buffer` that is the whole
// pool of Node.js.
const napi_get_buffer_info = (
    _env: number,
    handle: number,
    data: number,
    size: number,
) => {
    const value = context.jsValueFromNapiValue(handle);
    if (!isView(value)) {
        return INVALID_ARGUMENT;
    }
    const bytes = bytesOf(value);
    const pointer = bytes ? copyToBlock(bytes) : 0;
    if (bytes && !pointer) {
        return GENERIC_FAILURE;
    }
    view().setUint32(data >>> 0, pointer, true);
    view().setUint32(size >>> 0, bytes ? bytes.length : 0, true);
    return SUCCESS;
};

const file = path.join(__dirname, 're2.wasm32-wasip1.wasm');
const { addonModule, instance } = core.instantiateAddonSync(
    fs.readFileSync(file),
    {
        context,
        overwriteImports: (imports) => ({
            ...imports,
            env: {
                ...imports['env'],
                ...imports['napi'],
                ...imports['emnapi'],
                napi_get_buffer_info,
                memory,
            },
            wasi_snapshot_preview1: createSystem(memory),
        }),
    },
);

native = instance.exports as unknown as Native;
export = addonModule.exports;
