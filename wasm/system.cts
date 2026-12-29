import fs = require('node:fs');
import crypto = require('node:crypto');

// error numbers of WASI
const SUCCESS = 0;
const BAD_FILE = 8;
const NOT_SUPPORTED = 52;

// The system calls that the C++ library needs. RE2 does no input or output, so this is enough,
// and it does not need `node:wasi`, which prints a warning.
const createSystem = (memory: WebAssembly.Memory) => {
    const view = () => new DataView(memory.buffer);
    return {
        random_get: (pointer: number, size: number) => {
            const bytes = new Uint8Array(memory.buffer, pointer, size);
            for (let i = 0; i < size; i += 65536) {
                crypto.webcrypto.getRandomValues(bytes.subarray(i, i + 65536));
            }
            return SUCCESS;
        },
        clock_time_get: (id: number, _precision: bigint, pointer: number) => {
            const time =
                id === 0
                    ? BigInt(Date.now()) * 1000000n
                    : BigInt(Math.round(performance.now() * 1e6));
            view().setBigUint64(pointer, time, true);
            return SUCCESS;
        },
        environ_sizes_get: (count: number, size: number) => {
            view().setUint32(count, 0, true);
            view().setUint32(size, 0, true);
            return SUCCESS;
        },
        environ_get: () => SUCCESS,
        sched_yield: () => SUCCESS,
        // only the message of a crash gets here
        fd_write: (
            file: number,
            chunks: number,
            count: number,
            written: number,
        ) => {
            if (file !== 1 && file !== 2) {
                return BAD_FILE;
            }
            let size = 0;
            for (let i = 0; i < count; ++i) {
                const pointer = view().getUint32(chunks + i * 8, true);
                const length = view().getUint32(chunks + i * 8 + 4, true);
                fs.writeSync(
                    file,
                    new Uint8Array(memory.buffer, pointer, length),
                );
                size += length;
            }
            view().setUint32(written, size, true);
            return SUCCESS;
        },
        proc_exit: (code: number) => {
            throw new Error(`re2-napi: WebAssembly exited with code ${code}`);
        },
        fd_prestat_get: () => BAD_FILE,
        fd_prestat_dir_name: () => BAD_FILE,
        fd_close: () => BAD_FILE,
        fd_fdstat_get: () => BAD_FILE,
        fd_pread: () => BAD_FILE,
        fd_seek: () => BAD_FILE,
        poll_oneoff: () => NOT_SUPPORTED,
    };
};

export = createSystem;
