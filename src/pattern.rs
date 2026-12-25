//! Translation of `RegExp` syntax to the syntax of RE2.

use crate::text::{char_size, clamped_char_size};
use crate::unicode_properties::{BINARY_PROPERTIES, Ranges, SCRIPT_EXTENSIONS};

/// Long names of `General_Category` values, sorted by bytes.
static GENERAL_CATEGORIES: &[(&str, &str)] = &[
    ("Cased_Letter", "LC"),
    ("Close_Punctuation", "Pe"),
    ("Connector_Punctuation", "Pc"),
    ("Control", "Cc"),
    ("Currency_Symbol", "Sc"),
    ("Dash_Punctuation", "Pd"),
    ("Decimal_Number", "Nd"),
    ("Enclosing_Mark", "Me"),
    ("Final_Punctuation", "Pf"),
    ("Format", "Cf"),
    ("Initial_Punctuation", "Pi"),
    ("Letter", "L"),
    ("Letter_Number", "Nl"),
    ("Line_Separator", "Zl"),
    ("Lowercase_Letter", "Ll"),
    ("Mark", "M"),
    ("Math_Symbol", "Sm"),
    ("Modifier_Letter", "Lm"),
    ("Modifier_Symbol", "Sk"),
    ("Nonspacing_Mark", "Mn"),
    ("Number", "N"),
    ("Open_Punctuation", "Ps"),
    ("Other", "C"),
    ("Other_Letter", "Lo"),
    ("Other_Number", "No"),
    ("Other_Punctuation", "Po"),
    ("Other_Symbol", "So"),
    ("Paragraph_Separator", "Zp"),
    ("Private_Use", "Co"),
    ("Punctuation", "P"),
    ("Separator", "Z"),
    ("Space_Separator", "Zs"),
    ("Spacing_Mark", "Mc"),
    ("Surrogate", "Cs"),
    ("Symbol", "S"),
    ("Titlecase_Letter", "Lt"),
    ("Unassigned", "Cn"),
    ("Uppercase_Letter", "Lu"),
];

const MAX_CODE_POINT: u32 = 0x10_FFFF;

/// The size of `\uXXXX`.
const ESCAPE_SIZE: usize = 6;

fn lookup<T: Copy>(table: &[(&str, T)], name: &[u8]) -> Option<T> {
    table
        .binary_search_by(|(key, _)| key.as_bytes().cmp(name))
        .ok()
        .map(|index| table[index].1)
}

fn strip_prefix<'a>(name: &'a [u8], prefixes: &[&str]) -> Option<&'a [u8]> {
    prefixes
        .iter()
        .find_map(|prefix| name.strip_prefix(prefix.as_bytes()))
        .filter(|rest| !rest.is_empty())
}

fn push_range(out: &mut Vec<u8>, lo: u32, hi: u32) {
    let text = if lo == hi {
        format!("\\x{{{lo:X}}}")
    } else {
        format!("\\x{{{lo:X}}}-\\x{{{hi:X}}}")
    };
    out.extend_from_slice(text.as_bytes());
}

/// Pushes the ranges between the given ones.
fn push_complement(out: &mut Vec<u8>, ranges: Ranges) {
    let mut cursor = 0;
    for &(lo, hi) in ranges {
        if cursor < lo {
            push_range(out, cursor, lo - 1);
        }
        cursor = hi + 1;
    }
    if cursor <= MAX_CODE_POINT {
        push_range(out, cursor, MAX_CODE_POINT);
    }
}

fn push_property(out: &mut Vec<u8>, ranges: Ranges, negate: bool, in_class: bool) {
    let mut class = Vec::new();
    if negate {
        // not `[^...]`: ECMA-262 takes the complement before the `i` flag adds the other case, and
        // RE2 would do that after
        push_complement(&mut class, ranges);
    } else {
        for &(lo, hi) in ranges {
            push_range(&mut class, lo, hi);
        }
    }
    if in_class {
        out.extend_from_slice(&class);
    } else if class.is_empty() {
        out.extend_from_slice(b"[^\\x{0}-\\x{10FFFF}]"); // \P{Any}
    } else {
        out.push(b'[');
        out.extend_from_slice(&class);
        out.push(b']');
    }
}

/// The code unit of a `\uXXXX` escape at the start of the text.
fn escaped_unit(text: &[u8]) -> Option<u32> {
    let digits = text.strip_prefix(b"\\u")?.get(..4)?;
    digits.iter().try_fold(0, |unit, &digit| {
        Some(unit * 16 + char::from(digit).to_digit(16)?)
    })
}

/// The code point of two `\uXXXX` escapes that make a surrogate pair.
fn escaped_pair(text: &[u8]) -> Option<u32> {
    let lead = escaped_unit(text).filter(|unit| (0xD800..0xDC00).contains(unit))?;
    let trail =
        escaped_unit(&text[ESCAPE_SIZE..]).filter(|unit| (0xDC00..0xE000).contains(unit))?;
    Some(0x1_0000 + ((lead - 0xD800) << 10) + (trail - 0xDC00))
}

/// Translates `\p{...}` or `\P{...}`; `escape` is the letter, `name` the text in braces.
fn push_unicode_class(out: &mut Vec<u8>, escape: u8, mut name: &[u8], in_class: bool) {
    let negate = escape == b'P';

    // RE2 has no native Script_Extensions: expand it to code point ranges
    if let Some(ranges) = strip_prefix(name, &["Script_Extensions=", "scx="])
        .and_then(|script| lookup(SCRIPT_EXTENSIONS, script))
    {
        return push_property(out, ranges, negate, in_class);
    }

    if let Some(category) = strip_prefix(name, &["General_Category=", "gc="]) {
        name = category;
    }

    if let Some(ranges) = lookup(BINARY_PROPERTIES, name) {
        return push_property(out, ranges, negate, in_class);
    }

    // RE2 knows short General_Category names and Script names
    if let Some(short) = lookup(GENERAL_CATEGORIES, name) {
        name = short.as_bytes();
    } else if let Some(script) = strip_prefix(name, &["Script=", "sc="]) {
        name = script;
    }

    out.extend_from_slice(&[b'\\', escape]);
    if name.len() == 1 {
        out.extend_from_slice(name);
    } else {
        out.push(b'{');
        out.extend_from_slice(name);
        out.push(b'}');
    }
}

/// The size of a class like `[:alpha:]` at the start of the text.
fn named_class_size(text: &[u8]) -> Option<usize> {
    let name = text.strip_prefix(b"[:")?;
    let size = name.windows(2).position(|pair| pair == b":]")?;
    Some(size + 4)
}

/// Returns the pattern in the syntax of RE2, or `None` if it can be used as is.
pub fn translate(pattern: &[u8], multiline: bool) -> Option<Vec<u8>> {
    if pattern.is_empty() {
        return Some(b"(?:)".to_vec());
    }

    let size = pattern.len();
    let mut out = Vec::with_capacity(size + 16);
    let mut changed = false;
    let mut in_class = false;

    if multiline {
        out.extend_from_slice(b"(?m)");
        changed = true;
    }

    let mut i = 0;
    while i < size {
        let ch = pattern[i];
        match ch {
            b'\\' if i + 1 < size => {
                let escape = pattern[i + 1];
                let next = pattern.get(i + 2).copied();
                match (escape, next) {
                    (b'b', _) if in_class => {
                        out.extend_from_slice(b"\\x08");
                        i += 2;
                        changed = true;
                    }
                    (b'c', Some(letter)) if letter.is_ascii_alphabetic() => {
                        out.extend_from_slice(format!("\\x{:02X}", letter & 31).as_bytes());
                        i += 3;
                        changed = true;
                    }
                    (b'u', Some(digit)) if digit.is_ascii_hexdigit() => {
                        if let Some(code_point) = escaped_pair(&pattern[i..]) {
                            push_range(&mut out, code_point, code_point);
                            i += 2 * ESCAPE_SIZE;
                            changed = true;
                            continue;
                        }
                        let digits = pattern[i + 2..]
                            .iter()
                            .take(4)
                            .take_while(|digit| digit.is_ascii_hexdigit())
                            .count();
                        out.extend_from_slice(b"\\x{");
                        out.extend_from_slice(&pattern[i + 2..i + 2 + digits]);
                        out.push(b'}');
                        i += 2 + digits;
                        changed = true;
                    }
                    (b'u', Some(b'{')) => {
                        out.extend_from_slice(b"\\x");
                        i += 2;
                        changed = true;
                    }
                    (b'p' | b'P', Some(b'{')) if pattern[i + 3..].contains(&b'}') => {
                        let start = i + 3;
                        let end = start
                            + pattern[start..]
                                .iter()
                                .position(|&ch| ch == b'}')
                                .unwrap_or_default();
                        push_unicode_class(&mut out, escape, &pattern[start..end], in_class);
                        i = end + 1;
                        changed = true;
                    }
                    _ => {
                        let end = i + 1 + clamped_char_size(pattern, i + 1);
                        out.extend_from_slice(&pattern[i..end]);
                        i = end;
                    }
                }
                continue;
            }
            b'/' => {
                out.extend_from_slice(b"\\/");
                i += 1;
                changed = true;
                continue;
            }
            b'(' if pattern[i + 1..].starts_with(b"?<")
                && !matches!(pattern.get(i + 3), Some(b'=' | b'!')) =>
            {
                out.extend_from_slice(b"(?P<");
                i += 3;
                changed = true;
                continue;
            }
            b'[' if !in_class => {
                in_class = true;
                let mut end = i + 1;
                // for RE2 a `]` at the start is a character of the class
                for start in *b"^]" {
                    end += usize::from(pattern.get(end) == Some(&start));
                }
                out.extend_from_slice(&pattern[i..end]);
                i = end;
                continue;
            }
            b'[' => {
                let end = i + named_class_size(&pattern[i..]).unwrap_or(1);
                out.extend_from_slice(&pattern[i..end]);
                i = end;
                continue;
            }
            b']' => in_class = false,
            _ => {}
        }
        let end = i + clamped_char_size(pattern, i);
        out.extend_from_slice(&pattern[i..end]);
        i = end;
    }

    changed.then_some(out)
}

/// The `source` property: the pattern with its unescaped slashes escaped.
pub fn escape_source(pattern: &[u8]) -> Vec<u8> {
    if pattern.is_empty() {
        return b"(?:)".to_vec();
    }
    let mut out = Vec::with_capacity(pattern.len());
    let mut escaped = false;
    let mut i = 0;
    while i < pattern.len() {
        let ch = pattern[i];
        if ch == b'/' && !escaped {
            out.push(b'\\');
        }
        escaped = ch == b'\\' && !escaped;
        let end = pattern.len().min(i + char_size(ch));
        out.extend_from_slice(&pattern[i..end]);
        i = end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(pattern: &str) -> String {
        translate(pattern.as_bytes(), false)
            .map(|out| String::from_utf8(out).unwrap())
            .unwrap_or_else(|| format!("same:{pattern}"))
    }

    #[test]
    fn tables_are_sorted() {
        assert!(GENERAL_CATEGORIES.is_sorted_by(|a, b| a.0 < b.0));
        assert!(BINARY_PROPERTIES.is_sorted_by(|a, b| a.0 < b.0));
        assert!(SCRIPT_EXTENSIONS.is_sorted_by(|a, b| a.0 < b.0));
    }

    #[test]
    fn keeps_plain_patterns() {
        assert_eq!(text("a(b)[c]\\d\\\\é"), "same:a(b)[c]\\d\\\\é");
        assert_eq!(text("\\"), "same:\\");
        assert_eq!(text("\\u"), "same:\\u");
        assert_eq!(text("\\c1"), "same:\\c1");
        assert_eq!(text("\\p{L"), "same:\\p{L");
    }

    #[test]
    fn translates_escapes() {
        assert_eq!(text(""), "(?:)");
        assert_eq!(text("\\cA\\cZ\\ca\\cz"), "\\x01\\x1A\\x01\\x1A");
        assert_eq!(text("\\u00e9f"), "\\x{00e9}f");
        assert_eq!(text("\\u12-"), "\\x{12}-");
        assert_eq!(text("\\u{1F600}"), "\\x{1F600}");
        assert_eq!(text("\\ud83d\\uDE00"), "\\x{1F600}");
        assert_eq!(text("\\ud83d"), "\\x{d83d}");
        assert_eq!(text("\\ud83d\\ude0"), "\\x{d83d}\\x{de0}");
        assert_eq!(text("\\ud83d\\u{de00}"), "\\x{d83d}\\x{de00}");
        assert_eq!(text("\\ud83dé"), "\\x{d83d}é");
        assert_eq!(text("a/b"), "a\\/b");
        assert_eq!(text("a\\/b"), "same:a\\/b");
        assert_eq!(translate(b"^a", true).unwrap(), b"(?m)^a");
        assert_eq!(translate(b"", true).unwrap(), b"(?:)");
    }

    #[test]
    fn translates_groups() {
        assert_eq!(text("(?<n>a)"), "(?P<n>a)");
        assert_eq!(text("(?<=a)(?<!b)"), "same:(?<=a)(?<!b)");
        assert_eq!(text("(?<"), "(?P<");
    }

    #[test]
    fn translates_unicode_classes() {
        assert_eq!(text("\\p{Letter}"), "\\pL");
        assert_eq!(text("\\P{gc=Lu}"), "\\P{Lu}");
        assert_eq!(text("\\p{Script=Latin}"), "\\p{Latin}");
        assert_eq!(text("\\p{ASCII}"), "[\\x{0}-\\x{7F}]");
        assert_eq!(text("\\P{ASCII}"), "[\\x{80}-\\x{10FFFF}]");
        assert_eq!(text("\\P{Any}"), "[^\\x{0}-\\x{10FFFF}]");
        assert_eq!(text("[\\P{ASCII}]"), "[\\x{80}-\\x{10FFFF}]");
        assert!(text("\\p{scx=Hani}").starts_with("[\\x{B7}\\x{2E80}-"));
    }

    #[test]
    fn translates_backspaces() {
        assert_eq!(text("[\\b]"), "[\\x08]");
        assert_eq!(text("\\b[^a\\b-\\n]\\b"), "\\b[^a\\x08-\\n]\\b");
        assert_eq!(text("[\\\\b]"), "same:[\\\\b]");
        assert_eq!(text("\\[\\b]"), "same:\\[\\b]");
    }

    #[test]
    fn finds_the_end_of_classes() {
        assert_eq!(text("[]\\b]\\b"), "[]\\x08]\\b");
        assert_eq!(text("[^]\\b]\\b"), "[^]\\x08]\\b");
        assert_eq!(text("[]]\\b"), "same:[]]\\b");
        assert_eq!(text("[[]\\b"), "same:[[]\\b");
        assert_eq!(text("[[:alpha:]\\b]\\b"), "[[:alpha:]\\x08]\\b");
        assert_eq!(text("[[:\\b]\\b"), "[[:\\x08]\\b");
        assert_eq!(text("[]\\p{ASCII}]"), "[]\\x{0}-\\x{7F}]");
        for unfinished in ["[", "[^", "[]", "[^]", "[[:"] {
            assert_eq!(text(unfinished), format!("same:{unfinished}"));
        }
    }

    #[test]
    fn keeps_truncated_characters() {
        assert_eq!(translate(b"/\xE2", false).unwrap(), b"\\/\xE2");
        assert_eq!(translate(b"/\\\xE2", false).unwrap(), b"\\/\\\xE2");
        assert_eq!(escape_source(b"/\xF0"), b"\\/\xF0");
    }

    #[test]
    fn escapes_sources() {
        assert_eq!(escape_source(b""), b"(?:)");
        assert_eq!(escape_source(b"a/b\\/c\\\\/d"), b"a\\/b\\/c\\\\\\/d");
    }
}
