/// <reference types="node" preserve="true" />

// The public types.

export type RE2BinaryInput =
    | Buffer
    | ArrayBufferView
    | ArrayBuffer
    | SharedArrayBuffer;

export interface RE2BufferExecArray<T extends RE2BinaryInput = Buffer> {
    index: number;
    input: T;
    0: Buffer;
    groups?: {
        [key: string]: Buffer;
    };
    indices?: RegExpIndicesArray;
}

export interface RE2BufferMatchArray<T extends RE2BinaryInput = Buffer> {
    index?: number;
    input?: T;
    0: Buffer;
    groups?: {
        [key: string]: Buffer;
    };
}

export interface RE2BufferReplacer {
    (match: Buffer, ...args: any[]): string | RE2BinaryInput;
    useBuffers: boolean;
}

export interface RE2OffsetsOptions {
    /** How many groups to report for each match, 0 by default. */
    groups?: number;
    /** The largest number of matches to return with the `g` flag. */
    limit?: number;
}

export interface RE2 extends RegExp {
    readonly internalSource: string;
    /** Group names by group number, empty for the whole match and unnamed groups. */
    readonly groupNames: string[];
    exec(str: string): RegExpExecArray | null;
    exec<T extends RE2BinaryInput>(str: T): RE2BufferExecArray<T> | null;

    match(str: string): RegExpMatchArray | null;
    match<T extends RE2BinaryInput>(str: T): RE2BufferMatchArray<T> | null;

    matchAll(str: string): IterableIterator<RegExpExecArray>;
    matchAll<T extends RE2BinaryInput>(
        str: T,
    ): IterableIterator<RE2BufferExecArray<T>>;

    /**
     * Pairs of start and end for each match and its groups, `-1, -1` for a group that did not take
     * part. They are in UTF-16 code units for a string, and in bytes for binary input.
     */
    offsets(
        input: string | RE2BinaryInput,
        options?: RE2OffsetsOptions,
    ): Int32Array;

    test(str: string | RE2BinaryInput): boolean;

    replace(str: string, replaceValue: string | RE2BinaryInput): string;
    replace(str: RE2BinaryInput, replaceValue: string | RE2BinaryInput): Buffer;
    replace(
        str: string,
        replacer: (
            substring: string,
            ...args: any[]
        ) => string | RE2BinaryInput,
    ): string;
    replace(
        str: RE2BinaryInput,
        replacer: (
            substring: string,
            ...args: any[]
        ) => string | RE2BinaryInput,
    ): Buffer;
    replace(str: string, replacer: RE2BufferReplacer): string;
    replace(str: RE2BinaryInput, replacer: RE2BufferReplacer): Buffer;

    search(str: string | RE2BinaryInput): number;

    split(str: string, limit?: number): string[];
    split(str: RE2BinaryInput, limit?: number): Buffer[];
}

export interface RE2Options {
    /** The largest amount of memory for the compiled pattern, in bytes. */
    maxMem?: number;
}

export interface RE2SetOptions {
    anchor?: 'unanchored' | 'start' | 'both';
    maxMem?: number;
}

export interface RE2Set {
    readonly size: number;
    readonly source: string;
    readonly sources: string[];
    readonly flags: string;
    readonly anchor: 'unanchored' | 'start' | 'both';
    readonly maxMem: number;

    match(str: string | RE2BinaryInput): number[];
    test(str: string | RE2BinaryInput): boolean;
    toString(): string;
}

export interface RE2SetConstructor {
    new (
        patterns: Iterable<RE2BinaryInput | RegExp | RE2 | string>,
        flagsOrOptions?: string | RE2BinaryInput | RE2SetOptions,
        options?: RE2SetOptions,
    ): RE2Set;
    (
        patterns: Iterable<RE2BinaryInput | RegExp | RE2 | string>,
        flagsOrOptions?: string | RE2BinaryInput | RE2SetOptions,
        options?: RE2SetOptions,
    ): RE2Set;
    readonly prototype: RE2Set;
}

export interface RE2Constructor extends RegExpConstructor {
    new (
        pattern: RE2BinaryInput | RegExp | RE2 | string,
        flags?: string | RE2BinaryInput,
        options?: RE2Options,
    ): RE2;
    (
        pattern: RE2BinaryInput | RegExp | RE2 | string,
        flags?: string | RE2BinaryInput,
        options?: RE2Options,
    ): RE2;
    readonly prototype: RE2;

    unicodeWarningLevel: 'nothing' | 'warnOnce' | 'warn' | 'throw';
    /** Escapes text for use in a pattern, like `RegExp.escape()`. */
    escape(text: string): string;
    getUtf8Length(value: string): number;
    getUtf16Length(value: RE2BinaryInput): number;

    Set: RE2SetConstructor;
    RE2: RE2Constructor;
}
