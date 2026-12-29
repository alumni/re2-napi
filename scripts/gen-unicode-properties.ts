#!/usr/bin/env node
// Generate rust/src/unicode_properties.rs covering every Unicode binary property and
// Script_Extensions value that ECMAScript's `\p{...}` accepts. RE2 itself
// supports General_Category and Script natively — those are translated
// elsewhere in rust/src/pattern.rs. This file ships the rest as codepoint-range
// tables that pattern.rs expands inline.
//
// Data sources:
//   - @unicode/unicode-17.0.0 (devDependency)         — per-property ranges
//   - PropertyValueAliases.txt (UCD)                   — script ISO short codes
//
// Run: node scripts/gen-unicode-properties.ts [path-to-PropertyValueAliases.txt]
// Defaults to fetching PropertyValueAliases.txt over HTTPS.

import fs from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const UNICODE_VERSION = '17.0.0';
const ALIASES_URL = `https://www.unicode.org/Public/UCD/latest/ucd/PropertyValueAliases.txt`;
const UNICODE_PKG = `@unicode/unicode-${UNICODE_VERSION}`;
const __dirname = path.dirname(fileURLToPath(import.meta.url));
const PKG_ROOT = path.resolve(__dirname, '..', 'node_modules', UNICODE_PKG);
const OUTPUT_PATH = path.resolve(
    __dirname,
    '..',
    'rust',
    'src',
    'unicode_properties.rs',
);

// JS-spec binary properties (non-`v`-flag). Each entry: canonical name and
// any aliases the language accepts. Sources: ECMA-262 22.2.1.10 + TR-44.
// Properties of Strings (Basic_Emoji, RGI_Emoji, etc.) intentionally omitted
// — they match sequences, which need `v`-flag semantics RE2 doesn't model.
const JS_BINARY_PROPERTIES: Record<string, string[]> = {
    ASCII: [],
    ASCII_Hex_Digit: ['AHex'],
    Alphabetic: ['Alpha'],
    Any: [],
    Assigned: [],
    Bidi_Control: ['Bidi_C'],
    Bidi_Mirrored: ['Bidi_M'],
    Case_Ignorable: ['CI'],
    Cased: [],
    Changes_When_Casefolded: ['CWCF'],
    Changes_When_Casemapped: ['CWCM'],
    Changes_When_Lowercased: ['CWL'],
    Changes_When_NFKC_Casefolded: ['CWKCF'],
    Changes_When_Titlecased: ['CWT'],
    Changes_When_Uppercased: ['CWU'],
    Dash: [],
    Default_Ignorable_Code_Point: ['DI'],
    Deprecated: ['Dep'],
    Diacritic: ['Dia'],
    Emoji: [],
    Emoji_Component: ['EComp'],
    Emoji_Modifier: ['EMod'],
    Emoji_Modifier_Base: ['EBase'],
    Emoji_Presentation: ['EPres'],
    Extended_Pictographic: ['ExtPict'],
    Extender: ['Ext'],
    Grapheme_Base: ['Gr_Base'],
    Grapheme_Extend: ['Gr_Ext'],
    Hex_Digit: ['Hex'],
    IDS_Binary_Operator: ['IDSB'],
    IDS_Trinary_Operator: ['IDST'],
    ID_Continue: ['IDC'],
    ID_Start: ['IDS'],
    Ideographic: ['Ideo'],
    Join_Control: ['Join_C'],
    Logical_Order_Exception: ['LOE'],
    Lowercase: ['Lower'],
    Math: [],
    Noncharacter_Code_Point: ['NChar'],
    Pattern_Syntax: ['Pat_Syn'],
    Pattern_White_Space: ['Pat_WS'],
    Quotation_Mark: ['QMark'],
    Radical: [],
    Regional_Indicator: ['RI'],
    Sentence_Terminal: ['STerm'],
    Soft_Dotted: ['SD'],
    Terminal_Punctuation: ['Term'],
    Unified_Ideograph: ['UIdeo'],
    Uppercase: ['Upper'],
    Variation_Selector: ['VS'],
    White_Space: ['space'],
    XID_Continue: ['XIDC'],
    XID_Start: ['XIDS'],
};

/** Inclusive. */
type Range = [first: number, last: number];

interface Entry {
    canonical: string;
    aliases: string[];
    ranges: Range[];
}

const loadAliases = async (arg?: string) => {
    if (arg) {
        return fs.readFile(arg, 'utf8');
    }
    const res = await fetch(ALIASES_URL);
    if (!res.ok) {
        throw new Error(`HTTP ${res.status} fetching ${ALIASES_URL}`);
    }
    return res.text();
};

const parseScriptAliases = (text: string) => {
    const map = new Map<string, string>();
    for (const raw of text.split('\n')) {
        const line = raw.replace(/#.*$/, '').trim();
        if (!line) {
            continue;
        }
        const parts = line.split(';').map((s) => s.trim());
        if (parts[0] !== 'sc') {
            continue;
        }
        // `sc ; Adlm ; Adlam` — alias on the left, canonical on the right.
        const [, alias, canonical] = parts;
        if (alias && canonical && alias !== canonical) {
            map.set(canonical, alias);
        }
    }
    return map;
};

const readRanges = async (absPath: string): Promise<Range[]> => {
    // ranges.mjs exports an array of UnicodeRange { begin, end } — end is exclusive.
    const mod: { begin: number; end: number }[] = (
        await import(pathToFileURL(absPath).href)
    ).default;
    if (!Array.isArray(mod)) {
        throw new Error(`${absPath}: ranges.mjs did not export an array`);
    }
    // Coerce to inclusive [lo, hi] pairs.
    return mod
        .map((r): Range => [r.begin, r.end - 1])
        .sort((a, b) => a[0] - b[0]);
};

const identSafe = (s: string) => s.replace(/[^A-Za-z0-9]/g, '_').toUpperCase();
const hex = (n: number) => `0x${n.toString(16).toUpperCase()}`;

const emitRangeArray = (
    lines: string[],
    identSlug: string,
    ranges: Range[],
) => {
    lines.push(`static ${identSlug}: &[(u32, u32)] = &[`);
    for (const [lo, hi] of ranges) {
        lines.push(`    (${hex(lo)}, ${hex(hi)}),`);
    }
    lines.push('];');
    lines.push('');
};

const collectBinaryProperties = async () => {
    const dir = path.join(PKG_ROOT, 'Binary_Property');
    const entries: Entry[] = [];
    for (const [canonical, aliases] of Object.entries(JS_BINARY_PROPERTIES)) {
        const ranges = await readRanges(
            path.join(dir, canonical, 'ranges.mjs'),
        );
        entries.push({ canonical, aliases, ranges });
    }
    return entries;
};

const collectScriptExtensions = async (scriptAliases: Map<string, string>) => {
    const dir = path.join(PKG_ROOT, 'Script_Extensions');
    const dirs = (await fs.readdir(dir)).sort();
    const entries: Entry[] = [];
    for (const canonical of dirs) {
        const stat = await fs.stat(path.join(dir, canonical));
        if (!stat.isDirectory()) {
            continue;
        }
        const ranges = await readRanges(
            path.join(dir, canonical, 'ranges.mjs'),
        );
        const alias = scriptAliases.get(canonical);
        entries.push({ canonical, aliases: alias ? [alias] : [], ranges });
    }
    return entries;
};

const emit = (binaryEntries: Entry[], scxEntries: Entry[]) => {
    const lines = [
        '// Auto-generated by scripts/gen-unicode-properties.ts: do not edit by hand.',
        '// Source: @unicode/unicode-17.0.0 + Unicode PropertyValueAliases.txt',
        `// Unicode version: ${UNICODE_VERSION}`,
        '',
        '/// Inclusive code point ranges of one property, in ascending order.',
        "pub type Ranges = &'static [(u32, u32)];",
        '',
    ];

    const emitTable = (prefix: string, tableName: string, entries: Entry[]) => {
        const names: [name: string, ident: string][] = [];
        for (const { canonical, aliases, ranges } of entries) {
            const ident = `${prefix}_${identSafe(canonical)}`;
            emitRangeArray(lines, ident, ranges);
            for (const name of [canonical, ...aliases]) {
                names.push([name, ident]);
            }
        }
        // sorted by bytes, because the lookup is a binary search
        names.sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));
        lines.push(`pub static ${tableName}: &[(&str, Ranges)] = &[`);
        for (const [name, ident] of names) {
            lines.push(`    ("${name}", ${ident}),`);
        }
        lines.push('];', '');
    };

    emitTable('BIN', 'BINARY_PROPERTIES', binaryEntries);
    emitTable('SCX', 'SCRIPT_EXTENSIONS', scxEntries);

    return lines.join('\n').trimEnd() + '\n';
};

const main = async () => {
    const aliasesText = await loadAliases(process.argv[2]);
    const scriptAliases = parseScriptAliases(aliasesText);
    const binaryEntries = await collectBinaryProperties();
    const scxEntries = await collectScriptExtensions(scriptAliases);
    const out = emit(binaryEntries, scxEntries);
    await fs.writeFile(OUTPUT_PATH, out);

    const totalBinaryRanges = binaryEntries.reduce(
        (a, e) => a + e.ranges.length,
        0,
    );
    const totalScxRanges = scxEntries.reduce((a, e) => a + e.ranges.length, 0);
    console.error(`Wrote ${OUTPUT_PATH}`);
    console.error(
        `Binary properties: ${binaryEntries.length} canonical (${totalBinaryRanges} ranges total)`,
    );
    console.error(
        `Script_Extensions: ${scxEntries.length} canonical (${totalScxRanges} ranges total)`,
    );
};

main().catch((err) => {
    console.error(err);
    process.exit(1);
});
