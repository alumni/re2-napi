//! Descriptions of properties for [`Env::define`] and [`Env::class`].

use std::ffi::{CStr, c_void};
use std::ptr;

use napi_sys as sys;

#[cfg(doc)]
use super::Env;
use super::Value;

const EMPTY: sys::napi_property_descriptor = sys::napi_property_descriptor {
    utf8name: ptr::null(),
    name: ptr::null_mut(),
    method: None,
    getter: None,
    setter: None,
    value: ptr::null_mut(),
    attributes: 0,
    data: ptr::null_mut(),
};

const METHOD: i32 = sys::PropertyAttributes::writable
    | sys::PropertyAttributes::enumerable
    | sys::PropertyAttributes::configurable;
const ACCESSOR: i32 = sys::PropertyAttributes::enumerable | sys::PropertyAttributes::configurable;

pub fn method(
    name: &'static CStr,
    method: sys::napi_callback,
    data: *mut c_void,
) -> sys::napi_property_descriptor {
    sys::napi_property_descriptor {
        utf8name: name.as_ptr(),
        method,
        attributes: METHOD,
        data,
        ..EMPTY
    }
}

pub fn accessor(
    name: &'static CStr,
    getter: sys::napi_callback,
    setter: sys::napi_callback,
    data: *mut c_void,
) -> sys::napi_property_descriptor {
    sys::napi_property_descriptor {
        utf8name: name.as_ptr(),
        getter,
        setter,
        attributes: ACCESSOR,
        data,
        ..EMPTY
    }
}

pub fn value_property(name: &'static CStr, value: Value<'_>) -> sys::napi_property_descriptor {
    sys::napi_property_descriptor {
        utf8name: name.as_ptr(),
        value: value.raw,
        attributes: METHOD,
        ..EMPTY
    }
}
