//! Native objects that belong to JavaScript objects.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::ffi::c_void;
use std::hash::{BuildHasherDefault, Hasher};
use std::ptr;
use std::rc::Rc;

use napi_sys as sys;
use napi_sys::Status;

use super::{Env, Reference, Result, Value};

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

impl<'a> Env<'a> {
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
}
