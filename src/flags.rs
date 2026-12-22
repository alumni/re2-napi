//! Flags of a regular expression.

use crate::engine::Options;

/// A set of flags. `lib/helpers.js` uses the same bits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flags(pub u8);

impl Flags {
    pub const HAS_INDICES: Flags = Flags(1);
    pub const GLOBAL: Flags = Flags(1 << 1);
    pub const IGNORE_CASE: Flags = Flags(1 << 2);
    pub const MULTILINE: Flags = Flags(1 << 3);
    pub const DOT_ALL: Flags = Flags(1 << 4);
    pub const UNICODE: Flags = Flags(1 << 5);
    pub const STICKY: Flags = Flags(1 << 6);

    /// In the order of the `flags` property.
    const LETTERS: [(u8, Flags); 7] = [
        (b'd', Flags::HAS_INDICES),
        (b'g', Flags::GLOBAL),
        (b'i', Flags::IGNORE_CASE),
        (b'm', Flags::MULTILINE),
        (b's', Flags::DOT_ALL),
        (b'u', Flags::UNICODE),
        (b'y', Flags::STICKY),
    ];

    #[inline]
    pub fn has(self, flags: Flags) -> bool {
        self.0 & flags.0 != 0
    }

    pub fn with(self, flags: Flags) -> Flags {
        Flags(self.0 | flags.0)
    }

    fn from_letter(letter: u8) -> Option<Flags> {
        Flags::LETTERS
            .iter()
            .find(|(candidate, _)| *candidate == letter)
            .map(|&(_, flag)| flag)
    }

    /// Ignores unknown letters.
    pub fn parse(text: &[u8]) -> Flags {
        text.iter()
            .filter_map(|&letter| Flags::from_letter(letter))
            .fold(Flags::default(), Flags::with)
    }

    /// Fails on an unknown letter.
    pub fn parse_strict(text: &[u8]) -> Option<Flags> {
        text.iter().try_fold(Flags::default(), |flags, &letter| {
            Some(flags.with(Flags::from_letter(letter)?))
        })
    }

    /// The `flags` property. RE2 always works in Unicode mode, so there is always a `u`.
    pub fn letters(self) -> Vec<u8> {
        let flags = self.with(Flags::UNICODE);
        Flags::LETTERS
            .iter()
            .filter(|&&(_, flag)| flags.has(flag))
            .map(|&(letter, _)| letter)
            .collect()
    }

    pub fn options(self, max_mem: i64) -> Options {
        Options {
            case_sensitive: !self.has(Flags::IGNORE_CASE),
            // RE2 ignores it in this mode, but its value keeps track of the flag
            one_line: !self.has(Flags::MULTILINE),
            dot_nl: self.has(Flags::DOT_ALL),
            max_mem,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_letters() {
        assert_eq!(Flags::parse(b"ygx"), Flags::GLOBAL.with(Flags::STICKY));
        assert_eq!(Flags::parse(b"ysmigd").letters(), b"dgimsuy");
        assert_eq!(Flags::default().letters(), b"u");
        assert_eq!(Flags::parse_strict(b"gx"), None);
        assert_eq!(Flags::parse_strict(b"g"), Some(Flags::GLOBAL));
    }
}
