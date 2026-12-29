//! Functions that JavaScript calls.

use std::mem::MaybeUninit;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;

use napi_sys as sys;

use super::{Env, Error, Result, Value};

const MAX_ARGS: usize = 3;

/// The arguments of a callback. Missing ones are `undefined`.
pub struct Call<'a, D: 'static> {
    pub env: Env<'a>,
    pub this: Value<'a>,
    pub args: [Value<'a>; MAX_ARGS],
    /// The number of arguments passed, which can exceed the size of `args`.
    pub count: usize,
    pub data: &'a D,
    info: sys::napi_callback_info,
}

impl<D> Call<'_, D> {
    pub fn is_construct_call(&self) -> bool {
        let mut target = ptr::null_mut();
        // SAFETY: the environment and the callback info are valid during the call.
        unsafe { sys::napi_get_new_target(self.env.raw, self.info, &mut target) };
        !target.is_null()
    }
}

/// Runs the body of a callback, and turns errors and panics into JavaScript exceptions.
///
/// # Safety
/// `raw_env` and `info` must come from Node-API, and the function must have been created with a
/// pointer to a `D` that outlives it.
#[inline]
pub unsafe fn run_callback<D: 'static>(
    raw_env: sys::napi_env,
    info: sys::napi_callback_info,
    body: impl for<'a> FnOnce(&Call<'a, D>) -> Result<Value<'a>>,
) -> sys::napi_value {
    // SAFETY: guaranteed by the caller.
    let env = unsafe { Env::from_raw(raw_env) };
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        // Node-API writes into the call itself. It writes the arguments one by one, so the CPU has to
        // wait before it can copy two of them at once.
        let mut call = MaybeUninit::<Call<'_, D>>::uninit();
        let fields = call.as_mut_ptr();
        // SAFETY: `args` holds as many values as `count` says, `Value` and `&D` are pointers, and
        // `data` points to a `D`, as the caller guarantees. All fields are set if there is no error.
        let call = unsafe {
            (&raw mut (*fields).env).write(env);
            (&raw mut (*fields).info).write(info);
            (&raw mut (*fields).count).write(MAX_ARGS);
            env.check(sys::napi_get_cb_info(
                raw_env,
                info,
                &raw mut (*fields).count,
                (&raw mut (*fields).args).cast(),
                (&raw mut (*fields).this).cast(),
                (&raw mut (*fields).data).cast(),
            ))?;
            call.assume_init_ref()
        };
        body(call).map(|value| value.raw)
    }));
    match outcome {
        Ok(Ok(value)) => value,
        Ok(Err(error)) => {
            env.throw(error);
            ptr::null_mut()
        }
        Err(_) => {
            env.throw(Error::Generic(b"RE2: internal error".to_vec()));
            ptr::null_mut()
        }
    }
}

/// Defines a Node-API callback with the given body.
#[macro_export]
macro_rules! callback {
    ($body:path) => {{
        unsafe extern "C" fn callback(
            env: napi_sys::napi_env,
            info: napi_sys::napi_callback_info,
        ) -> napi_sys::napi_value {
            // SAFETY: Node-API passes valid arguments; functions are created with the EnvData.
            unsafe { $crate::napi::run_callback(env, info, |call| $body(call)) }
        }
        Some(callback as unsafe extern "C" fn(_, _) -> _)
    }};
}
