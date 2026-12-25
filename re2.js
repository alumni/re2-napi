// @ts-self-types="./re2.d.ts"
'use strict';

const { isAnyArrayBuffer } = require('node:util').types;

const RE2 = require('./lib/load.js').create(require('./lib/helpers.js'));

const setAliases = (object, dict) => {
    for (let [name, alias] of Object.entries(dict)) {
        Object.defineProperty(
            object,
            alias,
            Object.getOwnPropertyDescriptor(object, name),
        );
    }
};

setAliases(RE2.prototype, {
    match: Symbol.match,
    search: Symbol.search,
    replace: Symbol.replace,
    split: Symbol.split,
});

const generateMatches = function* (re, input, nextIndex) {
    for (;;) {
        const result = re.exec(input);
        if (!result) break;
        if (!result[0].length) re.lastIndex = nextIndex(re.lastIndex);
        yield result;
    }
};

// The copy is made here and not in the generator, which runs later: then the source can have
// another `lastIndex`.
const iterateMatches = (source, input, nextIndex) => {
    const re = new RE2(source);
    re.lastIndex = source.lastIndex;
    return generateMatches(re, input, nextIndex);
};

const iterateStringMatches = (source, str) =>
    iterateMatches(
        source,
        str,
        (index) => index + (str.codePointAt(index) > 0xffff ? 2 : 1),
    );

const getUtf8CharSize = (lead) =>
    lead < 0xc0 ? 1 : lead < 0xe0 ? 2 : lead < 0xf0 ? 3 : 4;

const iterateByteMatches = (source, input) => {
    const bytes = ArrayBuffer.isView(input)
        ? new Uint8Array(input.buffer, input.byteOffset, input.byteLength)
        : new Uint8Array(input);
    return iterateMatches(source, input, (index) =>
        index < bytes.length
            ? // the last character can be cut
              Math.min(index + getUtf8CharSize(bytes[index]), bytes.length)
            : index + 1,
    );
};

// unlike the standard method below, it does not convert bytes to a string
RE2.prototype.matchAll = function (input) {
    if (!this.global) throw new TypeError('matchAll() requires the g flag');
    return ArrayBuffer.isView(input) || isAnyArrayBuffer(input)
        ? iterateByteMatches(this, input)
        : iterateStringMatches(this, String(input));
};

RE2.prototype[Symbol.matchAll] = function (str) {
    if (!this.global)
        throw TypeError(
            'String.prototype.matchAll() is called with a non-global RE2 argument',
        );

    return iterateStringMatches(this, String(str));
};

const inspectSymbol = Symbol.for('nodejs.util.inspect.custom');

// `console.log()` shows a `RegExp` in the same way.
RE2.prototype[inspectSymbol] = function (depth, options) {
    // the default for the prototype, and for objects with properties of their own
    if (this.internalSource === undefined || Object.keys(this).length) {
        return this;
    }
    const text = `/${this.source}/${this.flags}`;
    return options?.stylize?.(text, 'regexp') ?? text;
};

const CONTROL_ESCAPES = {
    '\t': '\\t',
    '\n': '\\n',
    '\v': '\\v',
    '\f': '\\f',
    '\r': '\\r',
};

const escapeUnit = (char) => {
    const code = char.charCodeAt(0);
    return code > 0xff
        ? '\\u' + code.toString(16).padStart(4, '0')
        : '\\x' + code.toString(16).padStart(2, '0');
};

// `RegExp.escape()`, which Node.js 22 does not have
RE2.escape = function escape(string) {
    if (typeof string !== 'string') throw new TypeError('Expected a string.');
    return (
        string
            // RE2 finds U+FFFD in place of a lone surrogate
            .toWellFormed()
            .replace(/[\^$\\.*+?()[\]{}|/]/g, '\\$&')
            .replace(
                /^[0-9A-Za-z]|[,\-=<>#&!%:;@~'`"\s]/g,
                (char) => CONTROL_ESCAPES[char] ?? escapeUnit(char),
            )
    );
};

module.exports = RE2;
module.exports.RE2 = RE2;
