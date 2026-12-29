//! Primitive values, strings, and binary data.

use std::ffi::c_void;
use std::mem::MaybeUninit;
use std::ptr;

use napi_sys as sys;
use napi_sys::{Status, ValueType};

use super::{Env, Error, INVALID_LENGTH, Result, Value};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Undefined,
    Null,
    Boolean,
    Number,
    String,
    Object,
    Function,
    Other,
}

impl<'a> Env<'a> {
    pub fn undefined(self) -> Result<Value<'a>> {
        // SAFETY: the environment is valid; the same holds for the calls below.
        self.make(|out| unsafe { sys::napi_get_undefined(self.raw, out) })
    }

    pub fn null(self) -> Result<Value<'a>> {
        self.make(|out| unsafe { sys::napi_get_null(self.raw, out) })
    }

    pub fn boolean(self, value: bool) -> Result<Value<'a>> {
        self.make(|out| unsafe { sys::napi_get_boolean(self.raw, value, out) })
    }

    pub fn int(self, value: i32) -> Result<Value<'a>> {
        self.make(|out| unsafe { sys::napi_create_int32(self.raw, value, out) })
    }

    /// Converts a length or an offset.
    #[inline]
    pub fn size(self, value: usize) -> Result<Value<'a>> {
        match i32::try_from(value) {
            Ok(value) => self.int(value),
            Err(_) => self.number(value as f64),
        }
    }

    pub fn number(self, value: f64) -> Result<Value<'a>> {
        self.make(|out| unsafe { sys::napi_create_double(self.raw, value, out) })
    }

    /// Creates a string from UTF-8. Malformed text gets replacement characters.
    pub fn string(self, text: &[u8]) -> Result<Value<'a>> {
        self.string_with(text, text.is_ascii())
    }

    /// Like [`Env::string`], for text that is known to be ASCII or not.
    #[inline]
    pub fn string_with(self, text: &[u8], is_ascii: bool) -> Result<Value<'a>> {
        let mut raw = ptr::null_mut();
        let (data, size) = (text.as_ptr().cast(), text.len() as isize);
        // SAFETY: the text is valid for its size.
        let status = unsafe {
            // the function of the WebAssembly runtime is slow
            if is_ascii && cfg!(not(target_family = "wasm")) {
                sys::napi_create_string_latin1(self.raw, data, size, &mut raw)
            } else {
                sys::napi_create_string_utf8(self.raw, data, size, &mut raw)
            }
        };
        if status == Status::napi_ok {
            Ok(Value::new(raw))
        } else if self.is_exception_pending() {
            Err(Error::Pending)
        } else {
            // V8 refuses a string over its maximum length without an exception
            Err(INVALID_LENGTH)
        }
    }

    /// Creates a Node.js `Buffer`.
    pub fn buffer(self, bytes: &[u8]) -> Result<Value<'a>> {
        let mut raw = ptr::null_mut();
        // SAFETY: the bytes are valid for their size.
        let status = unsafe {
            sys::napi_create_buffer_copy(
                self.raw,
                bytes.len(),
                bytes.as_ptr().cast(),
                ptr::null_mut(),
                &mut raw,
            )
        };
        if status == Status::napi_ok {
            Ok(Value::new(raw))
        } else if self.is_exception_pending() {
            Err(Error::Pending)
        } else {
            Err(INVALID_LENGTH)
        }
    }

    // inspection

    #[inline]
    pub fn kind(self, value: Value<'a>) -> Result<Kind> {
        let mut kind = 0;
        self.check(unsafe { sys::napi_typeof(self.raw, value.raw, &mut kind) })?;
        Ok(match kind {
            ValueType::napi_undefined => Kind::Undefined,
            ValueType::napi_null => Kind::Null,
            ValueType::napi_boolean => Kind::Boolean,
            ValueType::napi_number => Kind::Number,
            ValueType::napi_string => Kind::String,
            ValueType::napi_object => Kind::Object,
            ValueType::napi_function => Kind::Function,
            _ => Kind::Other,
        })
    }

    pub fn is_true(self, value: Value<'a>) -> Result<bool> {
        let mut result = false;
        self.check(unsafe { sys::napi_get_value_bool(self.raw, value.raw, &mut result) })?;
        Ok(result)
    }

    pub fn as_number(self, value: Value<'a>) -> Result<f64> {
        let mut result = 0.0;
        self.check(unsafe { sys::napi_get_value_double(self.raw, value.raw, &mut result) })?;
        Ok(result)
    }

    /// Runs `ToNumber`, which can run JavaScript.
    pub fn to_number(self, value: Value<'a>) -> Result<f64> {
        let number =
            self.make(|out| unsafe { sys::napi_coerce_to_number(self.raw, value.raw, out) })?;
        self.as_number(number)
    }

    /// Runs `ToString`, which can run JavaScript.
    pub fn coerce_to_string(self, value: Value<'a>) -> Result<Value<'a>> {
        self.make(|out| unsafe { sys::napi_coerce_to_string(self.raw, value.raw, out) })
    }

    #[inline]
    pub fn strict_equals(self, a: Value<'a>, b: Value<'a>) -> Result<bool> {
        let mut result = false;
        self.check(unsafe { sys::napi_strict_equals(self.raw, a.raw, b.raw, &mut result) })?;
        Ok(result)
    }

    // strings

    /// The length of a string in UTF-16 code units, `None` if the value is not a string.
    #[inline]
    pub fn string_length(self, value: Value<'a>) -> Result<Option<usize>> {
        let mut length = 0;
        // SAFETY: the environment is valid; without a buffer the call only measures.
        let status = unsafe {
            sys::napi_get_value_string_utf16(self.raw, value.raw, ptr::null_mut(), 0, &mut length)
        };
        match status {
            Status::napi_ok => Ok(Some(length)),
            Status::napi_string_expected => Ok(None),
            _ => Err(self.failure(status)),
        }
    }

    /// The length of a string in UTF-8.
    pub fn utf8_length(self, value: Value<'a>) -> Result<usize> {
        let mut length = 0;
        self.check(unsafe {
            sys::napi_get_value_string_utf8(self.raw, value.raw, ptr::null_mut(), 0, &mut length)
        })?;
        Ok(length)
    }

    /// Writes a string as UTF-8 and a NUL to `out`, and returns the part without the NUL.
    /// A lone surrogate becomes U+FFFD.
    #[inline]
    pub fn write_utf8<'b>(
        self,
        value: Value<'a>,
        out: &'b mut [MaybeUninit<u8>],
    ) -> Result<&'b [u8]> {
        let mut size = 0;
        self.check(unsafe {
            sys::napi_get_value_string_utf8(
                self.raw,
                value.raw,
                out.as_mut_ptr().cast(),
                out.len(),
                &mut size,
            )
        })?;
        // SAFETY: the call initialized this many bytes.
        Ok(unsafe { std::slice::from_raw_parts(out.as_ptr().cast(), size) })
    }

    /// Copies a string as UTF-8.
    pub fn utf8(self, value: Value<'a>) -> Result<Vec<u8>> {
        // one call is enough for a short string, because it need not be measured
        const SHORT: usize = 256;
        const MAX_CHAR: usize = 4;
        let mut short = [MaybeUninit::uninit(); SHORT];
        let text = self.write_utf8(value, &mut short)?;
        // with space left for the NUL and for any other character, nothing was cut off
        if text.len() + MAX_CHAR < SHORT {
            return Ok(text.to_vec());
        }

        let size = self.utf8_length(value)?;
        let mut text = Vec::with_capacity(size + 1);
        let written = self.write_utf8(value, text.spare_capacity_mut())?.len();
        // SAFETY: write_utf8() initialized this many bytes.
        unsafe { text.set_len(written) };
        Ok(text)
    }

    // binary data

    /// Tells if [`Env::binary_data`] would find something, without a look at the memory.
    pub fn has_binary_data(self, value: Value<'a>) -> Result<bool> {
        let mut found = false;
        for check in [
            sys::napi_is_buffer as Check,
            sys::napi_is_dataview as Check,
            sys::napi_is_arraybuffer as Check,
        ] {
            // SAFETY: the environment and the value are valid.
            self.check(unsafe { check(self.raw, value.raw, &mut found) })?;
            if found {
                break;
            }
        }
        Ok(found)
    }

    /// The memory of a view or an `ArrayBuffer`; `None` for anything else.
    ///
    /// # Safety
    /// JavaScript can detach, resize or free the memory, so the slice must not be used after any
    /// call that can run JavaScript.
    pub unsafe fn binary_data<'b>(self, value: Value<'a>) -> Result<Option<&'b [u8]>> {
        let mut data: *mut c_void = ptr::null_mut();
        let mut size = 0;
        let mut found = false;
        // SAFETY: the environment and the value are valid.
        unsafe {
            self.check(sys::napi_is_buffer(self.raw, value.raw, &mut found))?;
            if found {
                self.check(sys::napi_get_buffer_info(
                    self.raw, value.raw, &mut data, &mut size,
                ))?;
            } else {
                self.check(sys::napi_is_dataview(self.raw, value.raw, &mut found))?;
                if found {
                    self.check(sys::napi_get_dataview_info(
                        self.raw,
                        value.raw,
                        &mut size,
                        &mut data,
                        ptr::null_mut(),
                        ptr::null_mut(),
                    ))?;
                } else {
                    self.check(sys::napi_is_arraybuffer(self.raw, value.raw, &mut found))?;
                    if !found {
                        return Ok(None);
                    }
                    self.check(sys::napi_get_arraybuffer_info(
                        self.raw, value.raw, &mut data, &mut size,
                    ))?;
                }
            }
        }
        Ok(Some(if data.is_null() || size == 0 {
            &[]
        } else {
            // SAFETY: the engine reports a valid block, and the caller limits its use.
            unsafe { std::slice::from_raw_parts(data.cast(), size) }
        }))
    }
}

// napi-sys loads the functions at run time, but WebAssembly imports them
#[cfg(not(target_family = "wasm"))]
type Check = unsafe fn(sys::napi_env, sys::napi_value, *mut bool) -> sys::napi_status;
#[cfg(target_family = "wasm")]
type Check = unsafe extern "C" fn(sys::napi_env, sys::napi_value, *mut bool) -> sys::napi_status;
