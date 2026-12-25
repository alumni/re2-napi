//! The `RE2` constructor.

use std::collections::HashSet;

use super::Re2;
use crate::engine::Regex;
use crate::env::EnvData;
use crate::flags::Flags;
use crate::input::binary_data;
use crate::napi::{Call, Error, Kind, Result, Value};
use crate::pattern::{escape_source, translate};
use crate::warning::warn;

/// A pattern argument.
struct Pattern {
    text: Vec<u8>,
    /// The `source` property.
    source: Vec<u8>,
    /// Flags that come with the pattern.
    flags: Flags,
    /// The text is already in the syntax of RE2.
    is_translated: bool,
}

impl Pattern {
    fn new(text: Vec<u8>, flags: Flags) -> Self {
        Pattern {
            source: escape_source(&text),
            text,
            flags,
            is_translated: false,
        }
    }

    fn read(call: &Call<'_, EnvData>, value: Value<'_>) -> Result<Option<Pattern>> {
        let env = call.env;
        Ok(match env.kind(value)? {
            Kind::String => Some(Pattern::new(env.utf8(value)?, Flags::default())),
            // `RegExp` converts any value, but others than numbers are more likely a mistake
            Kind::Number => {
                let text = env.utf8(env.coerce_to_string(value)?)?;
                Some(Pattern::new(text, Flags::default()))
            }
            Kind::Object => {
                if let Some(re2) = env.unwrap(value, &call.data.re2_objects) {
                    Some(Pattern {
                        text: re2.regex.pattern(),
                        source: re2.source.clone(),
                        flags: re2.flags.with(Flags::UNICODE),
                        is_translated: true,
                    })
                } else if let Some(bytes) = {
                    // SAFETY: the bytes are copied before any JavaScript runs.
                    unsafe { binary_data(env, call.data, value) }?.map(<[u8]>::to_vec)
                } {
                    Some(Pattern::new(bytes, Flags::default()))
                } else if let Some(flags) = call.data.helpers.reg_exp_flags(env, value)? {
                    let source = call.data.helpers.reg_exp_source(env, value)?;
                    Some(Pattern::new(source, Flags(flags)))
                } else {
                    None
                }
            }
            _ => None,
        })
    }
}

fn read_flags(call: &Call<'_, EnvData>, value: Value<'_>) -> Result<Flags> {
    let env = call.env;
    if env.kind(value)? == Kind::String {
        return Ok(Flags::parse(&env.utf8(value)?));
    }
    // SAFETY: the bytes are parsed before any JavaScript runs.
    let bytes = unsafe { binary_data(env, call.data, value) }?;
    Ok(Flags::parse(bytes.unwrap_or_default()))
}

pub fn construct<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    let env = call.env;
    let args = &call.args[..call.count.min(call.args.len())];

    if !call.is_construct_call() {
        let constructor = call.data.constructor.get().ok_or(Error::Pending)?;
        return env.construct(env.deref(*constructor)?, args);
    }

    // any second argument, even undefined, replaces the flags of the pattern
    let flags = match args.get(1) {
        Some(&value) => Some(read_flags(call, value)?),
        None => None,
    };

    let pattern = Pattern::read(call, call.args[0])?.ok_or(Error::Type(
        "Expected string, Buffer, TypedArray, DataView, ArrayBuffer, SharedArrayBuffer, RegExp, \
         or RE2 as the 1st argument.",
    ))?;
    let flags = flags.unwrap_or(pattern.flags);

    if !flags.has(Flags::UNICODE) {
        warn(env, "the RE2 constructor")?;
    }

    let translated = if pattern.is_translated {
        None
    } else {
        translate(&pattern.text, flags.has(Flags::MULTILINE))
    };
    let regex = Regex::new(
        translated.as_deref().unwrap_or(&pattern.text),
        &flags.options(0),
    )
    .map_err(Error::Syntax)?;

    let mut names = HashSet::new();
    if !regex.names.iter().all(|(name, _)| names.insert(name)) {
        return Err(Error::Syntax(b"duplicate capture group name".to_vec()));
    }

    let native = Re2::new(regex, pattern.source, flags);
    env.wrap(call.this, native, &call.data.re2_objects)?;
    Ok(call.this)
}
