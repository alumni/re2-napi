// Compares this addon with node-re2 on random patterns, flags, and subjects.
//
// Run: node scripts/fuzz.mjs [--seconds 30] [--seed 1] [--engine <path of node-re2>]

import { createRequire } from 'node:module';
import { inspect, isDeepStrictEqual, parseArgs } from 'node:util';

const require = createRequire(import.meta.url);
const { values: options } = parseArgs({
    options: {
        seconds: { type: 'string', default: '30' },
        seed: { type: 'string', default: String(Date.now() % 1e9) },
        engine: { type: 'string', default: 're2' },
    },
});

const Ours = require('../re2.js');
const Theirs = require(options.engine);

// node-re2 1.27.3 has bugs that this package and later versions of node-re2 do not have, so inputs
// that show them are left out. Remove this when the next version of node-re2 is out.
const hasOldBugs = (() => {
    const re = new Theirs('a', 'u');
    re.lastIndex = 1;
    return !re.exec('ab');
})();

// node-re2 1.27.3 does not have these either
const hasOffsets = 'offsets' in Theirs.prototype;

// mulberry32
let state = Number(options.seed) | 0;
const random = () => {
    state = (state + 0x6d2b79f5) | 0;
    let t = Math.imul(state ^ (state >>> 15), state | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};
const int = (n) => Math.floor(random() * n);
const pick = (list) => list[int(list.length)];
const chance = (p) => random() < p;
const times = (n, fn) => Array.from({ length: n }, fn).join('');

const LETTERS = ['a', 'b', 'c', 'A', '1', '_', ' ', '-', '/', '\n', '$'];
const WIDE = ['é', 'ж', '中', '€', '😀', '𝒳', '\u0301'];
const ATOMS = [
    ...['a', 'b', 'c', 'ab', '.', 'é', '中', '😀', '/', '\\/', ' ', '-', '1'],
    ...['\\w', '\\W', '\\d', '\\D', '\\s', '\\S', '\\b', '\\B', '^', '$'],
    ...['[abc]', '[^a]', '[a-c1é]', '[\\w-]', '[/]', '[^\\s]', '[а-я]'],
    ...['[]a]', '[^]b]', '[[:alpha:]-]'],
    ...['\\u0061', '\\u{1F600}', '\\x61', '\\cJ', '\\n', '\\\\', '\\.', '\\$'],
    ...[
        '\\p{L}',
        '\\P{L}',
        '\\p{Letter}',
        '\\p{gc=Lu}',
        '\\p{Script=Cyrillic}',
    ],
    ...[
        '\\p{scx=Hani}',
        '\\p{ASCII}',
        '[\\P{ASCII}a]',
        '\\p{Emoji}',
        '\\p{Lu}',
    ],
    ...(hasOldBugs
        ? []
        : [
              '\\cj',
              '\\ud83d\\ude00',
              '[\\ud83d\\ude00a]',
              '\\P{Lowercase}',
              '\\P{Any}',
          ]),
    // errors
    ...[
        '\\1',
        '(?=a)',
        '(?<!a)',
        '\\p{Bogus}',
        '[',
        ')',
        '*',
        '\\',
        '\\u',
        '\\c',
    ],
];
const QUANTIFIERS = ['*', '+', '?', '*?', '+?', '??', '{2}', '{1,3}', '{0,2}?'];

let names = 0;
const makePattern = (depth) => {
    const kind = depth > 0 ? int(9) : 0;
    if (kind < 4) {
        // the last 10 atoms are errors: keep them rare
        const atom = chance(0.01) ? pick(ATOMS) : ATOMS[int(ATOMS.length - 10)];
        return atom + (chance(0.25) ? pick(QUANTIFIERS) : '');
    }
    const inner = () => makePattern(depth - 1);
    const quantifier = chance(0.3) ? pick(QUANTIFIERS) : '';
    switch (kind) {
        case 4:
            return `(${inner()})${quantifier}`;
        case 5:
            return `(?:${inner()})${quantifier}`;
        case 6:
            return `(?<n${chance(0.02) ? 0 : ++names}>${inner()})${quantifier}`;
        case 7:
            return `${inner()}|${inner()}`;
        default:
            return inner() + inner();
    }
};

const makeWholePattern = (depth) => {
    for (;;) {
        const pattern = makePattern(depth);
        // two atoms can make `\ca`, or `\P{ASCII}` outside a class
        if (!hasOldBugs || !/\\c[a-z]|\\\[\\P/.test(pattern)) return pattern;
    }
};

const makeText = () => {
    const alphabet = chance(0.5) ? LETTERS : [...LETTERS, ...WIDE, ...WIDE];
    // both sides of the limits of the string cache
    const size = pick([0, 1, 3, 8, 8, 20, 20, 63, 64, 65, 200, 1023, 1025]);
    const text = times(size + int(4), () => pick(alphabet));
    return chance(0.03) ? text + '\ud800' + text : text;
};

const makeSubject = () => {
    const text = makeText();
    if (chance(0.7)) return text;
    const bytes = Buffer.from(text);
    // cut a character in half, or break one
    if (bytes.length && chance(0.4))
        return bytes.subarray(0, int(bytes.length));
    if (bytes.length && chance(0.2)) bytes[int(bytes.length)] = 0x80 | int(128);
    return pick([
        bytes,
        new Uint8Array(bytes),
        new DataView(new Uint8Array(bytes).buffer),
        new Uint8Array(bytes).buffer,
    ]);
};

const TEMPLATES = [
    ...['', 'x', '$&', '[$1]', '$2$1', '$10', '$01', '$00', '$0', '$$', '$'],
    ...['$`', "$'", '$<n1>', '$<nope>', '$<', '$1é$&😀', '$99', '$x', 'a$$1'],
];

// without named groups node-re2 does not replace `$1` in `$<$1>`, but RegExp does
const makeTemplate = () => {
    const template = times(1 + int(3), () => pick(TEMPLATES));
    return /\$<[^>]*\$\d[^>]*>/.test(template) ? '$&' : template;
};

const makeFlags = () => times(int(4), () => pick('dgimsuy'));

const describe = (error) =>
    error instanceof Error
        ? { threw: error.name, message: error.message }
        : error;

const attempt = (fn) => {
    try {
        return fn();
    } catch (error) {
        return describe(error);
    }
};

const PROPERTIES = [
    ...['source', 'flags', 'global', 'ignoreCase', 'multiline', 'dotAll'],
    ...['unicode', 'sticky', 'hasIndices', 'lastIndex', 'internalSource'],
    ...(hasOffsets ? ['groupNames'] : []),
];

// the order of names in `groups` differs: ours is the order of RegExp
const show = (...args) => inspect(args, { sorted: true });

const useBuffers = (replacer) => Object.assign(replacer, { useBuffers: true });

const makeCall = () => {
    const subject = makeSubject();
    const lastIndex = chance(0.4) ? int(12) : undefined;
    const template = chance(0.8)
        ? makeTemplate()
        : Buffer.from(pick(TEMPLATES) + 'é').subarray(0, 1 + int(4));
    const limit = pick([undefined, undefined, 0, 1, 2, 5, -1, '3']);
    const mapper = pick([
        show,
        useBuffers((...args) => show(...args)),
        (match) => Buffer.from(match),
        (...args) => args.at(-1),
    ]);
    const offsetsOptions = pick([
        undefined,
        { groups: int(4) },
        { groups: int(4), limit: 1 + int(4) },
        { limit: int(3) },
    ]);
    const run = pick([
        ['exec', (re) => re.exec(subject)],
        [
            'exec x3',
            (re) => [re.exec(subject), re.exec(subject), re.exec(subject)],
        ],
        ['test x2', (re) => [re.test(subject), re.lastIndex, re.test(subject)]],
        ['match', (re) => re.match(subject)],
        ['search', (re) => re.search(subject)],
        ['split', (re) => re.split(subject, limit)],
        ['replace template', (re) => re.replace(subject, template)],
        ['replace function', (re) => re.replace(subject, mapper)],
        ['matchAll', (re) => [...re[Symbol.matchAll](subject)]],
        ...(hasOffsets
            ? [
                  ['matchAll method', (re) => [...re.matchAll(subject)]],
                  [
                      'offsets x2',
                      (re) => [
                          re.offsets(subject, offsetsOptions),
                          re.lastIndex,
                          re.offsets(subject, offsetsOptions),
                      ],
                  ],
              ]
            : []),
    ]);
    return {
        name: run[0],
        run: run[1],
        subject,
        lastIndex,
        template,
        limit,
        offsetsOptions,
    };
};

// Tells if node-re2 1.27.3 gets a call wrong because of `lastIndex`: inside a surrogate pair it is
// off by one, and it uses the index where RegExp does not, or fails to reset it.
const isMishandled = ({ global, sticky, lastIndex }, name, subject) => {
    if (
        typeof subject === 'string' &&
        /^[\udc00-\udfff]/.test(subject.slice(lastIndex))
    ) {
        return true;
    }
    if (name.startsWith('exec')) return !global && !sticky;
    if (name === 'match') return global || !sticky;
    return (
        name.startsWith('replace') &&
        lastIndex > (subject.byteLength ?? subject.length)
    );
};

const checkRegExp = () => {
    const pattern = makeWholePattern(4);
    const flags = makeFlags();
    const argument = chance(0.85)
        ? pattern
        : Buffer.from(pattern).subarray(0, 1 + int(20));
    const calls = Array.from({ length: 4 }, makeCall);
    const run = (Engine) =>
        attempt(() => {
            const re = new Engine(argument, flags);
            const copy = new Engine(re);
            return {
                properties: PROPERTIES.map((name) => re[name]),
                text: String(re),
                copy: PROPERTIES.map((name) => copy[name]),
                results: calls.map(({ name, run, subject, lastIndex }) => {
                    if (lastIndex !== undefined) re.lastIndex = lastIndex;
                    // the call before can leave such an index too
                    const text =
                        name === 'matchAll' ? String(subject) : subject;
                    if (hasOldBugs && isMishandled(re, name, text))
                        re.lastIndex = 0;
                    return [attempt(() => run(re)), re.lastIndex];
                }),
            };
        });
    return { run, input: { argument, flags, calls } };
};

const checkSet = () => {
    const patterns = Array.from({ length: int(5) }, () => makeWholePattern(2));
    const flags = pick(['', 'i', 'm', 's', 'u', 'gimsuy', 'x']);
    const options = pick([
        undefined,
        { anchor: 'start' },
        { anchor: 'both' },
        { maxMem: 1 << 20 },
        { maxMem: -1 },
    ]);
    const subjects = Array.from({ length: 3 }, makeSubject);
    const run = (Engine) =>
        attempt(() => {
            const set = new Engine.Set(patterns, flags, options);
            return {
                properties: [
                    'source',
                    'sources',
                    'flags',
                    'size',
                    'anchor',
                ].map((name) => set[name]),
                text: String(set),
                results: subjects.map((subject) => [
                    attempt(() => set.match(subject)),
                    attempt(() => set.test(subject)),
                ]),
            };
        });
    return { run, input: { patterns, flags, options, subjects } };
};

// the first items that differ, to keep the report short
const narrow = (a, b) => {
    while (Array.isArray(a) && Array.isArray(b) && a.length === b.length) {
        const index = a.findIndex((item, i) => !isDeepStrictEqual(item, b[i]));
        if (index < 0) break;
        [a, b] = [a[index], b[index]];
    }
    return [a, b];
};

const deadline = Date.now() + Number(options.seconds) * 1000;
let count = 0;
let errors = 0;
while (Date.now() < deadline) {
    names = 0;
    const { run, input } = chance(0.85) ? checkRegExp() : checkSet();
    const theirs = run(Theirs);
    const ours = run(Ours);
    if (!isDeepStrictEqual(ours, theirs)) {
        const { calls = input.subjects, ...rest } = input;
        const report = { ...rest, theirs, ours };
        if (theirs.results && ours.results) {
            const index = theirs.results.findIndex(
                (result, i) => !isDeepStrictEqual(result, ours.results[i]),
            );
            if (index >= 0) {
                report.call = calls[index];
                [report.theirs, report.ours] = narrow(
                    theirs.results[index],
                    ours.results[index],
                );
            }
        }
        console.log(
            `Difference with seed ${options.seed} after ${count} inputs`,
            inspect(report, { depth: 8, maxStringLength: 300 }),
        );
        process.exit(1);
    }
    ++count;
    if (theirs.threw) ++errors;
}
console.log(
    `seed ${options.seed}: ${count} inputs, ${errors} rejected patterns, no differences`,
);
