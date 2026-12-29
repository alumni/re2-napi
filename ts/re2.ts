// Adds to the class of the addon what is written in JavaScript.

import { types } from 'node:util';
import { helpers } from './helpers.js';
import type { Addon } from './load.js';
import type { RE2, RE2BinaryInput, RE2Constructor } from './types.js';

type NextIndex = (index: number) => number;

const { isAnyArrayBuffer } = types;

const ALIASES = {
    match: Symbol.match,
    search: Symbol.search,
    replace: Symbol.replace,
    split: Symbol.split,
};

const generateMatches = function* (
    re: RE2,
    input: string | RE2BinaryInput,
    nextIndex: NextIndex,
): Generator<RegExpExecArray, undefined> {
    for (;;) {
        const result = re.exec(input as string);
        if (!result) {
            break;
        }
        if (!result[0].length) {
            re.lastIndex = nextIndex(re.lastIndex);
        }
        yield result;
    }
};

// The copy is made here and not in the generator, which runs later: then the source can have
// another `lastIndex`.
const iterateMatches = (
    RE2: RE2Constructor,
    source: RE2,
    input: string | RE2BinaryInput,
    nextIndex: NextIndex,
) => {
    const re = new RE2(source);
    re.lastIndex = source.lastIndex;
    return generateMatches(re, input, nextIndex);
};

const iterateStringMatches = (RE2: RE2Constructor, source: RE2, text: string) =>
    iterateMatches(
        RE2,
        source,
        text,
        (index) => index + (text.codePointAt(index)! > 0xffff ? 2 : 1),
    );

const getUtf8CharSize = (lead: number) =>
    lead < 0xc0 ? 1 : lead < 0xe0 ? 2 : lead < 0xf0 ? 3 : 4;

const iterateByteMatches = (
    RE2: RE2Constructor,
    source: RE2,
    input: RE2BinaryInput,
) => {
    const bytes = ArrayBuffer.isView(input)
        ? new Uint8Array(input.buffer, input.byteOffset, input.byteLength)
        : new Uint8Array(input);
    return iterateMatches(RE2, source, input, (index) =>
        index < bytes.length
            ? // the last character can be cut
              Math.min(index + getUtf8CharSize(bytes[index]!), bytes.length)
            : index + 1,
    );
};

const addMatchAll = (RE2: RE2Constructor) => {
    // unlike the standard method below, it does not convert bytes to a string
    RE2.prototype.matchAll = function (
        this: RE2,
        input: string | RE2BinaryInput,
    ) {
        if (!this.global) {
            throw new TypeError('matchAll() requires the g flag');
        }
        return ArrayBuffer.isView(input) || isAnyArrayBuffer(input)
            ? iterateByteMatches(RE2, this, input)
            : iterateStringMatches(RE2, this, String(input));
    } as RE2['matchAll'];

    RE2.prototype[Symbol.matchAll] = function (this: RE2, text) {
        if (!this.global) {
            throw new TypeError(
                'String.prototype.matchAll() is called with a non-global RE2 argument',
            );
        }
        return iterateStringMatches(RE2, this, String(text));
    };
};

interface InspectOptions {
    stylize?(text: string, styleType: string): string;
}

// `console.log()` shows a `RegExp` in the same way.
const inspect = function (
    this: RE2,
    _depth: number,
    options?: InspectOptions,
): unknown {
    // the default for the prototype, and for objects with properties of their own
    if (this.internalSource === undefined || Object.keys(this).length) {
        return this;
    }
    const text = `/${this.source}/${this.flags}`;
    return options?.stylize?.(text, 'regexp') ?? text;
};

const CONTROL_ESCAPES: Record<string, string> = {
    '\t': '\\t',
    '\n': '\\n',
    '\v': '\\v',
    '\f': '\\f',
    '\r': '\\r',
};

const escapeUnit = (char: string) => {
    const code = char.charCodeAt(0);
    return code > 0xff
        ? '\\u' + code.toString(16).padStart(4, '0')
        : '\\x' + code.toString(16).padStart(2, '0');
};

// `RegExp.escape()`, which Node.js 22 does not have
const escape = function escape(text: string) {
    if (typeof text !== 'string') {
        throw new TypeError('Expected a string.');
    }
    return (
        text
            // RE2 finds U+FFFD in place of a lone surrogate
            .toWellFormed()
            .replace(/[\^$\\.*+?()[\]{}|/]/g, '\\$&')
            .replace(
                /^[0-9A-Za-z]|[,\-=<>#&!%:;@~'`"\s]/g,
                (char) => CONTROL_ESCAPES[char] ?? escapeUnit(char),
            )
    );
};

/** The `RE2` class. All calls return the same one, which only the first call changes. */
export const createRE2 = (addon: Addon): RE2Constructor => {
    const RE2 = addon.create(helpers);
    // the CommonJS and the ESM build share the addon, so the other one can have been here before
    if (Object.hasOwn(RE2, 'RE2')) {
        return RE2;
    }

    const { prototype } = RE2;
    for (const [name, alias] of Object.entries(ALIASES)) {
        Object.defineProperty(
            prototype,
            alias,
            Object.getOwnPropertyDescriptor(prototype, name)!,
        );
    }
    addMatchAll(RE2);
    Object.assign(prototype, {
        [Symbol.for('nodejs.util.inspect.custom')]: inspect,
    });
    RE2.escape = escape;
    RE2.RE2 = RE2;
    return RE2;
};
