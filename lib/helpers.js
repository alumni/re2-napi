'use strict';

// Functions that the addon calls for what Node-API cannot do, or cannot do
// fast. They keep the built-ins they need, so later patches of those built-ins
// cannot break them.

const { Buffer, constants } = require('node:buffer');
const { endianness } = require('node:os');
const { isRegExp, isSharedArrayBuffer } = require('node:util').types;

const { defineProperty, getOwnPropertyDescriptor } = Object;
const { isArray } = Array;
const { apply } = Reflect;
const View = Uint8Array;
const Offsets = Int32Array;
const { swap32 } = Buffer.prototype;
const isBigEndian = endianness() === 'BE';
const iteratorSymbol = Symbol.iterator;

const getterOf = (name) =>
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

const define = (object, name, value) =>
    defineProperty(object, name, {
        __proto__: null,
        value,
        configurable: true,
        enumerable: true,
        writable: true,
    });

// An assignment is much faster than defineProperty(), but it runs a setter that
// a prototype can hold. The `in` operator tells if there can be one.

const setItem = (list, index, item) => {
    if (index in list) {
        define(list, index, item);
    } else {
        list[index] = item;
    }
};

const append = (list, ...items) => {
    let size = list.length;
    for (let i = 0; i < items.length; ++i) setItem(list, size++, items[i]);
};

const finishResult = (captures, input, index, makeGroups) => {
    const groups = makeGroups?.(captures);
    if ('index' in captures || 'input' in captures || 'groups' in captures) {
        define(captures, 'index', index);
        define(captures, 'input', input);
        define(captures, 'groups', groups);
    } else {
        captures.index = index;
        captures.input = input;
        captures.groups = groups;
    }
    return captures;
};

// items: all captures, then a pair of offsets for each
const finishResultWithIndices = (input, index, makeGroups, count, items) => {
    const captures = [];
    const indices = [];
    for (let i = 0, offset = count; i < count; ++i, offset += 2) {
        const item = items[i];
        setItem(captures, i, item);
        setItem(
            indices,
            i,
            item === undefined ? undefined : [items[offset], items[offset + 1]],
        );
    }
    finishResult(captures, input, index, makeGroups);
    const groups = makeGroups?.(indices);
    if ('groups' in indices || 'indices' in captures) {
        define(indices, 'groups', groups);
        define(captures, 'indices', indices);
    } else {
        indices.groups = groups;
        captures.indices = indices;
    }
    return captures;
};

module.exports = {
    maxStringLength: constants.MAX_STRING_LENGTH,

    view: (value) => (isSharedArrayBuffer(value) ? new View(value) : undefined),

    regExpFlags: (value) => {
        if (!isRegExp(value)) return -1;
        let bits = 0;
        for (let i = 0; i < flagGetters.length; ++i) {
            if (apply(flagGetters[i], value, [])) bits |= 1 << i;
        }
        return bits;
    },

    regExpSource: (value) => apply(getSource, value, []),

    // returns undefined if the value is not iterable, or its iterator throws
    toList: (value) => {
        const list = [];
        try {
            if (isArray(value)) {
                for (let i = 0, n = value.length; i < n; ++i)
                    append(list, value[i]);
                return list;
            }
            const iterator = apply(value[iteratorSymbol], value, []);
            for (;;) {
                const { done, value: item } = iterator.next();
                if (done) return list;
                append(list, item);
            }
        } catch {
            return undefined;
        }
    },

    // rest parameters make a new array without running setters
    list: (...items) => items,
    append,

    result: (input, index, makeGroups, ...captures) =>
        finishResult(captures, input, index, makeGroups),
    finishResult,
    resultWithIndices: (input, index, makeGroups, count, ...items) =>
        finishResultWithIndices(input, index, makeGroups, count, items),
    finishResultWithIndices,

    // a `groups` object has no prototype, so its assignments run no setters
    groupsMaker: (names, indices) => (captures) => {
        const groups = { __proto__: null };
        for (let i = 0; i < names.length; ++i) {
            groups[names[i]] = captures[indices[i]];
        }
        return groups;
    },
    makeGroups: (makeGroups, captures) => makeGroups(captures),

    // The addon writes little-endian numbers, which WebAssembly has on every processor.
    offsets: (bytes) => {
        if (isBigEndian) apply(swap32, bytes, []);
        const { buffer, byteOffset, byteLength } = bytes;
        return new Offsets(buffer, byteOffset, byteLength / 4);
    },
};
