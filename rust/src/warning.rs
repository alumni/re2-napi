//! Warnings about patterns without the `u` flag.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use crate::env::EnvData;
use crate::napi::{Call, Env, Error, Kind, Result, Value};

const LEVELS: [&str; 4] = ["nothing", "warnOnce", "warn", "throw"];
const WARN_ONCE: u8 = 1;
const WARN: u8 = 2;
const THROW: u8 = 3;

// one level for the whole process, workers included
static LEVEL: AtomicU8 = AtomicU8::new(0);
static ALREADY_WARNED: AtomicBool = AtomicBool::new(false);

/// `RE2.unicodeWarningLevel`
pub fn get_level<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    let level = LEVELS[LEVEL.load(Ordering::SeqCst) as usize];
    call.env.string(level.as_bytes())
}

/// Ignores unknown values.
pub fn set_level<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    let env = call.env;
    if env.kind(call.args[0])? == Kind::String {
        let name = env.utf8(call.args[0])?;
        if let Some(level) = LEVELS.iter().position(|level| level.as_bytes() == name) {
            LEVEL.store(level as u8, Ordering::SeqCst);
            if level as u8 == WARN_ONCE {
                ALREADY_WARNED.store(false, Ordering::SeqCst);
            }
        }
    }
    env.undefined()
}

/// Warns or fails, as the level tells. `callee` is what gets called without the flag. It can run
/// JavaScript.
pub fn warn(env: Env<'_>, callee: &str) -> Result<()> {
    let level = LEVEL.load(Ordering::SeqCst);
    let message = || {
        format!(
            "BMP patterns aren't supported by node-re2. An implicit \"u\" flag is assumed by \
             {callee}. In a future major version, calling {callee} without the \"u\" flag may \
             become forbidden, or cause a different behavior. Please see \
             https://github.com/uhop/node-re2/issues/21 for more information."
        )
    };
    match level {
        THROW => Err(Error::Syntax(message().into_bytes())),
        WARN => print(env, &message()),
        WARN_ONCE if !ALREADY_WARNED.swap(true, Ordering::SeqCst) => print(env, &message()),
        _ => Ok(()),
    }
}

/// Calls `console.error()` if there is one.
fn print(env: Env<'_>, message: &str) -> Result<()> {
    let console = env.get(env.global()?, c"console")?;
    if matches!(env.kind(console)?, Kind::Undefined | Kind::Null) {
        return Ok(());
    }
    let error = env.get(console, c"error")?;
    if env.kind(error)? == Kind::Function {
        let text = env.string(format!("DeprecationWarning: {message}").as_bytes())?;
        env.call(console, error, &[text])?;
    }
    Ok(())
}
