//! The `RE2.Set` class: a match against many patterns at once.

use std::cell::Cell;
use std::ffi::c_void;

use crate::callback;
use crate::engine::{Anchor, RegexSet, SetError, default_max_mem};
use crate::env::EnvData;
use crate::flags::Flags;
use crate::input::{Input, TextBuffer, binary_data, is_binary};
use crate::napi::{
    Call, Env, Error, ILLEGAL_INVOCATION, Kind, Result, Value, Wrapped, accessor, method,
};
use crate::pattern::{escape_source, translate};
use crate::re2::{TextMemory, find_receiver, read_max_mem};
use crate::warning::warn;

pub struct Re2Set {
    set: RegexSet,
    sources: Vec<Vec<u8>>,
    /// The `source` property: all sources with `|` between them.
    combined_source: Vec<u8>,
    flags: Vec<u8>,
    anchor: Anchor,
    max_mem: i64,
    text_memory: TextMemory,
    pattern_memory: i64,
}

impl Wrapped for Re2Set {
    fn release(self, env: Env<'_>) {
        self.text_memory.release(env);
        env.adjust_external_memory(-self.pattern_memory);
    }
}

const NOT_ITERABLE: Error = Error::Type("Expected an iterable of patterns as the 1st argument.");
const BAD_PATTERN: Error = Error::Type(
    "Expected a string, Buffer, TypedArray, DataView, ArrayBuffer, SharedArrayBuffer, RegExp, or \
     RE2 instance in the pattern list.",
);
const BAD_MAX_MEM: Error =
    Error::Type("Invalid maxMem option for RE2.Set: must be a positive integer.");

/// The many compiled patterns of a set outweigh its cache.
const MAX_PATTERNS_SIZE: usize = 1024 * 1024;
const MEMORY_PER_PATTERN_BYTE: usize = 32;

fn is_object(env: Env<'_>, value: Value<'_>) -> Result<bool> {
    Ok(matches!(env.kind(value)?, Kind::Object | Kind::Function))
}

fn read_flags(call: &Call<'_, EnvData>, value: Value<'_>) -> Result<Flags> {
    let env = call.env;
    let flags = if env.kind(value)? == Kind::String {
        Flags::parse_strict(&env.utf8(value)?)
    } else {
        // SAFETY: the bytes are parsed before any JavaScript runs.
        unsafe { binary_data(env, call.data, value) }?.and_then(Flags::parse_strict)
    };
    flags.ok_or(Error::Type("Invalid flags for RE2.Set."))
}

/// Reads the `anchor` option. The options can be just its value.
fn read_anchor<'a>(env: Env<'a>, options: Value<'a>) -> Result<Anchor> {
    const INVALID: Error = Error::Type("Invalid anchor option for RE2.Set.");
    let value = if is_object(env, options)? {
        env.get(options, c"anchor")?
    } else {
        options
    };
    match env.kind(value)? {
        Kind::Undefined | Kind::Null => Ok(Anchor::Unanchored),
        Kind::String => match &env.utf8(value)?[..] {
            b"unanchored" => Ok(Anchor::Unanchored),
            b"start" => Ok(Anchor::Start),
            b"both" => Ok(Anchor::Both),
            _ => Err(INVALID),
        },
        _ => Err(INVALID),
    }
}

/// The flags that a pattern brings along: only `RegExp` and `RE2` objects have them.
fn pattern_flags(call: &Call<'_, EnvData>, value: Value<'_>) -> Result<Option<Flags>> {
    if call.env.kind(value)? != Kind::Object {
        return Ok(None);
    }
    if let Some(re2) = call.env.unwrap(value, &call.data.re2_objects) {
        return Ok(Some(re2.flags.with(Flags::UNICODE)));
    }
    Ok(call.data.helpers.reg_exp_flags(call.env, value)?.map(Flags))
}

/// Returns the text of a pattern, and its `source`.
fn read_pattern(call: &Call<'_, EnvData>, value: Value<'_>) -> Result<(Vec<u8>, Vec<u8>)> {
    let env = call.env;
    let text = match env.kind(value)? {
        Kind::String => env.utf8(value)?,
        Kind::Object => {
            if let Some(re2) = env.unwrap(value, &call.data.re2_objects) {
                return Ok((re2.regex.source.clone(), re2.regex.source.clone()));
            }
            // SAFETY: the bytes are copied before any JavaScript runs.
            let bytes = unsafe { binary_data(env, call.data, value) }?.map(<[u8]>::to_vec);
            if let Some(bytes) = bytes {
                bytes
            } else if call.data.helpers.reg_exp_flags(env, value)?.is_some() {
                call.data.helpers.reg_exp_source(env, value)?
            } else {
                return Err(BAD_PATTERN);
            }
        }
        _ => return Err(BAD_PATTERN),
    };
    let source = escape_source(&text);
    Ok((text, source))
}

fn construct<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    let env = call.env;
    let args = &call.args[..call.count.min(call.args.len())];

    if !call.is_construct_call() {
        let constructor = call.data.set_constructor.get().ok_or(Error::Pending)?;
        return env.construct(env.deref(*constructor)?, args);
    }

    // (patterns), (patterns, flags), (patterns, options), or (patterns, flags, options)
    let (flags_arg, options_arg) = match *args {
        [] => return Err(NOT_ITERABLE),
        [_] => (None, None),
        [_, second, ..] if is_object(env, second)? && !is_binary(env, call.data, second)? => {
            (None, Some(second))
        }
        [_, second] => (Some(second), None),
        [_, second, third, ..] => (Some(second), Some(third)),
    };

    let given_flags = match flags_arg {
        Some(value) => Some(read_flags(call, value)?),
        None => None,
    };
    let (anchor, max_mem) = match options_arg {
        Some(options) => (
            read_anchor(env, options)?,
            read_max_mem(env, options, BAD_MAX_MEM)?,
        ),
        None => (Anchor::Unanchored, 0),
    };

    let list = call.data.helpers.to_list(env, call.args[0])?;
    if env.kind(list)? == Kind::Undefined {
        return Err(NOT_ITERABLE);
    }
    let count = env.array_length(list)?;

    let flags = match given_flags {
        Some(flags) => flags,
        None => {
            const EFFECTIVE: u8 =
                Flags::IGNORE_CASE.0 | Flags::MULTILINE.0 | Flags::DOT_ALL.0 | Flags::UNICODE.0;
            let mut common = None;
            for index in 0..count {
                let flags = env.scoped(|env| pattern_flags(call, env.element(list, index)?))?;
                if let Some(flags) = flags
                    && (common.get_or_insert(flags).0 ^ flags.0) & EFFECTIVE != 0
                {
                    return Err(Error::Type(
                        "All patterns in RE2.Set must use the same flags.",
                    ));
                }
            }
            common.unwrap_or_default()
        }
    };

    if !flags.has(Flags::UNICODE) {
        warn(env, "RE2.Set")?;
    }

    let mut set = RegexSet::new(&flags.options(max_mem), anchor);
    let mut sources = Vec::with_capacity(count as usize);
    let mut patterns_size = 0;
    for index in 0..count {
        let (text, source) = env.scoped(|env| read_pattern(call, env.element(list, index)?))?;
        let translated = translate(&text, flags.has(Flags::MULTILINE));
        set.add(translated.as_deref().unwrap_or(&text))
            .map_err(|error| {
                Error::Syntax(if error.is_empty() {
                    b"Invalid pattern in RE2.Set.".to_vec()
                } else {
                    error
                })
            })?;
        patterns_size += translated.as_ref().unwrap_or(&text).len();
        sources.push(source);
    }
    if !set.compile() {
        return Err(Error::Generic(b"RE2.Set could not be compiled.".to_vec()));
    }

    let pattern_memory = (patterns_size.min(MAX_PATTERNS_SIZE) * MEMORY_PER_PATTERN_BYTE) as i64;
    let native = Re2Set {
        text_memory: TextMemory::default(),
        pattern_memory,
        set,
        combined_source: if sources.is_empty() {
            b"(?:)".to_vec()
        } else {
            sources.join(&b'|')
        },
        sources,
        flags: flags.letters(),
        anchor,
        max_mem: if max_mem == 0 {
            default_max_mem()
        } else {
            max_mem
        },
    };
    env.wrap(call.this, native, &call.data.set_objects)?;
    env.adjust_external_memory(pattern_memory);
    Ok(call.this)
}

fn receiver<'a>(call: &Call<'a, EnvData>) -> Result<&'a Re2Set> {
    call.env
        .unwrap(call.this, &call.data.set_objects)
        .ok_or(ILLEGAL_INVOCATION)
}

fn match_error(error: SetError) -> Error {
    let text: &[u8] = match error {
        SetError::OutOfMemory => b"RE2.Set matching failed: out of memory.",
        SetError::Inconsistent => b"RE2.Set matching failed: inconsistent result.",
        SetError::NotCompiled => b"RE2.Set matching failed: set is not compiled.",
        SetError::Unknown => b"RE2.Set matching failed.",
    };
    Error::Generic(text.to_vec())
}

fn test<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    let env = call.env;
    let set = receiver(call)?;
    let mut buffer = TextBuffer::new();
    // SAFETY: no JavaScript runs while the input is in use.
    let input = unsafe { Input::read(env, call.data, call.args[0], &Cell::new(0), &mut buffer) }?;
    set.text_memory.report(env, input.subject().bytes.len());
    let found = set.set.is_match(input.subject().bytes);
    env.boolean(found.map_err(match_error)?)
}

/// Returns the indices of the patterns that match.
fn r#match<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    let env = call.env;
    let set = receiver(call)?;
    let mut buffer = TextBuffer::new();
    // SAFETY: no JavaScript runs while the input is in use.
    let input = unsafe { Input::read(env, call.data, call.args[0], &Cell::new(0), &mut buffer) }?;
    set.text_memory.report(env, input.subject().bytes.len());
    let found = set
        .set
        .matches(input.subject().bytes)
        .map_err(match_error)?;
    call.data
        .helpers
        .list(env, found.len(), |env, index| env.int(found[index]))
}

fn to_string<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    let set = receiver(call)?;
    let text = [b"/", &set.combined_source[..], b"/", &set.flags].concat();
    call.env.string(&text)
}

// `RE2.Set.prototype` has no native part: its properties are undefined

fn get_flags<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    match find_receiver(call, &call.data.set_objects)? {
        Some(set) => call.env.string(&set.flags),
        None => call.env.undefined(),
    }
}

fn get_source<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    match find_receiver(call, &call.data.set_objects)? {
        Some(set) => call.env.string(&set.combined_source),
        None => call.env.undefined(),
    }
}

fn get_sources<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    match find_receiver(call, &call.data.set_objects)? {
        Some(set) => call
            .data
            .helpers
            .list(call.env, set.sources.len(), |env, index| {
                env.string(&set.sources[index])
            }),
        None => call.env.undefined(),
    }
}

fn get_size<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    match find_receiver(call, &call.data.set_objects)? {
        Some(set) => call.env.size(set.sources.len()),
        None => call.env.undefined(),
    }
}

fn get_anchor<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    match find_receiver(call, &call.data.set_objects)? {
        Some(set) => call.env.string(match set.anchor {
            Anchor::Unanchored => b"unanchored",
            Anchor::Start => b"start",
            Anchor::Both => b"both",
        }),
        None => call.env.undefined(),
    }
}

fn get_max_mem<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    match find_receiver(call, &call.data.set_objects)? {
        Some(set) => call.env.number(set.max_mem as f64),
        None => call.env.undefined(),
    }
}

pub fn define_class(env: Env<'_>, data: *mut c_void) -> Result<Value<'_>> {
    let property = |name, getter| accessor(name, getter, None, data);
    env.class(
        c"RE2Set",
        callback!(construct),
        data,
        &[
            method(c"test", callback!(test), data),
            method(c"match", callback!(r#match), data),
            method(c"toString", callback!(to_string), data),
            property(c"flags", callback!(get_flags)),
            property(c"sources", callback!(get_sources)),
            property(c"source", callback!(get_source)),
            property(c"size", callback!(get_size)),
            property(c"anchor", callback!(get_anchor)),
            property(c"maxMem", callback!(get_max_mem)),
        ],
    )
}
