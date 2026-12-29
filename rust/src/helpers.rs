//! Calls of the functions in `ts/helpers.ts`.

use std::ffi::CStr;

use crate::napi::{Env, Kind, Reference, Result, Value};

/// Functions from `ts/helpers.ts`. They do what Node-API cannot do, or cannot do fast.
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

    pub fn release(&self, env: Env<'_>) {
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
    pub fn is_same<'a>(
        &self,
        env: Env<'a>,
        a: Value<'a>,
        b: Value<'a>,
        length: usize,
    ) -> Result<bool> {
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
