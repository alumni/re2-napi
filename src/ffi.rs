//! Declarations of the C shim in `csrc/shim.h`.

use std::ffi::{c_char, c_int, c_void};

#[repr(C)]
pub struct Re2Handle {
    _opaque: [u8; 0],
}

#[repr(C)]
pub struct SetHandle {
    _opaque: [u8; 0],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Options {
    pub case_sensitive: bool,
    pub one_line: bool,
    pub dot_nl: bool,
    /// 0 means the default of RE2.
    pub max_mem: i64,
}

/// Byte offsets of a group in the text; `start == usize::MAX` if it did not participate.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

#[repr(C)]
pub struct Bytes {
    pub data: *const c_char,
    pub size: usize,
}

pub type NameVisitor = unsafe extern "C" fn(*mut c_void, *const c_char, usize, c_int);
pub type MatchVisitor = unsafe extern "C" fn(*mut c_void, *const c_int, usize);
pub type ErrorVisitor = unsafe extern "C" fn(*mut c_void, *const c_char, usize);

unsafe extern "C" {
    pub fn re_new(pattern: *const c_char, size: usize, options: *const Options) -> *mut Re2Handle;
    pub fn re_delete(re: *mut Re2Handle);
    pub fn re_ok(re: *const Re2Handle) -> bool;
    pub fn re_error(re: *const Re2Handle) -> Bytes;
    pub fn re_pattern(re: *const Re2Handle) -> Bytes;
    pub fn re_group_count(re: *const Re2Handle) -> c_int;
    pub fn re_program_size(re: *const Re2Handle) -> c_int;
    pub fn re_group_names(re: *const Re2Handle, visit: NameVisitor, context: *mut c_void);
    pub fn re_match(
        re: *const Re2Handle,
        text: *const c_char,
        size: usize,
        start: usize,
        anchor: c_int,
        spans: *mut Span,
        count: usize,
    ) -> bool;

    pub fn re_set_new(options: *const Options, anchor: c_int) -> *mut SetHandle;
    pub fn re_set_delete(set: *mut SetHandle);
    pub fn re_set_add(
        set: *mut SetHandle,
        pattern: *const c_char,
        size: usize,
        on_error: ErrorVisitor,
        context: *mut c_void,
    ) -> bool;
    pub fn re_set_compile(set: *mut SetHandle) -> bool;
    pub fn re_set_match(
        set: *const SetHandle,
        text: *const c_char,
        size: usize,
        visit: Option<MatchVisitor>,
        context: *mut c_void,
        error: *mut c_int,
    ) -> bool;
    pub fn re_default_max_mem() -> i64;
}
