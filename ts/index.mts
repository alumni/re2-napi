// The entry point for `import`.

import { createRequire } from 'node:module';
import { load } from './load.js';
import { createRE2 } from './re2.js';
import type * as types from './types.js';

export type * from './types.js';

export const RE2: types.RE2Constructor = createRE2(
    load(createRequire(import.meta.url)),
);
export type RE2 = types.RE2;
export default RE2;
