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

module.exports = RE2;
module.exports.RE2 = RE2;
