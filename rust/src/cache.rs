//! A cache of long strings as UTF-8.

use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::c_void;
use std::rc::{Rc, Weak};

use crate::helpers::Helpers;
use crate::napi::{Env, Reference, Result, Value};
use crate::text::{MARK_DISTANCE, Position, Subject, mark_positions};

/// A string as UTF-8.
pub struct CachedText {
    pub bytes: Vec<u8>,
    /// The last position that a scan reached, so a loop over one string need not start over.
    pub position: Cell<Position>,
    /// For [`CachedText::locate`], if a search does not continue at the last position.
    marks: OnceCell<Vec<Position>>,
}

impl CachedText {
    /// Like [`Subject::locate`], but never walks far.
    pub fn locate(&self, subject: Subject<'_>, index: usize) -> Option<Position> {
        let last = self.position.get();
        let is_near = (last.index..=last.index + MARK_DISTANCE).contains(&index);
        if is_near || subject.has_byte_offsets() || index >= subject.length {
            return subject.locate(index, last);
        }
        let marks = self.marks.get_or_init(|| mark_positions(&self.bytes));
        let next = marks.partition_point(|mark| mark.index <= index);
        subject.locate(index, marks[next - 1])
    }
}

struct Entry {
    string: Reference,
    length: usize,
    text: Rc<CachedText>,
    hits: u32,
}

/// Recently used long strings as UTF-8, the last one first.
///
/// Node-API has no weak references to strings, so the cache holds them strongly. To release them
/// it creates an object that nothing else refers to: when the garbage collector takes that
/// object, the cache drops all its strings.
#[derive(Default)]
pub struct TextCache {
    entries: RefCell<Vec<Entry>>,
    is_watching: Cell<bool>,
}

const CACHE_SIZE: usize = 4;
const HITS_TO_ADOPT: u32 = 64;

impl TextCache {
    pub fn get<'a>(
        &self,
        env: Env<'a>,
        helpers: &Helpers,
        string: Value<'a>,
        length: usize,
    ) -> Result<Option<Rc<CachedText>>> {
        // the calls below run no JavaScript of the user, so nothing else can borrow the entries
        let mut entries = self.entries.borrow_mut();
        for index in 0..entries.len() {
            if entries[index].length == length
                && helpers.is_same(env, env.deref(entries[index].string)?, string, length)?
            {
                entries[..=index].rotate_right(1);
                let entry = &mut entries[0];
                entry.hits += 1;
                if entry.hits == HITS_TO_ADOPT {
                    // An equal string that is another object takes a comparison of all its
                    // characters each time. Node-API cannot tell, so take the one in use.
                    entry.hits = 0;
                    let string = env.reference(string)?;
                    env.release(std::mem::replace(&mut entry.string, string));
                }
                return Ok(Some(entry.text.clone()));
            }
        }
        Ok(None)
    }

    pub fn insert<'a>(
        self: &Rc<Self>,
        env: Env<'a>,
        string: Value<'a>,
        length: usize,
        bytes: Vec<u8>,
    ) -> Result<Rc<CachedText>> {
        let text = Rc::new(CachedText {
            bytes,
            position: Cell::default(),
            marks: OnceCell::new(),
        });
        if !self.is_watching.get() && !self.watch(env) {
            return Ok(text); // without a signal to release it, do not cache
        }
        let entry = Entry {
            string: env.reference(string)?,
            length,
            text: text.clone(),
            hits: 0,
        };
        let mut change = entry.memory();
        let evicted = {
            let mut entries = self.entries.borrow_mut();
            let evicted = (entries.len() == CACHE_SIZE)
                .then(|| entries.pop())
                .flatten();
            entries.insert(0, entry);
            evicted
        };
        if let Some(evicted) = evicted {
            change -= evicted.memory();
            env.release(evicted.string);
        }
        env.adjust_external_memory(change);
        Ok(text)
    }

    fn watch(self: &Rc<Self>, env: Env<'_>) -> bool {
        unsafe extern "C" fn on_collection(
            env: napi_sys::napi_env,
            data: *mut c_void,
            _hint: *mut c_void,
        ) {
            // SAFETY: the data comes from Weak::into_raw() below; this runs once.
            unsafe {
                if let Some(cache) = Weak::from_raw(data.cast::<TextCache>()).upgrade() {
                    cache.is_watching.set(false);
                    cache.clear(Env::from_raw(env));
                }
            }
        }
        let data = Rc::downgrade(self).into_raw();
        // SAFETY: on_collection() takes the pointer over.
        let is_watching = unsafe { env.watch_collection(on_collection, data.cast_mut().cast()) };
        if !is_watching {
            // SAFETY: on_collection() will not run.
            drop(unsafe { Weak::from_raw(data) });
        }
        self.is_watching.set(is_watching);
        is_watching
    }

    pub fn clear(&self, env: Env<'_>) {
        let entries = self.entries.take();
        env.adjust_external_memory(-entries.iter().map(Entry::memory).sum::<i64>());
        for entry in entries {
            env.release(entry.string);
        }
    }
}

impl Entry {
    fn memory(&self) -> i64 {
        self.text.bytes.capacity() as i64
    }
}
