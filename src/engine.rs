//! Safe wrappers of `re2::RE2` and `re2::RE2::Set`.

use std::cell::OnceCell;
use std::ffi::{c_char, c_int, c_void};
use std::ptr::NonNull;

use crate::ffi;
pub use crate::ffi::{Options, Span};

impl Span {
    pub const UNMATCHED: Span = Span {
        start: usize::MAX,
        end: usize::MAX,
    };

    /// The bytes of the group, or `None` if it did not participate in the match.
    #[inline]
    pub fn of(self, text: &[u8]) -> Option<&[u8]> {
        if self.start == usize::MAX {
            None
        } else {
            Some(&text[self.start..self.end])
        }
    }

    #[inline]
    pub fn is_empty(self) -> bool {
        self.start == self.end
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Anchor {
    Unanchored = 0,
    Start = 1,
    Both = 2,
}

/// # Safety
/// `data` must be valid for `size` bytes, or `size` must be 0.
unsafe fn copy_bytes(data: *const c_char, size: usize) -> Vec<u8> {
    if size == 0 {
        return Vec::new();
    }
    // SAFETY: guaranteed by the caller.
    unsafe { std::slice::from_raw_parts(data.cast(), size) }.to_vec()
}

pub struct Regex {
    handle: NonNull<ffi::Re2Handle>,
    group_count: usize,
    /// Names with their group indices, in the order of indices.
    pub names: Vec<(Vec<u8>, usize)>,
    /// An escaped backslash can set it too: that only makes a search slower.
    has_non_word_boundary: bool,
    options: Options,
    /// Made at the first match inside a character.
    by_character: OnceCell<Option<Box<ByCharacter>>>,
}

/// What finds the next match that is not inside a character in one search.
struct ByCharacter {
    /// The pattern as group 1, after a prefix that skips whole characters.
    pattern: Regex,
    /// As many characters as there are.
    characters: Regex,
}

impl Regex {
    /// Fails with the message of RE2.
    pub fn new(pattern: &[u8], options: &Options) -> Result<Regex, Vec<u8>> {
        // SAFETY: the pattern outlives the call, and re_new() never returns null.
        let handle = unsafe {
            NonNull::new_unchecked(ffi::re_new(pattern.as_ptr().cast(), pattern.len(), options))
        };
        let mut regex = Regex {
            handle,
            group_count: 0,
            names: Vec::new(),
            has_non_word_boundary: pattern.windows(2).any(|pair| pair == b"\\B"),
            options: *options,
            by_character: OnceCell::new(),
        };

        // SAFETY: the handle is valid; its strings live as long as it does.
        unsafe {
            if !ffi::re_ok(handle.as_ptr()) {
                let error = ffi::re_error(handle.as_ptr());
                return Err(copy_bytes(error.data, error.size));
            }
            regex.group_count = ffi::re_group_count(handle.as_ptr()).max(0) as usize;

            unsafe extern "C" fn visit(
                context: *mut c_void,
                name: *const c_char,
                size: usize,
                index: c_int,
            ) {
                // SAFETY: the context is the vector below, and RE2 owns the name.
                unsafe {
                    let names = &mut *context.cast::<Vec<(Vec<u8>, usize)>>();
                    names.push((copy_bytes(name, size), index as usize));
                }
            }
            ffi::re_group_names(handle.as_ptr(), visit, (&raw mut regex.names).cast());
        }
        Ok(regex)
    }

    /// The pattern as RE2 sees it.
    pub fn pattern(&self) -> Vec<u8> {
        // SAFETY: the handle is valid; the bytes are copied while it is.
        unsafe {
            let pattern = ffi::re_pattern(self.handle.as_ptr());
            copy_bytes(pattern.data, pattern.size)
        }
    }

    /// The number of capturing groups, without the whole match.
    pub fn group_count(&self) -> usize {
        self.group_count
    }

    /// The number of instructions, a measure of the memory of the pattern.
    pub fn program_size(&self) -> usize {
        // SAFETY: the handle is valid.
        unsafe { ffi::re_program_size(self.handle.as_ptr()) }.max(0) as usize
    }

    fn raw_match(&self, text: &[u8], start: usize, anchor: Anchor, spans: &mut [Span]) -> bool {
        debug_assert!(start <= text.len());
        // SAFETY: all pointers are valid for the given sizes during the call.
        unsafe {
            ffi::re_match(
                self.handle.as_ptr(),
                text.as_ptr().cast(),
                text.len(),
                start,
                anchor as c_int,
                spans.as_mut_ptr(),
                spans.len(),
            )
        }
    }

    /// Finds the next match at or after `start`, and fills as many groups as `spans` holds.
    ///
    /// RE2 searches bytes, so `\B` can match between the bytes of one character. Such an empty
    /// match is skipped.
    #[inline]
    pub fn find(&self, text: &[u8], start: usize, anchor: Anchor, spans: &mut [Span]) -> bool {
        if start > text.len() {
            return false;
        }
        if !self.has_non_word_boundary || anchor != Anchor::Unanchored {
            return self.raw_match(text, start, anchor, spans);
        }
        self.find_on_boundary(text, start, spans)
    }

    #[cold]
    fn find_on_boundary(&self, text: &[u8], mut start: usize, spans: &mut [Span]) -> bool {
        let mut first = [Span::UNMATCHED];
        let spans = if spans.is_empty() {
            &mut first[..]
        } else {
            spans
        };
        while start <= text.len() && self.raw_match(text, start, Anchor::Unanchored, spans) {
            if !is_inside_character(spans[0], text) {
                return true;
            }
            start = spans[0].start + 1;
            // skipping such matches one by one takes quadratic time
            if let Some(by_character) = self.by_character() {
                return by_character.find(text, start, spans);
            }
        }
        false
    }

    /// `None` if it does not compile: it is larger than the pattern.
    fn by_character(&self) -> Option<&ByCharacter> {
        self.by_character
            .get_or_init(|| {
                let pattern = [b"(?s:.*?)(", &self.pattern()[..], b")"].concat();
                Some(Box::new(ByCharacter {
                    pattern: Regex::new(&pattern, &self.options).ok()?,
                    characters: Regex::new(b"(?s:.*)", &self.options).ok()?,
                }))
            })
            .as_deref()
    }
}

/// An empty match between the bytes of one character.
fn is_inside_character(span: Span, text: &[u8]) -> bool {
    span.is_empty() && span.start < text.len() && text[span.start] & 0xC0 == 0x80
}

impl ByCharacter {
    fn find(&self, text: &[u8], mut start: usize, spans: &mut [Span]) -> bool {
        let mut found = vec![Span::UNMATCHED; spans.len() + 1];
        while start <= text.len() {
            while start < text.len() && text[start] & 0xC0 == 0x80 {
                start += 1;
            }
            let last = if self
                .pattern
                .raw_match(text, start, Anchor::Start, &mut found)
            {
                // group 1 is the match of the original pattern
                if !is_inside_character(found[1], text) {
                    spans.copy_from_slice(&found[1..]);
                    return true;
                }
                found[1].start
            } else {
                // the search ends early at a byte that is not UTF-8
                let mut valid = [Span::UNMATCHED];
                if !self
                    .characters
                    .raw_match(text, start, Anchor::Start, &mut valid)
                {
                    return false;
                }
                valid[0].end
            };
            start = last + 1;
        }
        false
    }
}

impl Drop for Regex {
    fn drop(&mut self) {
        // SAFETY: the handle is owned and dropped once.
        unsafe { ffi::re_delete(self.handle.as_ptr()) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetError {
    NotCompiled,
    OutOfMemory,
    Inconsistent,
    Unknown,
}

pub struct RegexSet(NonNull<ffi::SetHandle>);

impl RegexSet {
    pub fn new(options: &Options, anchor: Anchor) -> RegexSet {
        // SAFETY: re_set_new() never returns null.
        RegexSet(unsafe { NonNull::new_unchecked(ffi::re_set_new(options, anchor as c_int)) })
    }

    /// Fails with the message of RE2.
    pub fn add(&mut self, pattern: &[u8]) -> Result<(), Vec<u8>> {
        unsafe extern "C" fn on_error(context: *mut c_void, message: *const c_char, size: usize) {
            // SAFETY: the context is the vector below, and the shim owns the message.
            unsafe { *context.cast::<Vec<u8>>() = copy_bytes(message, size) }
        }
        let mut error = Vec::new();
        // SAFETY: the pattern and the error outlive the call.
        let added = unsafe {
            ffi::re_set_add(
                self.0.as_ptr(),
                pattern.as_ptr().cast(),
                pattern.len(),
                on_error,
                (&raw mut error).cast(),
            )
        };
        if added { Ok(()) } else { Err(error) }
    }

    pub fn compile(&mut self) -> bool {
        // SAFETY: the handle is valid.
        unsafe { ffi::re_set_compile(self.0.as_ptr()) }
    }

    fn run(
        &self,
        text: &[u8],
        visit: Option<ffi::MatchVisitor>,
        context: *mut c_void,
    ) -> Result<bool, SetError> {
        let mut error = 0;
        // SAFETY: the text outlives the call; the callers match the visitor with its context.
        let matched = unsafe {
            ffi::re_set_match(
                self.0.as_ptr(),
                text.as_ptr().cast(),
                text.len(),
                visit,
                context,
                &mut error,
            )
        };
        match (matched, error) {
            (true, _) => Ok(true),
            (false, 0) => Ok(false),
            (false, 1) => Err(SetError::NotCompiled),
            (false, 2) => Err(SetError::OutOfMemory),
            (false, 3) => Err(SetError::Inconsistent),
            (false, _) => Err(SetError::Unknown),
        }
    }

    pub fn is_match(&self, text: &[u8]) -> Result<bool, SetError> {
        self.run(text, None, std::ptr::null_mut())
    }

    /// The indices of the patterns that match, in ascending order.
    pub fn matches(&self, text: &[u8]) -> Result<Vec<i32>, SetError> {
        unsafe extern "C" fn visit(context: *mut c_void, indices: *const c_int, count: usize) {
            // SAFETY: the context is the vector below; the shim passes a valid array.
            unsafe {
                (*context.cast::<Vec<i32>>())
                    .extend_from_slice(std::slice::from_raw_parts(indices, count));
            }
        }
        let mut found = Vec::new();
        if self.run(text, Some(visit), (&raw mut found).cast())? {
            found.sort_unstable();
        }
        Ok(found)
    }
}

impl Drop for RegexSet {
    fn drop(&mut self) {
        // SAFETY: the handle is owned and dropped once.
        unsafe { ffi::re_set_delete(self.0.as_ptr()) }
    }
}

pub fn default_max_mem() -> i64 {
    // SAFETY: no arguments.
    unsafe { ffi::re_default_max_mem() }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPTIONS: Options = Options {
        case_sensitive: true,
        one_line: true,
        dot_nl: false,
        max_mem: 0,
    };

    #[test]
    fn finds_groups() {
        let regex = Regex::new(b"(a)(x)?(?P<n>b)", &OPTIONS).ok().unwrap();
        assert_eq!(regex.group_count(), 3);
        assert_eq!(regex.names, vec![(b"n".to_vec(), 3)]);
        let mut spans = [Span::UNMATCHED; 4];
        assert!(regex.find(b"--ab", 0, Anchor::Unanchored, &mut spans));
        assert_eq!(spans[0], Span { start: 2, end: 4 });
        assert_eq!(spans[2], Span::UNMATCHED);
        assert!(!regex.find(b"--ab", 0, Anchor::Start, &mut spans));
        assert!(!regex.find(b"--ab", 5, Anchor::Unanchored, &mut spans));
    }

    #[test]
    fn handles_more_groups_than_the_shim_keeps_inline() {
        let regex = Regex::new(&b"(a)".repeat(40), &OPTIONS).ok().unwrap();
        let mut spans = vec![Span::UNMATCHED; 41];
        assert!(regex.find(&b"a".repeat(40), 0, Anchor::Unanchored, &mut spans));
        assert_eq!(spans[40], Span { start: 39, end: 40 });
    }

    #[test]
    fn non_word_boundary_stays_between_characters() {
        let regex = Regex::new(br"\B", &OPTIONS).ok().unwrap();
        let text = "é".as_bytes();
        let mut spans = [Span::UNMATCHED];
        assert!(regex.find(text, 0, Anchor::Unanchored, &mut spans));
        assert_eq!(spans[0].start, 0);
        assert!(regex.find(text, 1, Anchor::Unanchored, &mut spans));
        assert_eq!(spans[0].start, 2);
        assert!(regex.find(text, 1, Anchor::Unanchored, &mut []));
    }

    #[test]
    fn reports_errors() {
        assert_eq!(Regex::new(b"(", &OPTIONS).err().unwrap(), b"missing ): (");
    }

    #[test]
    fn matches_a_set() {
        let mut set = RegexSet::new(&OPTIONS, Anchor::Unanchored);
        set.add(b"a").unwrap();
        set.add(b"b").unwrap();
        assert!(set.add(b"(").is_err());
        assert!(set.compile());
        assert_eq!(set.matches(b"ba"), Ok(vec![0, 1]));
        assert_eq!(set.matches(b"b"), Ok(vec![1]));
        assert_eq!(set.is_match(b"c"), Ok(false));
    }
}
