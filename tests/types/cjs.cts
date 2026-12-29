// The types for `require()`. ./esm.ts tests the rest of them.

import RE2 = require('re2-napi');
import type { RE2BinaryInput, RE2Set, RE2SetOptions } from 're2-napi';

function assertType<T>(_val: T) {}

const re = new RE2('a', 'u');
assertType<RE2>(re);
assertType<RE2.RE2>(re);
assertType<RegExpExecArray | null>(re.exec('a'));
assertType<typeof RE2>(RE2.RE2);
assertType<RE2>(RE2('a'));

const options: RE2SetOptions = { anchor: 'start' };
assertType<RE2Set>(new RE2.Set(['a'], options));
assertType<RE2.RE2Set>(new RE2.Set(['a']));
assertType<RE2BinaryInput>(Buffer.from('a'));
