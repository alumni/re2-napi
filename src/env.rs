//! Data of one JavaScript environment: the main thread or a worker.

use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::{CStr, c_void};
use std::rc::{Rc, Weak};

use crate::napi::{Env, Kind, Reference, Registry, Result, Value};
use crate::re2::Re2;
use crate::set::Re2Set;
use crate::text::{MARK_DISTANCE, Position, Subject, mark_positions};

/// Every function of the addon gets a pointer to this.
pub struct EnvData {
    pub constructor: OnceCell<Reference>,
    pub set_constructor: OnceCell<Reference>,
    pub re2_objects: Rc<Registry<Re2>>,
    pub set_objects: Rc<Registry<Re2Set>>,
    pub helpers: Helpers,
    pub cache: Rc<TextCache>,
}

/// Functions from `lib/helpers.js`. They do what Node-API cannot do, or cannot do fast.
pub struct Helpers {
    view: Reference,
    reg_exp_flags: Reference,
    reg_exp_source: Reference,
    to_list: Reference,
    list: Reference,
    append: Reference,
    result: Reference,
    finish_result: Reference,
    result_with_indices: Reference,
    finish_result_with_indices: Reference,
    groups_maker: Reference,
    make_groups: Reference,
    offsets: Reference,
    is_same: Option<Reference>,
    /// V8 refuses to create a longer string.
    pub max_string_length: usize,
}

/// A call takes at most this many items, because arguments live on the stack.
const CHUNK: usize = 256;

impl Helpers {
    pub fn new<'a>(env: Env<'a>, source: Value<'a>) -> Result<Self> {
        let get = |name: &CStr| env.reference(env.get(source, name)?);
        let has_is_same = env.kind(env.get(source, c"isSame")?)? == Kind::Function;
        Ok(Helpers {
            view: get(c"view")?,
            reg_exp_flags: get(c"regExpFlags")?,
            reg_exp_source: get(c"regExpSource")?,
            to_list: get(c"toList")?,
            list: get(c"list")?,
            append: get(c"append")?,
            result: get(c"result")?,
            finish_result: get(c"finishResult")?,
            result_with_indices: get(c"resultWithIndices")?,
            finish_result_with_indices: get(c"finishResultWithIndices")?,
            groups_maker: get(c"groupsMaker")?,
            make_groups: get(c"makeGroups")?,
            offsets: get(c"offsets")?,
            is_same: has_is_same.then(|| get(c"isSame")).transpose()?,
            max_string_length: env.as_number(env.get(source, c"maxStringLength")?)? as usize,
        })
    }

    fn release(&self, env: Env<'_>) {
        for reference in [
            self.view,
            self.reg_exp_flags,
            self.reg_exp_source,
            self.to_list,
            self.list,
            self.append,
            self.result,
            self.finish_result,
            self.result_with_indices,
            self.finish_result_with_indices,
            self.groups_maker,
            self.make_groups,
            self.offsets,
        ]
        .into_iter()
        .chain(self.is_same)
        {
            env.release(reference);
        }
    }

    #[inline]
    fn call<'a>(&self, env: Env<'a>, helper: Reference, args: &[Value<'a>]) -> Result<Value<'a>> {
        env.call(env.undefined()?, env.deref(helper)?, args)
    }

    /// A `Uint8Array` over a `SharedArrayBuffer`, `undefined` for anything else.
    pub fn view<'a>(&self, env: Env<'a>, value: Value<'a>) -> Result<Value<'a>> {
        self.call(env, self.view, &[value])
    }

    /// Compares two strings of the same length.
    fn is_same<'a>(&self, env: Env<'a>, a: Value<'a>, b: Value<'a>, length: usize) -> Result<bool> {
        // a call of the helper costs more than the comparison of a short string
        const SHORT: usize = 4096;
        match self.is_same {
            Some(is_same) if length > SHORT => env.is_true(self.call(env, is_same, &[a, b])?),
            _ => env.strict_equals(a, b),
        }
    }

    /// The bits of `Flags`, or `None` if the value is not a `RegExp`.
    pub fn reg_exp_flags<'a>(&self, env: Env<'a>, value: Value<'a>) -> Result<Option<u8>> {
        let bits = env.as_number(self.call(env, self.reg_exp_flags, &[value])?)?;
        Ok((bits >= 0.0).then_some(bits as u8))
    }

    pub fn reg_exp_source<'a>(&self, env: Env<'a>, value: Value<'a>) -> Result<Vec<u8>> {
        env.utf8(self.call(env, self.reg_exp_source, &[value])?)
    }

    /// An array with the items of an iterable, `undefined` if the value is not iterable.
    pub fn to_list<'a>(&self, env: Env<'a>, value: Value<'a>) -> Result<Value<'a>> {
        self.call(env, self.to_list, &[value])
    }

    /// An array of `count` items. It never runs setters of `Array.prototype`.
    pub fn list<'a>(
        &self,
        env: Env<'a>,
        count: usize,
        item: impl Fn(Env<'a>, usize) -> Result<Value<'a>>,
    ) -> Result<Value<'a>> {
        if count == 0 {
            return env.empty_array(); // no items, so no setters
        }
        let first = (0..count.min(CHUNK))
            .map(|index| item(env, index))
            .collect::<Result<Vec<_>>>()?;
        let list = self.call(env, self.list, &first)?;
        for start in (CHUNK..count).step_by(CHUNK) {
            env.scoped(|env| {
                let mut args = Vec::with_capacity(CHUNK + 1);
                args.push(list);
                for index in start..count.min(start + CHUNK) {
                    args.push(item(env, index)?);
                }
                self.call(env, self.append, &args).map(drop)
            })?;
        }
        Ok(list)
    }

    /// The result of `exec()`: an array of captures with `index`, `input`, and `groups`.
    pub fn result<'a>(
        &self,
        env: Env<'a>,
        input: Value<'a>,
        index: Value<'a>,
        groups_maker: Value<'a>,
        count: usize,
        capture: impl Fn(Env<'a>, usize) -> Result<Value<'a>>,
    ) -> Result<Value<'a>> {
        const INLINE: usize = 8;
        if count <= INLINE {
            let mut args = [input; INLINE + 3];
            args[1] = index;
            args[2] = groups_maker;
            for group in 0..count {
                args[group + 3] = capture(env, group)?;
            }
            return self.call(env, self.result, &args[..count + 3]);
        }
        let captures = self.list(env, count, capture)?;
        self.call(
            env,
            self.finish_result,
            &[captures, input, index, groups_maker],
        )
    }

    /// Like [`Helpers::result`], plus `indices`. There are three items for each of the `count`
    /// groups: first all captures, then the pairs of offsets.
    pub fn result_with_indices<'a>(
        &self,
        env: Env<'a>,
        input: Value<'a>,
        index: Value<'a>,
        groups_maker: Value<'a>,
        count: usize,
        item: impl Fn(Env<'a>, usize) -> Result<Value<'a>>,
    ) -> Result<Value<'a>> {
        let mut args = vec![input, index, groups_maker, env.size(count)?];
        if count * 3 <= CHUNK {
            for index in 0..count * 3 {
                args.push(item(env, index)?);
            }
            return self.call(env, self.result_with_indices, &args);
        }
        args.push(self.list(env, count * 3, item)?);
        self.call(env, self.finish_result_with_indices, &args)
    }

    /// A function that makes a `groups` object from an array of captures.
    pub fn groups_maker<'a>(&self, env: Env<'a>, names: &[(Vec<u8>, usize)]) -> Result<Value<'a>> {
        let keys = self.list(env, names.len(), |env, index| env.string(&names[index].0))?;
        let groups = self.list(env, names.len(), |env, index| env.size(names[index].1))?;
        self.call(env, self.groups_maker, &[keys, groups])
    }

    /// A `groups` object for the captures.
    pub fn make_groups<'a>(
        &self,
        env: Env<'a>,
        groups_maker: Value<'a>,
        captures: &[Value<'a>],
    ) -> Result<Value<'a>> {
        let (first, rest) = captures.split_at(captures.len().min(CHUNK));
        let list = self.call(env, self.list, first)?;
        for chunk in rest.chunks(CHUNK) {
            let mut args = vec![list];
            args.extend_from_slice(chunk);
            self.call(env, self.append, &args)?;
        }
        self.call(env, self.make_groups, &[groups_maker, list])
    }

    /// An `Int32Array` over a new `Buffer` that holds little-endian numbers.
    pub fn offsets<'a>(&self, env: Env<'a>, bytes: Value<'a>) -> Result<Value<'a>> {
        self.call(env, self.offsets, &[bytes])
    }
}

impl EnvData {
    /// Releases what the environment holds. Runs once, when it ends.
    pub fn release(&self, env: Env<'_>) {
        self.cache.clear(env);
        self.helpers.release(env);
        for constructor in [&self.constructor, &self.set_constructor] {
            if let Some(&reference) = constructor.get() {
                env.release(reference);
            }
        }
    }
}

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

    fn clear(&self, env: Env<'_>) {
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
