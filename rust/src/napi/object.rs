//! Objects, functions, and references to them.

use std::ffi::{CStr, c_void};
use std::ptr;

use napi_sys as sys;

use super::{Env, Reference, Result, Value};

impl<'a> Env<'a> {
    pub fn global(self) -> Result<Value<'a>> {
        // SAFETY: the environment is valid; the same holds for the calls below.
        self.make(|out| unsafe { sys::napi_get_global(self.raw, out) })
    }

    pub fn get(self, object: Value<'a>, name: &CStr) -> Result<Value<'a>> {
        self.make(|out| unsafe {
            sys::napi_get_named_property(self.raw, object.raw, name.as_ptr(), out)
        })
    }

    pub fn empty_array(self) -> Result<Value<'a>> {
        self.make(|out| unsafe { sys::napi_create_array(self.raw, out) })
    }

    pub fn array_length(self, array: Value<'a>) -> Result<u32> {
        let mut length = 0;
        self.check(unsafe { sys::napi_get_array_length(self.raw, array.raw, &mut length) })?;
        Ok(length)
    }

    pub fn element(self, array: Value<'a>, index: u32) -> Result<Value<'a>> {
        self.make(|out| unsafe { sys::napi_get_element(self.raw, array.raw, index, out) })
    }

    pub fn prototype(self, object: Value<'a>) -> Result<Value<'a>> {
        self.make(|out| unsafe { sys::napi_get_prototype(self.raw, object.raw, out) })
    }

    /// Calls a function. It can run any JavaScript.
    #[inline]
    pub fn call(
        self,
        this: Value<'a>,
        function: Value<'a>,
        args: &[Value<'a>],
    ) -> Result<Value<'a>> {
        // Value is a transparent wrapper of napi_value
        self.make(|out| unsafe {
            sys::napi_call_function(
                self.raw,
                this.raw,
                function.raw,
                args.len(),
                args.as_ptr().cast(),
                out,
            )
        })
    }

    pub fn construct(self, constructor: Value<'a>, args: &[Value<'a>]) -> Result<Value<'a>> {
        self.make(|out| unsafe {
            sys::napi_new_instance(
                self.raw,
                constructor.raw,
                args.len(),
                args.as_ptr().cast(),
                out,
            )
        })
    }

    pub fn define(
        self,
        object: Value<'a>,
        properties: &[sys::napi_property_descriptor],
    ) -> Result<()> {
        self.check(unsafe {
            sys::napi_define_properties(self.raw, object.raw, properties.len(), properties.as_ptr())
        })
    }

    pub fn class(
        self,
        name: &CStr,
        constructor: sys::napi_callback,
        data: *mut c_void,
        properties: &[sys::napi_property_descriptor],
    ) -> Result<Value<'a>> {
        self.make(|out| unsafe {
            sys::napi_define_class(
                self.raw,
                name.as_ptr(),
                name.count_bytes() as isize,
                constructor,
                data,
                properties.len(),
                properties.as_ptr(),
                out,
            )
        })
    }

    // references

    pub fn reference(self, value: Value<'a>) -> Result<Reference> {
        let mut reference = ptr::null_mut();
        self.check(unsafe { sys::napi_create_reference(self.raw, value.raw, 1, &mut reference) })?;
        Ok(Reference(reference))
    }

    #[inline]
    pub fn deref(self, reference: Reference) -> Result<Value<'a>> {
        self.make(|out| unsafe { sys::napi_get_reference_value(self.raw, reference.0, out) })
    }

    /// Releases a reference. A finalizer can call it too.
    pub fn release(self, reference: Reference) {
        // SAFETY: a reference is released once by its owner.
        unsafe { sys::napi_delete_reference(self.raw, reference.0) };
    }
}
