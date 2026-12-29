//! The `RE2` constructor.

use std::collections::HashSet;
use std::rc::Rc;

use super::{Compiled, Re2};
use crate::engine::Regex;
use crate::env::EnvData;
use crate::flags::Flags;
use crate::input::binary_data;
use crate::napi::{Call, Env, Error, Kind, Result, Value};
use crate::pattern::{escape_source, translate};
use crate::warning::warn;

enum Text {
    New(Vec<u8>),
    /// Of an `RE2` pattern, with the flags that it was made with.
    Compiled(Rc<Compiled>, Flags),
}

/// A pattern argument.
struct Pattern {
    text: Text,
    /// Flags that come with the pattern.
    flags: Flags,
    /// The `maxMem` option of an `RE2` pattern, else 0.
    max_mem: i64,
}

impl Pattern {
    fn new(text: Vec<u8>, flags: Flags) -> Self {
        Pattern {
            text: Text::New(text),
            flags,
            max_mem: 0,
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
                        text: Text::Compiled(re2.regex.clone(), re2.flags),
                        flags: re2.flags.with(Flags::UNICODE),
                        max_mem: re2.max_mem,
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

const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;

/// Reads the `maxMem` option; 0 stands for the default.
pub fn read_max_mem<'a>(env: Env<'a>, options: Value<'a>, invalid: Error) -> Result<i64> {
    if !matches!(env.kind(options)?, Kind::Object | Kind::Function) {
        return Ok(0);
    }
    let value = env.get(options, c"maxMem")?;
    match env.kind(value)? {
        Kind::Undefined | Kind::Null => Ok(0),
        Kind::Number => {
            let number = env.as_number(value)?;
            if (1.0..=MAX_SAFE_INTEGER).contains(&number) && number.fract() == 0.0 {
                Ok(number as i64)
            } else {
                Err(invalid)
            }
        }
        _ => Err(invalid),
    }
}

fn compile(text: &[u8], source: Vec<u8>, flags: Flags, max_mem: i64) -> Result<Compiled> {
    let translated = translate(text, flags.has(Flags::MULTILINE));
    let regex = Regex::new(
        translated.as_deref().unwrap_or(text),
        &flags.options(max_mem),
    )
    .map_err(Error::Syntax)?;

    let mut names = HashSet::new();
    if !regex.names.iter().all(|(name, _)| names.insert(name)) {
        return Err(Error::Syntax(b"duplicate capture group name".to_vec()));
    }
    Ok(Compiled::new(regex, source))
}

pub fn construct<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    let env = call.env;
    let args = &call.args[..call.count.min(call.args.len())];

    if !call.is_construct_call() {
        let constructor = call.data.constructor.get().ok_or(Error::Pending)?;
        return env.construct(env.deref(*constructor)?, args);
    }

    // a second argument replaces the flags of the pattern, except `undefined`, as in `RegExp`
    let flags = match args.get(1) {
        Some(&value) if env.kind(value)? != Kind::Undefined => Some(read_flags(call, value)?),
        _ => None,
    };
    // before the pattern is read: a getter of the options can run JavaScript
    let max_mem = match args.get(2) {
        Some(&options) => read_max_mem(
            env,
            options,
            Error::Type("Invalid maxMem option for RE2: must be a positive integer."),
        )?,
        None => 0,
    };

    let pattern = Pattern::read(call, call.args[0])?.ok_or(Error::Type(
        "Expected string, Buffer, TypedArray, DataView, ArrayBuffer, SharedArrayBuffer, RegExp, \
         or RE2 as the 1st argument.",
    ))?;
    let flags = flags.unwrap_or(pattern.flags);

    if !flags.has(Flags::UNICODE) {
        warn(env, "the RE2 constructor")?;
    }

    let max_mem = if max_mem == 0 {
        pattern.max_mem
    } else {
        max_mem
    };

    // the g, y, and d flags do not change the compiled pattern
    const COMPILED: u8 = Flags::IGNORE_CASE.0 | Flags::MULTILINE.0 | Flags::DOT_ALL.0;
    let (compiled, program_memory) = match pattern.text {
        Text::Compiled(compiled, original)
            if max_mem == pattern.max_mem && (original.0 ^ flags.0) & COMPILED == 0 =>
        {
            (compiled, 0)
        }
        text => {
            let compiled = match &text {
                Text::New(text) => compile(text, escape_source(text), flags, max_mem)?,
                // not the translated pattern: it includes the m flag of the original
                Text::Compiled(original, _) => {
                    compile(&original.source, original.source.clone(), flags, max_mem)?
                }
            };
            let program_memory = compiled.program_memory;
            (Rc::new(compiled), program_memory)
        }
    };

    let native = Re2::new(compiled, flags, max_mem);
    env.wrap(call.this, native, &call.data.re2_objects)?;
    if program_memory > 0 {
        env.adjust_external_memory(program_memory);
    }
    Ok(call.this)
}
