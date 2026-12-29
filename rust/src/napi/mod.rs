//! A thin safe layer over the raw Node-API.
//!
//! Every function takes an [`Env`], which exists only inside a callback from JavaScript, and
//! every [`Value`] lives in the handle scope of that callback.
//!
//! The methods of [`Env`] are in the module of what they work with.

mod callback;
mod object;
mod property;
mod value;
mod wrap;

pub use callback::{Call, run_callback};
pub use property::{accessor, method, value_property};
pub use value::Kind;
pub use wrap::{Registry, Wrapped};

use std::marker::PhantomData;
use std::ptr;

use napi_sys as sys;
use napi_sys::Status;

#[derive(Debug)]
pub enum Error {
    /// A JavaScript exception is already pending.
    Pending,
    Generic(Vec<u8>),
    Type(&'static str),
    Range(&'static str),
    Syntax(Vec<u8>),
}

pub type Result<T> = std::result::Result<T, Error>;

pub const INVALID_LENGTH: Error = Error::Range("Invalid string length");
pub const ILLEGAL_INVOCATION: Error = Error::Type("Illegal invocation");

#[derive(Clone, Copy)]
pub struct Env<'a> {
    raw: sys::napi_env,
    scope: PhantomData<&'a ()>,
}

#[derive(Clone, Copy)]
#[repr(transparent)]
pub struct Value<'a> {
    raw: sys::napi_value,
    scope: PhantomData<&'a ()>,
}

/// A strong reference to a value.
#[derive(Clone, Copy)]
pub struct Reference(sys::napi_ref);

impl<'a> Value<'a> {
    fn new(raw: sys::napi_value) -> Self {
        Value {
            raw,
            scope: PhantomData,
        }
    }
}

impl<'a> Env<'a> {
    /// # Safety
    /// `raw` must be the environment of the running callback, which must outlive `'a`.
    pub unsafe fn from_raw(raw: sys::napi_env) -> Self {
        Env {
            raw,
            scope: PhantomData,
        }
    }

    #[inline]
    fn check(self, status: sys::napi_status) -> Result<()> {
        if status == Status::napi_ok {
            Ok(())
        } else {
            Err(self.failure(status))
        }
    }

    #[cold]
    fn failure(self, status: sys::napi_status) -> Error {
        if self.is_exception_pending() {
            Error::Pending
        } else {
            Error::Generic(format!("Node-API call failed with status {status}").into_bytes())
        }
    }

    fn is_exception_pending(self) -> bool {
        let mut pending = false;
        // SAFETY: the environment is valid.
        unsafe { sys::napi_is_exception_pending(self.raw, &mut pending) };
        pending
    }

    /// Runs a Node-API call that produces a value.
    #[inline]
    fn make(
        self,
        call: impl FnOnce(*mut sys::napi_value) -> sys::napi_status,
    ) -> Result<Value<'a>> {
        let mut raw = ptr::null_mut();
        self.check(call(&mut raw))?;
        Ok(Value::new(raw))
    }

    pub fn adjust_external_memory(self, change: i64) {
        let mut total = 0;
        // SAFETY: the environment is valid.
        unsafe { sys::napi_adjust_external_memory(self.raw, change, &mut total) };
    }

    /// Runs `body` in its own handle scope, for loops that create many values. The body must not
    /// store values that it creates outside.
    pub fn scoped<T: 'static>(self, body: impl FnOnce(Env<'a>) -> Result<T>) -> Result<T> {
        let mut scope = ptr::null_mut();
        self.check(unsafe { sys::napi_open_handle_scope(self.raw, &mut scope) })?;
        let result = body(self);
        // SAFETY: closes the scope opened above.
        unsafe { sys::napi_close_handle_scope(self.raw, scope) };
        result
    }

    fn throw(self, error: Error) {
        let (text, create): (&[u8], _) = match &error {
            Error::Pending => return,
            Error::Generic(text) => (text, sys::napi_create_error as CreateError),
            Error::Type(text) => (text.as_bytes(), sys::napi_create_type_error as CreateError),
            Error::Range(text) => (text.as_bytes(), sys::napi_create_range_error as CreateError),
            Error::Syntax(text) => (text, sys::node_api_create_syntax_error as CreateError),
        };
        // node-re2 passes C strings, so a NUL ends the message
        let text = text.split(|&ch| ch == 0).next().unwrap_or_default();
        if let Ok(message) = self.string(text)
            && let Ok(error) =
                self.make(|out| unsafe { create(self.raw, ptr::null_mut(), message.raw, out) })
        {
            // SAFETY: the error is a valid value.
            unsafe { sys::napi_throw(self.raw, error.raw) };
        }
    }
}

// napi-sys loads the functions at run time, but WebAssembly imports them
#[cfg(not(target_family = "wasm"))]
type CreateError = unsafe fn(
    sys::napi_env,
    sys::napi_value,
    sys::napi_value,
    *mut sys::napi_value,
) -> sys::napi_status;
#[cfg(target_family = "wasm")]
type CreateError = unsafe extern "C" fn(
    sys::napi_env,
    sys::napi_value,
    sys::napi_value,
    *mut sys::napi_value,
) -> sys::napi_status;

/// # Safety
/// `raw` must be a valid handle in a scope that outlives `'a`.
pub unsafe fn from_raw<'a>(raw: sys::napi_value) -> Value<'a> {
    Value::new(raw)
}
