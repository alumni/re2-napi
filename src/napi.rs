//! A thin safe layer over the raw Node-API.
//!
//! Every function takes an [`Env`], which exists only inside a callback from JavaScript, and
//! every [`Value`] lives in the handle scope of that callback.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::ffi::{CStr, c_void};
use std::hash::{BuildHasherDefault, Hasher};
use std::marker::PhantomData;
use std::mem::MaybeUninit;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;
use std::rc::Rc;

use napi_sys as sys;
use napi_sys::{Status, ValueType};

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

impl<'a> Value<'a> {
    fn new(raw: sys::napi_value) -> Self {
        Value {
            raw,
            scope: PhantomData,
        }
    }
}

/// Text that the WebAssembly runtime decodes like Node.js does. By itself it expects short text to
/// be valid, and it drops a byte order mark at the start of longer text.
#[cfg(target_family = "wasm")]
fn decodable(text: &[u8], is_ascii: bool) -> std::borrow::Cow<'_, [u8]> {
    use std::borrow::Cow;

    const MARK: &[u8] = "\u{feff}".as_bytes();
    /// It decodes up to this size without a `TextDecoder`, which is what drops the mark.
    const SHORT: usize = 16;

    if is_ascii {
        return Cow::Borrowed(text);
    }
    let text = match String::from_utf8_lossy(text) {
        Cow::Borrowed(text) => Cow::Borrowed(text.as_bytes()),
        Cow::Owned(text) => Cow::Owned(text.into_bytes()),
    };
    // only one mark is dropped
    if text.len() > SHORT && text.starts_with(MARK) {
        Cow::Owned([MARK, &text].concat())
    } else {
        text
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

    // primitives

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
        #[cfg(target_family = "wasm")]
        let text = &*decodable(text, is_ascii);
        let mut raw = ptr::null_mut();
        let (data, size) = (text.as_ptr().cast(), text.len() as isize);
        // SAFETY: the text is valid for its size.
        let status = unsafe {
            // the function of the WebAssembly runtime is slow, and it stops at a NUL character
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

    // objects

    pub fn global(self) -> Result<Value<'a>> {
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

    // native objects

    /// Attaches a native object, which the garbage collector drops with `object`.
    pub fn wrap<T: Wrapped>(
        self,
        object: Value<'a>,
        native: T,
        registry: &Rc<Registry<T>>,
    ) -> Result<()> {
        unsafe extern "C" fn finalize<T: Wrapped>(
            env: sys::napi_env,
            data: *mut c_void,
            _hint: *mut c_void,
        ) {
            // SAFETY: the data comes from Box::into_raw() below; this runs once.
            unsafe {
                let holder = Box::from_raw(data.cast::<Holder<T>>());
                let env = Env::from_raw(env);
                holder.registry.forget(data.addr());
                env.release(Reference(holder.object));
                holder.native.release(env);
            }
        }
        let data = Box::into_raw(Box::new(Holder {
            native,
            object: ptr::null_mut(),
            registry: registry.clone(),
        }));
        // SAFETY: on failure the finalizer does not run, so the box is still ours.
        unsafe {
            let status = sys::napi_wrap(
                self.raw,
                object.raw,
                data.cast(),
                Some(finalize::<T>),
                ptr::null_mut(),
                &raw mut (*data).object,
            );
            if status != Status::napi_ok {
                Box::from_raw(data).native.release(self);
                return Err(self.failure(status));
            }
        }
        registry.live.borrow_mut().insert(data.addr());
        Ok(())
    }

    /// The native object of `object`, or `None` if it has none of this type.
    #[inline]
    pub fn unwrap<T: Wrapped>(self, object: Value<'a>, registry: &Registry<T>) -> Option<&'a T> {
        // most calls use the object of the call before, and napi_unwrap() is slow; but in a loop
        // over many objects this check would only add to it
        let last = registry.last.get();
        if registry.is_repeating.get() && !last.is_null() {
            let mut raw = ptr::null_mut();
            let mut same = false;
            // SAFETY: `last` is live, because forget() clears it. Its reference is weak, so the
            // value can be null, and then it differs from any object.
            unsafe {
                if sys::napi_get_reference_value(self.raw, (*last).object, &mut raw)
                    == Status::napi_ok
                    && !raw.is_null()
                    && sys::napi_strict_equals(self.raw, raw, object.raw, &mut same)
                        == Status::napi_ok
                    && same
                {
                    return Some(&(*last).native);
                }
            }
        }
        self.unwrap_slow(object, registry)
    }

    fn unwrap_slow<T: Wrapped>(self, object: Value<'a>, registry: &Registry<T>) -> Option<&'a T> {
        let mut data = ptr::null_mut();
        // SAFETY: another addon can have wrapped the object, so the pointer proves nothing until
        // the registry confirms it. Then it is a live Holder<T>, which the object owns, and the
        // object is reachable for as long as its handle.
        unsafe {
            let status = sys::napi_unwrap(self.raw, object.raw, &mut data);
            if status == Status::napi_ok && registry.live.borrow().contains(&data.addr()) {
                let holder = data.cast::<Holder<T>>();
                let previous = registry.last.replace(holder);
                registry.is_repeating.set(ptr::eq(previous, holder));
                Some(&(*holder).native)
            } else {
                None
            }
        }
    }

    /// Creates an object whose collection runs `finalize` with `data`. Returns false if that
    /// failed, and then `finalize` never runs.
    ///
    /// # Safety
    /// `finalize` must accept `data` at any later time, from the garbage collector.
    pub unsafe fn watch_collection(
        self,
        finalize: unsafe extern "C" fn(sys::napi_env, *mut c_void, *mut c_void),
        data: *mut c_void,
    ) -> bool {
        // the object must die with this scope, not with the callback
        let mut object = ptr::null_mut();
        // SAFETY: the environment is valid.
        unsafe {
            sys::napi_create_object(self.raw, &mut object) == Status::napi_ok
                && sys::napi_add_finalizer(
                    self.raw,
                    object,
                    data,
                    Some(finalize),
                    ptr::null_mut(),
                    ptr::null_mut(),
                ) == Status::napi_ok
        }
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
type Check = unsafe fn(sys::napi_env, sys::napi_value, *mut bool) -> sys::napi_status;
#[cfg(target_family = "wasm")]
type Check = unsafe extern "C" fn(sys::napi_env, sys::napi_value, *mut bool) -> sys::napi_status;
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

/// A native object that belongs to a JavaScript object.
pub trait Wrapped: Sized + 'static {
    /// Drops the object. Runs from the garbage collector, so it must not call JavaScript.
    fn release(self, env: Env<'_>);
}

struct Holder<T: Wrapped> {
    native: T,
    /// A weak reference to the JavaScript object.
    object: sys::napi_ref,
    registry: Rc<Registry<T>>,
}

/// The addresses of all live native objects of one type in one environment.
///
/// It tells our objects from those of other addons and of other classes. Type tags of Node-API
/// do that too, but a check takes longer than a short match.
pub struct Registry<T: Wrapped> {
    live: RefCell<HashSet<usize, BuildHasherDefault<AddressHasher>>>,
    /// The last object that [`Env::unwrap`] found, null if there is none.
    last: Cell<*const Holder<T>>,
    /// The last call that needed `napi_unwrap()` found the same object as the one before it.
    is_repeating: Cell<bool>,
}

impl<T: Wrapped> Default for Registry<T> {
    fn default() -> Self {
        Registry {
            live: RefCell::default(),
            last: Cell::new(ptr::null()),
            is_repeating: Cell::new(false),
        }
    }
}

impl<T: Wrapped> Registry<T> {
    fn forget(&self, address: usize) {
        self.live.borrow_mut().remove(&address);
        if self.last.get().addr() == address {
            self.last.set(ptr::null());
        }
    }
}

/// Addresses need no protection from collisions, only a mix of their bits.
#[derive(Default)]
struct AddressHasher(u64);

impl Hasher for AddressHasher {
    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.write_usize(usize::from(byte));
        }
    }

    #[inline]
    fn write_usize(&mut self, value: usize) {
        let mixed = (self.0 ^ value as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.0 = mixed ^ (mixed >> 32);
    }

    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
}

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

/// # Safety
/// `raw` must be a valid handle in a scope that outlives `'a`.
pub unsafe fn from_raw<'a>(raw: sys::napi_value) -> Value<'a> {
    Value::new(raw)
}
