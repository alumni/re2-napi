// Functions that the addon calls for what Node-API cannot do, or cannot do
// fast. They keep the built-ins they need, so later patches of those built-ins
// cannot break them. That includes imports: in CommonJS, TypeScript looks up an
// imported name at each use, so everything is copied to a constant first.

import buffer from 'node:buffer';
import { endianness } from 'node:os';
import { types } from 'node:util';

type MakeGroups = (captures: readonly unknown[]) => Record<string, unknown>;

const { Buffer, constants } = buffer;
const { isRegExp, isSharedArrayBuffer } = types;

const { defineProperty, getOwnPropertyDescriptor, getPrototypeOf } = Object;
const { isArray } = Array;
const ObjectPrototype = Object.prototype;
const ArrayPrototype = Array.prototype;
const { apply } = Reflect;
const View = Uint8Array;
const Offsets = Int32Array;
const { swap32 } = Buffer.prototype;
const isBigEndian = endianness() === 'BE';
const iteratorSymbol = Symbol.iterator;

const getterOf = (name: string): (() => unknown) =>
    getOwnPropertyDescriptor(RegExp.prototype, name)?.get ?? (() => false);

const getSource = getterOf('source');

// in the order of bits in src/flags.rs
const flagGetters = [
    'hasIndices',
    'global',
    'ignoreCase',
    'multiline',
    'dotAll',
    'unicode',
    'sticky',
].map(getterOf);

const define = (object: object, name: PropertyKey, value: unknown) =>
    defineProperty(object, name, {
        __proto__: null,
        value,
        configurable: true,
        enumerable: true,
        writable: true,
    } as PropertyDescriptor);

// An assignment is much faster than defineProperty(), but it runs a setter that
// a prototype can hold. The `in` operator tells if there can be one.
//
// Both look at the prototypes of the array, and a Proxy among them runs its
// traps: JavaScript in the middle of a call of the addon, which can free the
// memory that the addon reads. So they are for the usual prototypes only. The
// prototype of Object.prototype cannot change, so one comparison tells.

const hasUsualPrototypes = () =>
    getPrototypeOf(ArrayPrototype) === ObjectPrototype;

const setItem = (
    list: unknown[],
    index: number,
    item: unknown,
    usual: boolean,
) => {
    if (usual && !(index in list)) {
        list[index] = item;
    } else {
        define(list, index, item);
    }
};

const append = (list: unknown[], ...items: unknown[]) => {
    const usual = hasUsualPrototypes();
    let size = list.length;
    for (let i = 0; i < items.length; ++i) {
        setItem(list, size++, items[i], usual);
    }
};

// Properties with fixed names need neither. A class defines its fields on what
// the constructor of its parent returns, and a definition never looks at the
// prototypes. That is as fast as an assignment.

class Returned {
    constructor(object: object) {
        return object;
    }
}

class Result extends Returned {
    index: number;
    input: unknown;
    groups: unknown;

    constructor(
        captures: unknown[],
        input: unknown,
        index: number,
        groups: unknown,
    ) {
        super(captures);
        this.index = index;
        this.input = input;
        this.groups = groups;
    }
}

class WithGroups extends Returned {
    groups: unknown;

    constructor(indices: unknown[], groups: unknown) {
        super(indices);
        this.groups = groups;
    }
}

class WithIndices extends Returned {
    indices: unknown;

    constructor(captures: unknown[], indices: unknown) {
        super(captures);
        this.indices = indices;
    }
}

const finishResult = (
    captures: unknown[],
    input: unknown,
    index: number,
    makeGroups: MakeGroups | undefined,
) => new Result(captures, input, index, makeGroups?.(captures));

// items: all captures, then a pair of offsets for each
const finishResultWithIndices = (
    input: unknown,
    index: number,
    makeGroups: MakeGroups | undefined,
    count: number,
    items: readonly unknown[],
) => {
    const usual = hasUsualPrototypes();
    const captures: unknown[] = [];
    const indices: unknown[] = [];
    for (let i = 0, offset = count; i < count; ++i, offset += 2) {
        const item = items[i];
        setItem(captures, i, item, usual);
        setItem(
            indices,
            i,
            item === undefined ? undefined : [items[offset], items[offset + 1]],
            usual,
        );
    }
    finishResult(captures, input, index, makeGroups);
    new WithGroups(indices, makeGroups?.(indices));
    return new WithIndices(captures, indices);
};

export const helpers = {
    maxStringLength: constants.MAX_STRING_LENGTH,

    view: (value: unknown) =>
        isSharedArrayBuffer(value) ? new View(value) : undefined,

    regExpFlags: (value: unknown) => {
        if (!isRegExp(value)) {
            return -1;
        }
        let bits = 0;
        for (let i = 0; i < flagGetters.length; ++i) {
            if (apply(flagGetters[i]!, value, [])) {
                bits |= 1 << i;
            }
        }
        return bits;
    },

    regExpSource: (value: unknown) => apply(getSource, value, []),

    // returns undefined if the value is not iterable, or its iterator throws
    toList: (value: any) => {
        const list: unknown[] = [];
        try {
            if (isArray(value)) {
                for (let i = 0, n = value.length; i < n; ++i) {
                    append(list, value[i]);
                }
                return list;
            }
            const iterator: Iterator<unknown> = apply(
                value[iteratorSymbol],
                value,
                [],
            );
            for (;;) {
                const { done, value: item } = iterator.next();
                if (done) {
                    return list;
                }
                append(list, item);
            }
        } catch {
            return undefined;
        }
    },

    // rest parameters make a new array without running setters
    list: (...items: unknown[]) => items,
    append,

    result: (
        input: unknown,
        index: number,
        makeGroups: MakeGroups | undefined,
        ...captures: unknown[]
    ) => finishResult(captures, input, index, makeGroups),
    finishResult,
    resultWithIndices: (
        input: unknown,
        index: number,
        makeGroups: MakeGroups | undefined,
        count: number,
        ...items: unknown[]
    ) => finishResultWithIndices(input, index, makeGroups, count, items),
    finishResultWithIndices,

    // a `groups` object has no prototype, so its assignments run no setters
    groupsMaker:
        (names: string[], indices: number[]): MakeGroups =>
        (captures) => {
            const groups: Record<string, unknown> = { __proto__: null };
            for (let i = 0; i < names.length; ++i) {
                groups[names[i]!] = captures[indices[i]!];
            }
            return groups;
        },
    makeGroups: (makeGroups: MakeGroups, captures: readonly unknown[]) =>
        makeGroups(captures),

    // For the comparison of a string with itself Node-API reads all of it in Bun, but not in Node.js.
    isSame: process.versions['bun']
        ? (a: unknown, b: unknown) => a === b
        : undefined,

    // The addon writes little-endian numbers, which WebAssembly has on every processor.
    offsets: (bytes: Buffer) => {
        if (isBigEndian) {
            apply(swap32, bytes, []);
        }
        const { buffer, byteOffset, byteLength } = bytes;
        return new Offsets(buffer, byteOffset, byteLength / 4);
    },
};

export type Helpers = typeof helpers;
