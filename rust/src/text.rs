//! Offsets in UTF-8 text, which may be truncated or malformed when it comes from a buffer.

/// The size that a lead byte promises. A continuation byte counts as 1.
#[inline]
pub fn char_size(lead: u8) -> usize {
    match lead {
        0..=0xBF => 1,
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xFF => 4,
    }
}

/// The size of the character at `index`, limited to the end of the text.
#[inline]
pub fn clamped_char_size(text: &[u8], index: usize) -> usize {
    char_size(text[index]).min(text.len() - index)
}

/// Counts UTF-16 code units from `*from` up to `to`.
///
/// Leaves `*from` on the first character start at or past `to`, so a later call resumes the walk.
#[inline]
pub fn advance_utf16(text: &[u8], from: &mut usize, to: usize) -> usize {
    let mut count = 0;
    while *from < to {
        let lead = text[*from];
        let size = match lead {
            0..=0x7F => 1,
            0x80..=0xDF => 2,
            0xE0..=0xEF => 3,
            0xF0..=0xFF => 4,
        };
        *from += size;
        count += if size == 4 { 2 } else { 1 };
    }
    count
}

#[inline]
fn is_continuation(byte: u8) -> bool {
    byte & 0xC0 == 0x80
}

/// Counts UTF-16 code units of a slice that has only whole characters.
fn count_utf16(text: &[u8]) -> usize {
    // small counters let the compiler use vector instructions; at most 2 for each byte
    text.chunks(127)
        .map(|chunk| {
            let count = chunk.iter().fold(0u8, |count, &byte| {
                count + u8::from(!is_continuation(byte)) + u8::from(byte >= 0xF0)
            });
            usize::from(count)
        })
        .sum()
}

/// Like [`advance_utf16`], but fast for well-formed text.
pub fn advance_utf16_in_string(text: &[u8], from: &mut usize, to: usize) -> usize {
    let is_boundary = |index: usize| text.get(index).is_none_or(|&byte| !is_continuation(byte));
    // \C in a pattern can split a character
    if *from <= to && is_boundary(*from) && is_boundary(to) {
        let count = count_utf16(&text[*from..to]);
        *from = to;
        count
    } else {
        advance_utf16(text, from, to)
    }
}

/// The length of valid UTF-8 text in UTF-16 code units, or an estimate for malformed text.
pub fn utf16_length(text: &[u8]) -> usize {
    let mut from = 0;
    advance_utf16(text, &mut from, text.len())
}

/// About how many bytes there are between two marks.
pub const MARK_DISTANCE: usize = 512;

/// Positions of characters at regular distances in a well-formed text, the first one at the start.
pub fn mark_positions(text: &[u8]) -> Vec<Position> {
    let mut marks = Vec::with_capacity(text.len() / MARK_DISTANCE + 1);
    let mut mark = Position::default();
    loop {
        marks.push(mark);
        let mut next = mark.byte + MARK_DISTANCE;
        while text.get(next).is_some_and(|&byte| is_continuation(byte)) {
            next += 1;
        }
        if next >= text.len() {
            return marks;
        }
        mark.index += count_utf16(&text[mark.byte..next]);
        mark.byte = next;
    }
}

/// The first position at or past `index`. It is past it if `index` is inside a surrogate pair.
fn skip_utf16(text: &[u8], mut from: Position, index: usize) -> Position {
    while from.index < index && from.byte < text.len() {
        let size = char_size(text[from.byte]);
        from.byte += size;
        from.index += if size == 4 { 2 } else { 1 };
    }
    from.byte = from.byte.min(text.len());
    from
}

/// A position in both encodings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Position {
    pub index: usize,
    pub byte: usize,
}

/// A text to search, with what is needed to convert its offsets.
#[derive(Clone, Copy)]
pub struct Subject<'a> {
    pub bytes: &'a [u8],
    /// In units of `lastIndex`: bytes for a buffer, UTF-16 code units for a string.
    pub length: usize,
    pub is_buffer: bool,
    /// Byte offsets equal UTF-16 offsets.
    pub is_ascii: bool,
}

impl<'a> Subject<'a> {
    pub fn buffer(bytes: &'a [u8]) -> Self {
        Subject {
            bytes,
            length: bytes.len(),
            is_buffer: true,
            is_ascii: false,
        }
    }

    /// `length` is the length of the string in UTF-16 code units.
    pub fn string(bytes: &'a [u8], length: usize) -> Self {
        Subject {
            bytes,
            length,
            is_buffer: false,
            // any other character has more bytes than UTF-16 code units
            is_ascii: length == bytes.len(),
        }
    }

    #[inline]
    pub fn has_byte_offsets(&self) -> bool {
        self.is_buffer || self.is_ascii
    }

    /// The distance between two byte offsets in units of `lastIndex`.
    #[inline]
    pub fn distance(&self, from: usize, to: usize) -> usize {
        if self.has_byte_offsets() {
            to - from
        } else {
            let mut from = from;
            advance_utf16_in_string(self.bytes, &mut from, to)
        }
    }

    /// The position of `index`, or `None` if it is out of range. `hint` is any known position.
    ///
    /// An index inside a surrogate pair moves to the end of the pair: UTF-8 has no such place.
    #[inline]
    pub fn locate(&self, index: usize, hint: Position) -> Option<Position> {
        if index > self.length {
            None
        } else if self.has_byte_offsets() || index == 0 {
            Some(Position { index, byte: index })
        } else if index == self.length {
            Some(Position {
                index,
                byte: self.bytes.len(),
            })
        } else if hint.index <= index {
            Some(skip_utf16(self.bytes, hint, index))
        } else {
            Some(skip_utf16(self.bytes, Position::default(), index))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIXED: &str = "aé中😀b";

    fn mixed() -> Subject<'static> {
        Subject::string(MIXED.as_bytes(), MIXED.encode_utf16().count())
    }

    #[test]
    fn measures_characters() {
        for ch in MIXED.chars() {
            let mut buffer = [0; 4];
            let bytes = ch.encode_utf8(&mut buffer).as_bytes();
            assert_eq!(char_size(bytes[0]), bytes.len());
            assert_eq!(utf16_length(bytes), ch.len_utf16());
        }
        assert_eq!(clamped_char_size(b"a\xF0\x9F", 1), 2);
        assert_eq!(utf16_length(b"a\xF0\x9F"), 3);
    }

    #[test]
    fn resumes_a_walk() {
        let text = MIXED.as_bytes();
        let mut from = 0;
        assert_eq!(advance_utf16(text, &mut from, 3), 2);
        assert_eq!(advance_utf16(text, &mut from, text.len()), 4);
        assert_eq!(from, text.len());
    }

    #[test]
    fn marks_positions() {
        let text = MIXED.repeat(300);
        let subject = Subject::string(text.as_bytes(), text.encode_utf16().count());
        let marks = mark_positions(text.as_bytes());
        assert_eq!(marks.len(), text.len().div_ceil(MARK_DISTANCE));
        for mark in marks {
            assert_eq!(subject.locate(mark.index, Position::default()), Some(mark));
        }
        assert_eq!(mark_positions(b""), [Position::default()]);
    }

    #[test]
    fn counts_like_the_walk() {
        let text = MIXED.repeat(100);
        let bytes = text.as_bytes();
        for from in 0..40 {
            for to in (from..bytes.len()).step_by(7) {
                let (mut fast, mut slow) = (from, from);
                assert_eq!(
                    advance_utf16_in_string(bytes, &mut fast, to),
                    advance_utf16(bytes, &mut slow, to)
                );
                assert_eq!(fast, slow);
            }
        }
    }

    #[test]
    fn locates_every_index() {
        let subject = mixed();
        assert_eq!(subject.length, 6);
        let expected = [(0, 0), (1, 1), (2, 3), (3, 6), (5, 10), (5, 10), (6, 11)];
        for (index, &(expected, byte)) in expected.iter().enumerate() {
            for hint in [(0, 0), (1, 1), (3, 6), (5, 10), (6, 11)] {
                let hint = Position {
                    index: hint.0,
                    byte: hint.1,
                };
                let expected = Position {
                    index: expected,
                    byte,
                };
                assert_eq!(subject.locate(index, hint), Some(expected));
            }
        }
        assert_eq!(subject.locate(7, Position::default()), None);
    }

    #[test]
    fn converts_distances() {
        assert_eq!(mixed().distance(1, 10), 4);
        assert_eq!(Subject::buffer(MIXED.as_bytes()).distance(1, 10), 9);
        assert!(Subject::string(b"abc", 3).is_ascii);
        assert!(!mixed().is_ascii);
    }
}
