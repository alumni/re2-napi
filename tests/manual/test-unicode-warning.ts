import t from 'node:assert/strict';
import test from 'node:test';
import { RE2 } from 're2-napi';

// tests
// these tests modify the global state of RE2 and cannot be run in parallel with other tests in the same process

test('test new unicode warnOnce', () => {
    let errorMessage = '';

    const oldConsole = console;
    console = {
        error: (msg: string) => (errorMessage = msg),
    } as unknown as Console;
    RE2.unicodeWarningLevel = 'warnOnce';

    new RE2('.*');
    t.ok(errorMessage);
    errorMessage = '';

    new RE2('.?');
    t.ok(!errorMessage);

    RE2.unicodeWarningLevel = 'warnOnce';
    new RE2('.+');
    t.ok(errorMessage);

    RE2.unicodeWarningLevel = 'nothing';
    console = oldConsole;
});

test('test new unicode warn', () => {
    let errorMessage = '';

    const oldConsole = console;
    console = {
        error: (msg: string) => (errorMessage = msg),
    } as unknown as Console;
    RE2.unicodeWarningLevel = 'warn';

    new RE2('.*');
    t.ok(errorMessage);
    errorMessage = '';

    new RE2('.?');
    t.ok(errorMessage);

    RE2.unicodeWarningLevel = 'nothing';
    console = oldConsole;
});

test('test new unicode throw', () => {
    RE2.unicodeWarningLevel = 'throw';

    try {
        new RE2('.');
        t.fail(); // shouldn't be here
    } catch (e) {
        t.ok(e instanceof SyntaxError);
    }

    RE2.unicodeWarningLevel = 'nothing';
});
