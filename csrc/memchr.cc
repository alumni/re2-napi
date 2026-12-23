// memchr() for WebAssembly. RE2 spends most of a search for a literal in it, and the one in the C
// library does not use vector instructions. The linker takes this one, because it comes first.

#include <cstddef>

#include <wasm_simd128.h>

extern "C" void *memchr(const void *data, int ch, size_t size)
{
    constexpr size_t kStep = sizeof(v128_t);
    const auto *at = static_cast<const unsigned char *>(data);
    const auto wanted = static_cast<unsigned char>(ch);
    const v128_t pattern = wasm_u8x16_splat(wanted);

    for (; size >= kStep; at += kStep, size -= kStep)
    {
        const v128_t equal = wasm_i8x16_eq(wasm_v128_load(at), pattern);
        if (wasm_v128_any_true(equal))
        {
            return const_cast<unsigned char *>(at + __builtin_ctz(wasm_i8x16_bitmask(equal)));
        }
    }
    for (; size; ++at, --size)
    {
        if (*at == wanted)
        {
            return const_cast<unsigned char *>(at);
        }
    }
    return nullptr;
}
