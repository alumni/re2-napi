// The entry point for `require()`, which returns the class itself.

import { load } from './load.js';
import { createRE2 } from './re2.js';
import type * as types from './types.js';

const RE2: types.RE2Constructor = createRE2(load(require));
type RE2 = types.RE2;

// only types, for `import type { RE2Set } from 're2-napi'`
declare namespace RE2 {
    export type RE2 = types.RE2;
    export type RE2BinaryInput = types.RE2BinaryInput;
    export type RE2BufferExecArray<T extends types.RE2BinaryInput = Buffer> =
        types.RE2BufferExecArray<T>;
    export type RE2BufferMatchArray<T extends types.RE2BinaryInput = Buffer> =
        types.RE2BufferMatchArray<T>;
    export type RE2BufferReplacer = types.RE2BufferReplacer;
    export type RE2OffsetsOptions = types.RE2OffsetsOptions;
    export type RE2Options = types.RE2Options;
    export type RE2SetOptions = types.RE2SetOptions;
    export type RE2Set = types.RE2Set;
    export type RE2SetConstructor = types.RE2SetConstructor;
    export type RE2Constructor = types.RE2Constructor;
}

export = RE2;
