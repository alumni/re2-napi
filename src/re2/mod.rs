//! The `RE2` class.

mod accessors;
mod construct;
mod exec;
mod r#match;
mod offsets;
mod replace;
mod split;

pub use accessors::find_receiver;
pub use construct::read_max_mem;

use std::cell::Cell;
use std::ffi::c_void;
use std::ops::Deref;
use std::rc::Rc;

use crate::callback;
use crate::engine::{Regex, Span};
use crate::env::EnvData;
use crate::flags::Flags;
use crate::napi::{
    Call, Env, ILLEGAL_INVOCATION, Reference, Result, Value, Wrapped, accessor, method,
};
use crate::text::Subject;

/// The native part of an `RE2` object.
///
/// JavaScript that runs inside a method can call other methods of the same object, so all state
/// is in cells and nobody holds a mutable reference.
pub struct Re2 {
    pub regex: Rc<Compiled>,
    pub flags: Flags,
    pub last_index: Cell<usize>,
    groups_maker: Cell<Option<Reference>>,
    /// The `maxMem` option; 0 stands for the default.
    pub max_mem: i64,
}

const MAX_TEXT: usize = 64 * 1024;
const CACHE_PER_BYTE: usize = 4;
/// A smaller program is not worth the time of a call to the engine.
const LARGE_PROGRAM: usize = 512;
const MAX_PROGRAM: usize = 16 * 1024;
const MEMORY_PER_INSTRUCTION: usize = 64;

/// Tells the engine about the DFA cache of RE2, so it collects dropped objects sooner. RE2 has no
/// public API for the size of that cache, which grows only while it scans, so the longest text
/// stands in for it.
#[derive(Default)]
pub struct TextMemory {
    /// The longest text so far, up to `MAX_TEXT`.
    longest: Cell<usize>,
}

impl TextMemory {
    #[inline]
    pub fn report(&self, env: Env<'_>, size: usize) {
        let size = size.min(MAX_TEXT);
        let longest = self.longest.get();
        if size > longest {
            self.longest.set(size);
            env.adjust_external_memory(((size - longest) * CACHE_PER_BYTE) as i64);
        }
    }

    pub fn release(&self, env: Env<'_>) {
        let longest = self.longest.get();
        if longest > 0 {
            env.adjust_external_memory(-((longest * CACHE_PER_BYTE) as i64));
        }
    }
}

/// A compiled pattern. Copies of an object share it: RE2 is immutable, apart from its own cache.
/// All that grows with the pattern is here, because the engine is not told about the copies.
pub struct Compiled {
    regex: Regex,
    /// The `source` property.
    pub source: Vec<u8>,
    /// Of the cache, which is shared too.
    text_memory: TextMemory,
    program_memory: i64,
}

impl Compiled {
    fn new(regex: Regex, source: Vec<u8>) -> Self {
        let size = regex.program_size();
        let program_memory = if size < LARGE_PROGRAM {
            0
        } else {
            (size.min(MAX_PROGRAM) * MEMORY_PER_INSTRUCTION) as i64
        };
        Compiled {
            regex,
            source,
            text_memory: TextMemory::default(),
            program_memory,
        }
    }
}

impl Deref for Compiled {
    type Target = Regex;

    #[inline]
    fn deref(&self) -> &Regex {
        &self.regex
    }
}

impl Re2 {
    fn new(regex: Rc<Compiled>, flags: Flags, max_mem: i64) -> Self {
        Re2 {
            regex,
            flags,
            last_index: Cell::new(0),
            groups_maker: Cell::new(None),
            max_mem,
        }
    }

    #[inline]
    fn report_text(&self, env: Env<'_>, size: usize) {
        self.regex.text_memory.report(env, size);
    }

    #[inline]
    fn is_global_or_sticky(&self) -> bool {
        self.flags.has(Flags::GLOBAL.with(Flags::STICKY))
    }

    /// The function that makes `groups` objects, or `undefined` without named groups.
    fn groups_maker<'a>(&self, env: Env<'a>, data: &EnvData) -> Result<Value<'a>> {
        if self.regex.names.is_empty() {
            return env.undefined();
        }
        if let Some(reference) = self.groups_maker.get() {
            return env.deref(reference);
        }
        let maker = data.helpers.groups_maker(env, &self.regex.names)?;
        self.groups_maker.set(Some(env.reference(maker)?));
        Ok(maker)
    }
}

impl Wrapped for Re2 {
    fn release(self, env: Env<'_>) {
        if let Some(reference) = self.groups_maker.get() {
            env.release(reference);
        }
        // the last object of a pattern
        if let Some(compiled) = Rc::into_inner(self.regex) {
            compiled.text_memory.release(env);
            if compiled.program_memory > 0 {
                env.adjust_external_memory(-compiled.program_memory);
            }
        }
    }
}

/// The object of a method call.
#[inline]
fn receiver<'a>(call: &Call<'a, EnvData>) -> Result<&'a Re2> {
    call.env
        .unwrap(call.this, &call.data.re2_objects)
        .ok_or(ILLEGAL_INVOCATION)
}

/// Space for groups: on the stack if there are few.
struct Spans {
    inline: [Span; 8],
    heap: Vec<Span>,
    count: usize,
}

impl Spans {
    #[inline]
    fn new(count: usize) -> Self {
        Spans {
            inline: [Span::UNMATCHED; 8],
            heap: if count > 8 {
                vec![Span::UNMATCHED; count]
            } else {
                Vec::new()
            },
            count,
        }
    }

    #[inline]
    fn as_mut(&mut self) -> &mut [Span] {
        if self.count > self.inline.len() {
            &mut self.heap
        } else {
            &mut self.inline[..self.count]
        }
    }
}

/// A captured group as a string or a `Buffer`, `undefined` if it did not participate.
#[inline]
fn capture<'a>(env: Env<'a>, subject: Subject<'_>, span: Span) -> Result<Value<'a>> {
    match span.of(subject.bytes) {
        Some(bytes) => piece(env, subject, bytes),
        None => env.undefined(),
    }
}

/// A part of the subject in the type of the subject.
#[inline]
fn piece<'a>(env: Env<'a>, subject: Subject<'_>, bytes: &[u8]) -> Result<Value<'a>> {
    if subject.is_buffer {
        env.buffer(bytes)
    } else {
        env.string_with(bytes, subject.is_ascii)
    }
}

pub fn define_class(env: Env<'_>, data: *mut c_void) -> Result<Value<'_>> {
    use accessors::{
        get_dot_all, get_flags, get_global, get_group_names, get_has_indices, get_ignore_case,
        get_internal_source, get_last_index, get_multiline, get_source, get_sticky, get_unicode,
        set_last_index, to_string,
    };
    let property = |name, getter| accessor(name, getter, None, data);
    env.class(
        c"RE2",
        callback!(construct::construct),
        data,
        &[
            method(c"toString", callback!(to_string), data),
            method(c"exec", callback!(exec::exec), data),
            method(c"test", callback!(exec::test), data),
            method(c"match", callback!(r#match::r#match), data),
            method(c"offsets", callback!(offsets::offsets), data),
            method(c"replace", callback!(replace::replace), data),
            method(c"search", callback!(exec::search), data),
            method(c"split", callback!(split::split), data),
            property(c"source", callback!(get_source)),
            property(c"flags", callback!(get_flags)),
            property(c"global", callback!(get_global)),
            property(c"ignoreCase", callback!(get_ignore_case)),
            property(c"multiline", callback!(get_multiline)),
            property(c"dotAll", callback!(get_dot_all)),
            property(c"unicode", callback!(get_unicode)),
            property(c"sticky", callback!(get_sticky)),
            property(c"hasIndices", callback!(get_has_indices)),
            property(c"internalSource", callback!(get_internal_source)),
            property(c"groupNames", callback!(get_group_names)),
            accessor(
                c"lastIndex",
                callback!(get_last_index),
                callback!(set_last_index),
                data,
            ),
        ],
    )
}
