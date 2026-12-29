// A C interface to re2::RE2 and re2::RE2::Set for src/ffi.rs.
// Nothing here throws: a C++ exception must not unwind into Rust.

#pragma once

#include <cstddef>
#include <cstdint>

namespace re2 {
class RE2;
}
struct ReSet;

extern "C" {

struct ReOptions {
    bool case_sensitive;
    bool one_line;
    bool dot_nl;
    int64_t max_mem; // 0: the default of RE2
};

// Byte offsets in the text. A group that did not participate has start == SIZE_MAX.
struct ReSpan {
    size_t start;
    size_t end;
};

struct ReBytes {
    const char *data;
    size_t size;
};

typedef void (*ReNameVisitor)(void *context, const char *name, size_t size, int index);

re2::RE2 *re_new(const char *pattern, size_t size, const ReOptions *options) noexcept;
void re_delete(re2::RE2 *re) noexcept;
bool re_ok(const re2::RE2 *re) noexcept;
ReBytes re_error(const re2::RE2 *re) noexcept;
ReBytes re_pattern(const re2::RE2 *re) noexcept;
int re_group_count(const re2::RE2 *re) noexcept;
// the number of instructions of the compiled pattern
int re_program_size(const re2::RE2 *re) noexcept;
// in the order of group indices
void re_group_names(const re2::RE2 *re, ReNameVisitor visit, void *context) noexcept;
// anchor: 0 unanchored, 1 start, 2 both
bool re_match(const re2::RE2 *re, const char *text, size_t size, size_t start, int anchor, ReSpan *spans, size_t count) noexcept;

typedef void (*ReMatchVisitor)(void *context, const int *indices, size_t count);
typedef void (*ReErrorVisitor)(void *context, const char *message, size_t size);

ReSet *re_set_new(const ReOptions *options, int anchor) noexcept;
void re_set_delete(ReSet *set) noexcept;
bool re_set_add(ReSet *set, const char *pattern, size_t size, ReErrorVisitor on_error, void *context) noexcept;
bool re_set_compile(ReSet *set) noexcept;
// visit may be null when only the answer matters. error receives RE2::Set::ErrorKind.
bool re_set_match(const ReSet *set, const char *text, size_t size, ReMatchVisitor visit, void *context, int *error) noexcept;
int64_t re_default_max_mem() noexcept;

}
