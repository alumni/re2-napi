//! Properties of `RE2` objects, and `toString()`.

use super::receiver;
use crate::env::EnvData;
use crate::flags::Flags;
use crate::napi::{Call, Error, Kind, Registry, Result, Value, Wrapped};

/// The native object of the receiver, or of the closest prototype that has one: these are
/// inherited properties. `None` for `RE2.prototype` itself.
pub fn find_receiver<'a, T: Wrapped>(
    call: &Call<'a, EnvData>,
    registry: &Registry<T>,
) -> Result<Option<&'a T>> {
    let env = call.env;
    let mut object = call.this;
    loop {
        if let Some(native) = env.unwrap(object, registry) {
            return Ok(Some(native));
        }
        if !matches!(env.kind(object)?, Kind::Object | Kind::Function) {
            return Ok(None);
        }
        object = env.prototype(object)?;
    }
}

pub fn to_string<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    let re2 = receiver(call)?;
    let text = [b"/", &re2.regex.source[..], b"/", &re2.flags.letters()].concat();
    call.env.string(&text)
}

pub fn get_source<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    match find_receiver(call, &call.data.re2_objects)? {
        Some(re2) => call.env.string(&re2.regex.source),
        None => call.env.string(b"(?:)"),
    }
}

/// `internalSource`: the pattern as RE2 sees it.
pub fn get_internal_source<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    match find_receiver(call, &call.data.re2_objects)? {
        Some(re2) => call.env.string(&re2.regex.pattern()),
        None => call.env.undefined(),
    }
}

/// `groupNames`: the name of each group, empty for the whole match and for groups without one.
pub fn get_group_names<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    let Some(re2) = find_receiver(call, &call.data.re2_objects)? else {
        return call.env.undefined();
    };
    let mut names = vec![&b""[..]; re2.regex.group_count() + 1];
    for (name, group) in &re2.regex.names {
        names[*group] = name;
    }
    call.data
        .helpers
        .list(call.env, names.len(), |env, group| env.string(names[group]))
}

pub fn get_flags<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    match find_receiver(call, &call.data.re2_objects)? {
        Some(re2) => call.env.string(&re2.flags.letters()),
        None => call.env.string(b""),
    }
}

fn get_flag<'a>(call: &Call<'a, EnvData>, flag: Flags) -> Result<Value<'a>> {
    match find_receiver(call, &call.data.re2_objects)? {
        Some(re2) => call.env.boolean(re2.flags.has(flag)),
        None => call.env.undefined(),
    }
}

pub fn get_global<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    get_flag(call, Flags::GLOBAL)
}

pub fn get_ignore_case<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    get_flag(call, Flags::IGNORE_CASE)
}

pub fn get_multiline<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    get_flag(call, Flags::MULTILINE)
}

pub fn get_dot_all<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    get_flag(call, Flags::DOT_ALL)
}

pub fn get_sticky<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    get_flag(call, Flags::STICKY)
}

pub fn get_has_indices<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    get_flag(call, Flags::HAS_INDICES)
}

/// RE2 always works in Unicode mode.
pub fn get_unicode<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    match find_receiver(call, &call.data.re2_objects)? {
        Some(_) => call.env.boolean(true),
        None => call.env.undefined(),
    }
}

pub fn get_last_index<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    match find_receiver(call, &call.data.re2_objects)? {
        Some(re2) => call.env.size(re2.last_index.get()),
        None => call.env.undefined(),
    }
}

const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;

/// Ignores anything but numbers. A negative number and `NaN` count as 0.
pub fn set_last_index<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    let re2 = find_receiver(call, &call.data.re2_objects)?.ok_or(Error::Type(
        "Cannot set lastIndex of an invalid RE2 object.",
    ))?;
    if call.env.kind(call.args[0])? == Kind::Number {
        // a buffer can be longer than 2 GiB, so an `i32` is too small
        let index = call.env.as_number(call.args[0])?;
        re2.last_index
            .set(index.clamp(0.0, MAX_SAFE_INTEGER) as usize);
    }
    call.env.undefined()
}
