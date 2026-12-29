//! Node-API bindings for RE2 that follow the interface of node-re2.

mod cache;
mod engine;
mod env;
mod ffi;
mod flags;
mod helpers;
mod input;
mod napi;
mod pattern;
mod re2;
mod set;
mod text;
#[rustfmt::skip]
mod unicode_properties;
mod warning;

use std::cell::OnceCell;
use std::ffi::c_void;
use std::rc::Rc;
#[cfg(not(target_family = "wasm"))]
use std::sync::Once;

use napi_sys as sys;

use crate::env::EnvData;
use crate::helpers::Helpers;
use crate::input::binary_data;
use crate::napi::{Call, Env, Result, Value, accessor, method, value_property};
use crate::text::utf16_length;

/// `RE2.getUtf8Length(string)`
fn get_utf8_length<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    let text = call.env.coerce_to_string(call.args[0])?;
    call.env.size(call.env.utf8_length(text)?)
}

/// `RE2.getUtf16Length(buffer)`
fn get_utf16_length<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    // SAFETY: no JavaScript runs while the bytes are in use.
    match unsafe { binary_data(call.env, call.data, call.args[0]) }? {
        Some(bytes) => call.env.size(utf16_length(bytes)),
        None => call.env.int(-1),
    }
}

/// `create(helpers)`: makes the `RE2` constructor. `ts/re2.ts` calls it for each build.
fn create<'a>(call: &Call<'a, OnceCell<EnvData>>) -> Result<Value<'a>> {
    let env = call.env;
    if let Some(&constructor) = call.data.get().and_then(|data| data.constructor.get()) {
        return env.deref(constructor);
    }

    let helpers = Helpers::new(env, call.args[0])?;
    let data = call.data.get_or_init(|| EnvData {
        constructor: OnceCell::new(),
        set_constructor: OnceCell::new(),
        re2_objects: Rc::default(),
        set_objects: Rc::default(),
        helpers,
        cache: Rc::default(),
    });
    let pointer: *mut c_void = std::ptr::from_ref(data).cast_mut().cast();

    let constructor = re2::define_class(env, pointer)?;
    let set_constructor = set::define_class(env, pointer)?;
    env.define(
        constructor,
        &[
            value_property(c"Set", set_constructor),
            method(c"getUtf8Length", callback!(get_utf8_length), pointer),
            method(c"getUtf16Length", callback!(get_utf16_length), pointer),
            accessor(
                c"unicodeWarningLevel",
                callback!(warning::get_level),
                callback!(warning::set_level),
                pointer,
            ),
        ],
    )?;

    // both are set once, because the check at the top returns early after that
    let _ = data.set_constructor.set(env.reference(set_constructor)?);
    let _ = data.constructor.set(env.reference(constructor)?);
    Ok(constructor)
}

unsafe extern "C" fn drop_data(env: sys::napi_env, data: *mut c_void, _hint: *mut c_void) {
    // SAFETY: the data comes from Box::into_raw() below. This runs once, when the environment
    // ends and JavaScript cannot call the addon anymore.
    unsafe {
        let data = Box::from_raw(data.cast::<OnceCell<EnvData>>());
        if let Some(data) = data.get() {
            data.release(Env::from_raw(env));
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn node_api_module_get_api_version_v1() -> i32 {
    10
}

/// The entry point of the addon, once for each environment that loads it.
///
/// # Safety
/// Only Node-API can call it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_register_module_v1(
    raw_env: sys::napi_env,
    raw_exports: sys::napi_value,
) -> sys::napi_value {
    #[cfg(not(target_family = "wasm"))]
    static SETUP: Once = Once::new();
    // SAFETY: loads the Node-API functions before their first use. Forgetting the library keeps
    // them valid. The other pointers are valid by contract.
    unsafe {
        #[cfg(not(target_family = "wasm"))]
        SETUP.call_once(|| std::mem::forget(sys::setup()));

        let data = Box::into_raw(Box::new(OnceCell::<EnvData>::new()));
        if sys::napi_set_instance_data(raw_env, data.cast(), Some(drop_data), std::ptr::null_mut())
            != sys::Status::napi_ok
        {
            drop(Box::from_raw(data));
            return raw_exports;
        }

        let env = Env::from_raw(raw_env);
        // on failure an exception is pending, or `create` is missing and that call fails
        let _ = env.define(
            napi::from_raw(raw_exports),
            &[method(c"create", callback!(create), data.cast())],
        );
    }
    raw_exports
}

/// The entry point has another name in WebAssembly.
///
/// # Safety
/// Only Node-API can call it.
#[cfg(target_family = "wasm")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_register_wasm_v1(
    raw_env: sys::napi_env,
    raw_exports: sys::napi_value,
) -> sys::napi_value {
    // SAFETY: the same contract
    unsafe { napi_register_module_v1(raw_env, raw_exports) }
}
