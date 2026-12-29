//! Conversion of JavaScript values to texts and patterns.

use std::cell::Cell;
use std::mem::MaybeUninit;
use std::rc::Rc;

use crate::cache::CachedText;
use crate::env::EnvData;
use crate::napi::{Env, Kind, Result, Value};
use crate::text::{Position, Subject};

// Up to these lengths a new conversion costs about as much as a cache hit.
const SMALL_ASCII: usize = 1024;
const SMALL_TEXT: usize = 64;

/// Stack space for short strings: 3 bytes for each UTF-16 code unit, and a NUL.
pub struct TextBuffer([MaybeUninit<u8>; SMALL_ASCII * 3 + 1]);

impl TextBuffer {
    #[inline]
    pub fn new() -> Self {
        TextBuffer([MaybeUninit::uninit(); SMALL_ASCII * 3 + 1])
    }
}

/// The bytes of a `Buffer`, a view, an `ArrayBuffer`, or a `SharedArrayBuffer`.
///
/// # Safety
/// JavaScript can detach, resize or free the memory, so the slice must not be used after any call
/// that can run JavaScript.
pub unsafe fn binary_data<'b>(
    env: Env<'_>,
    data: &EnvData,
    value: Value<'_>,
) -> Result<Option<&'b [u8]>> {
    if env.kind(value)? != Kind::Object {
        return Ok(None);
    }
    // SAFETY: guaranteed by the caller. The view only wraps the memory of the value.
    unsafe {
        if let Some(bytes) = env.binary_data(value)? {
            return Ok(Some(bytes));
        }
        let view = data.helpers.view(env, value)?;
        if env.kind(view)? == Kind::Object {
            env.binary_data(view)
        } else {
            Ok(None)
        }
    }
}

pub fn is_binary<'a>(env: Env<'a>, data: &EnvData, value: Value<'a>) -> Result<bool> {
    Ok(env.kind(value)? == Kind::Object
        && (env.has_binary_data(value)?
            || env.kind(data.helpers.view(env, value)?)? == Kind::Object))
}

/// Converts anything but binary data to a string, as `String()` does. It can run JavaScript.
pub fn to_subject<'a>(env: Env<'a>, data: &EnvData, value: Value<'a>) -> Result<Value<'a>> {
    if env.kind(value)? == Kind::String || is_binary(env, data, value)? {
        Ok(value)
    } else {
        env.coerce_to_string(value)
    }
}

enum Bytes<'b> {
    /// In a [`TextBuffer`], or in memory that JavaScript owns.
    Borrowed(&'b [u8]),
    Cached(Rc<CachedText>),
    Owned(Vec<u8>),
}

/// A subject of a match, read from a JavaScript value.
pub struct Input<'b> {
    bytes: Bytes<'b>,
    length: usize,
    is_buffer: bool,
}

impl<'b> Input<'b> {
    /// Reads a value, and converts it to a string first if needed.
    ///
    /// # Safety
    /// The caller must not run JavaScript while it uses the input, unless it calls
    /// [`Input::detach`] first.
    // As a call it returns the input through the stack, in pieces that the CPU has to wait for: that
    // makes `test()` on a short string up to a third slower.
    #[inline(always)]
    pub unsafe fn read<'a>(
        env: Env<'a>,
        data: &EnvData,
        value: Value<'a>,
        last_index: &Cell<usize>,
        buffer: &'b mut TextBuffer,
    ) -> Result<Input<'b>> {
        let (string, length) = if let Some(length) = env.string_length(value)? {
            (value, length)
        } else {
            // SAFETY: guaranteed by the caller.
            if let Some(bytes) = unsafe { binary_data(env, data, value) }? {
                return Ok(Input {
                    bytes: Bytes::Borrowed(bytes),
                    length: bytes.len(),
                    is_buffer: true,
                });
            }
            let string = env.coerce_to_string(value)?;
            (string, env.string_length(string)?.unwrap_or_default())
        };

        if length > SMALL_TEXT
            && let Some(text) = data.cache.get(env, &data.helpers, string, length)?
        {
            return Ok(Input::cached(text, length));
        }

        // a loop over one string: converting it for each match adds up
        let limit = if last_index.get() == 0 {
            SMALL_ASCII
        } else {
            SMALL_TEXT
        };
        if length <= limit {
            let bytes = env.write_utf8(string, &mut buffer.0)?;
            if length <= SMALL_TEXT || bytes.len() == length {
                return Ok(Input {
                    bytes: Bytes::Borrowed(bytes),
                    length,
                    is_buffer: false,
                });
            }
        }

        let text = data.cache.insert(env, string, length, env.utf8(string)?)?;
        Ok(Input::cached(text, length))
    }

    fn cached(text: Rc<CachedText>, length: usize) -> Self {
        Input {
            bytes: Bytes::Cached(text),
            length,
            is_buffer: false,
        }
    }

    /// Makes the input independent of memory that JavaScript owns.
    pub fn detach(&mut self) {
        if self.is_buffer
            && let Bytes::Borrowed(bytes) = self.bytes
        {
            self.bytes = Bytes::Owned(bytes.to_vec());
        }
    }

    #[inline]
    pub fn subject(&self) -> Subject<'_> {
        let bytes = match &self.bytes {
            Bytes::Borrowed(bytes) => bytes,
            Bytes::Cached(text) => &text.bytes[..],
            Bytes::Owned(bytes) => &bytes[..],
        };
        if self.is_buffer {
            Subject::buffer(bytes)
        } else {
            Subject::string(bytes, self.length)
        }
    }

    /// See [`Subject::locate`].
    #[inline]
    pub fn locate(&self, index: usize) -> Option<Position> {
        match &self.bytes {
            Bytes::Cached(text) => text.locate(self.subject(), index),
            _ => self.subject().locate(index, Position::default()),
        }
    }

    /// Remembers a position, which makes the next [`Input::locate`] past it cheap.
    #[inline]
    pub fn remember(&self, position: Position) {
        if let Bytes::Cached(text) = &self.bytes {
            text.position.set(position);
        }
    }
}
