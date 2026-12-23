//! `replace()`: `String.prototype.replace()` with the first two arguments swapped.

use super::{Re2, Spans, piece, receiver};
use crate::engine::Span;
use crate::env::EnvData;
use crate::flags::Flags;
use crate::input::{Input, TextBuffer, binary_data, is_binary, to_subject};
use crate::napi::{Call, Env, INVALID_LENGTH, Kind, Result, Value};
use crate::text::{
    Position, Subject, advance_utf16, advance_utf16_in_string, char_size, clamped_char_size,
};

/// A part of a parsed replacement.
#[derive(Debug, PartialEq, Eq)]
enum Part<'t> {
    Text(&'t [u8]),
    /// `$1`, `$<name>`, and `$&` as group 0
    Group(usize),
    /// `` $` ``
    Before,
    /// `$'`
    After,
}

/// Parses a replacement. A reference to a group that does not exist is plain text.
fn parse_template<'t>(
    template: &'t [u8],
    group_count: usize,
    names: &[(Vec<u8>, usize)],
) -> Vec<Part<'t>> {
    let mut parts = Vec::new();
    let mut text_start = 0;
    let mut i = 0;

    while i < template.len() {
        if template[i] != b'$' {
            // a character at a time: a truncated one can hide a `$`
            i += char_size(template[i]);
            continue;
        }

        let digit = |index: usize| match template.get(index) {
            Some(digit @ b'0'..=b'9') => Some(usize::from(digit - b'0')),
            _ => None,
        };
        let exists = |group: &usize| (1..=group_count).contains(group);
        // the part and the size of its text
        let found = match template.get(i + 1) {
            Some(b'$') => Some((Some(Part::Text(b"$")), 2)),
            Some(b'&') => Some((Some(Part::Group(0)), 2)),
            Some(b'`') => Some((Some(Part::Before), 2)),
            Some(b'\'') => Some((Some(Part::After), 2)),
            Some(b'0'..=b'9') => {
                let one = digit(i + 1);
                let two = one.zip(digit(i + 2)).map(|(tens, ones)| tens * 10 + ones);
                match (two.filter(exists), one.filter(exists)) {
                    (Some(group), _) => Some((Some(Part::Group(group)), 3)),
                    (None, Some(group)) => Some((Some(Part::Group(group)), 2)),
                    (None, None) => None,
                }
            }
            Some(b'<') if !names.is_empty() => {
                let rest = &template[i + 2..];
                rest.iter().position(|&ch| ch == b'>').map(|size| {
                    // an unknown name stands for nothing
                    let group = names.iter().find(|(name, _)| name == &rest[..size]);
                    (group.map(|&(_, index)| Part::Group(index)), size + 3)
                })
            }
            _ => None,
        };

        if let Some((part, size)) = found {
            if text_start < i {
                parts.push(Part::Text(&template[text_start..i]));
            }
            parts.extend(part);
            i += size;
            text_start = i;
        } else {
            i += 1;
        }
    }

    if text_start < template.len() {
        parts.push(Part::Text(&template[text_start..]));
    }
    parts
}

trait Sink {
    fn append(&mut self, bytes: &[u8]);
    fn is_full(&self) -> bool;
}

impl Sink for Vec<u8> {
    #[inline]
    fn append(&mut self, bytes: &[u8]) {
        self.extend_from_slice(bytes);
    }

    #[inline]
    fn is_full(&self) -> bool {
        false
    }
}

/// Only measures the result.
struct Budget {
    used: usize,
    limit: usize,
}

impl Sink for Budget {
    #[inline]
    fn append(&mut self, bytes: &[u8]) {
        self.used += bytes.len();
    }

    #[inline]
    fn is_full(&self) -> bool {
        self.used > self.limit
    }
}

/// The largest result in bytes. V8 refuses UTF-8 input over the maximum length of a string, even
/// if its UTF-16 length would fit. A buffer has no practical limit: twice the subject keeps large
/// inputs working.
fn result_limit(subject: Subject<'_>, data: &EnvData) -> usize {
    let limit = data.helpers.max_string_length;
    if subject.is_buffer {
        limit.max(subject.bytes.len() * 2)
    } else {
        limit
    }
}

/// Only `$'` and `` $` `` can repeat the whole subject for every match.
fn can_exceed(limit: usize, subject: Subject<'_>, template: &[u8], parts: &[Part<'_>]) -> bool {
    let repeats = parts
        .iter()
        .filter(|part| matches!(part, Part::Before | Part::After))
        .count();
    // floating point: the product can overflow an integer, and only its magnitude matters
    let size = subject.bytes.len() as f64;
    size + (size + 1.0) * (2.0 * template.len() as f64 + repeats as f64 * size) > limit as f64
}

/// Where the search starts.
fn first_position(re2: &Re2, located: Position) -> Position {
    if re2.flags.has(Flags::STICKY) && !re2.flags.has(Flags::GLOBAL) {
        located
    } else {
        Position::default()
    }
}

/// Copies the character after an empty match, and returns where the next search starts.
#[inline]
fn step(sink: &mut impl Sink, text: &[u8], found: Span) -> usize {
    if found.is_empty() && found.start < text.len() {
        let end = found.start + clamped_char_size(text, found.start);
        sink.append(&text[found.start..end]);
        end
    } else {
        found.end
    }
}

/// Appends the result to the sink. Returns the first match, and stops early if the sink is full.
fn replace_with_template(
    sink: &mut impl Sink,
    re2: &Re2,
    text: &[u8],
    start: usize,
    parts: &[Part<'_>],
) -> Option<Span> {
    let groups = parts.iter().map(|part| match part {
        Part::Group(group) => group + 1,
        _ => 1,
    });
    let mut spans = Spans::new(groups.max().unwrap_or(1));
    let spans = spans.as_mut();

    let mut first = None;
    let mut byte = start;
    sink.append(&text[..start]);

    while re2.regex.find(text, byte, re2.anchor(), spans) {
        let found = spans[0];
        first.get_or_insert(found);
        sink.append(&text[byte..found.start]);
        for part in parts {
            match *part {
                Part::Text(literal) => sink.append(literal),
                Part::Group(group) => sink.append(spans[group].of(text).unwrap_or_default()),
                Part::Before => sink.append(&text[..found.start]),
                Part::After => sink.append(&text[found.end..]),
            }
        }
        if sink.is_full() {
            return first;
        }
        byte = step(sink, text, found);
        if !re2.flags.has(Flags::GLOBAL) || found.start == text.len() {
            break;
        }
    }

    sink.append(&text[byte..]);
    first
}

/// Calls the replacer for every match. It can run any JavaScript, so the subject must not depend
/// on memory that JavaScript owns.
fn replace_with_function<'a>(
    call: &Call<'a, EnvData>,
    re2: &Re2,
    subject: Subject<'_>,
    start: Position,
    value: Value<'a>,
    use_buffers: bool,
) -> Result<(Vec<u8>, bool)> {
    let env = call.env;
    let text = subject.bytes;
    let replacer = call.args[1];
    let this = env.global()?;
    let has_names = !re2.regex.names.is_empty();
    let groups_maker = re2.groups_maker(env, call.data)?;
    let is_global = re2.flags.has(Flags::GLOBAL);
    let limit = result_limit(subject, call.data);

    // captures have the type that the replacer asks for, not the type of the subject
    let captured = Subject {
        is_buffer: use_buffers,
        is_ascii: subject.is_ascii || (!use_buffers && text.is_ascii()),
        ..subject
    };
    // one walk for all matches: a walk from the start for each match is quadratic
    let has_byte_offsets = use_buffers || subject.is_ascii;
    let (mut utf16_index, mut utf16_walk) = (0, 0);

    let mut spans = Spans::new(re2.regex.group_count() + 1);
    let spans = spans.as_mut();
    let mut result = text[..start.byte].to_vec();
    let mut byte = start.byte;
    let mut has_match = false;
    let mut args = Vec::with_capacity(spans.len() + 3);

    while re2.regex.find(text, byte, re2.anchor(), spans) {
        has_match = true;
        let found = spans[0];
        let position = if has_byte_offsets {
            found.start
        } else {
            utf16_index += if subject.is_buffer {
                advance_utf16(text, &mut utf16_walk, found.start)
            } else {
                advance_utf16_in_string(text, &mut utf16_walk, found.start)
            };
            utf16_index
        };
        if !is_global && re2.flags.has(Flags::STICKY) {
            let index = start.index + subject.distance(start.byte, found.end);
            re2.last_index.set(index);
        }
        result.extend_from_slice(&text[byte..found.start]);

        env.scoped(|env| {
            args.clear();
            for span in &*spans {
                args.push(match span.of(text) {
                    Some(bytes) => piece(env, captured, bytes)?,
                    None => env.undefined()?,
                });
            }
            let groups = if has_names {
                Some(call.data.helpers.make_groups(env, groups_maker, &args)?)
            } else {
                None
            };
            args.push(env.size(position)?);
            args.push(value);
            args.extend(groups);

            let replacement = env.call(this, replacer, &args)?;
            // SAFETY: the bytes are copied before any JavaScript runs.
            if let Some(bytes) = unsafe { binary_data(env, call.data, replacement) }? {
                result.extend_from_slice(bytes);
            } else {
                let replacement = env.coerce_to_string(replacement)?;
                result.append(&mut env.utf8(replacement)?);
            }
            Ok(())
        })?;
        if result.len() > limit {
            return Err(INVALID_LENGTH);
        }

        byte = step(&mut result, text, found);
        if !is_global || found.start == text.len() {
            break;
        }
    }

    result.extend_from_slice(&text[byte..]);
    if result.len() > limit {
        return Err(INVALID_LENGTH);
    }
    Ok((result, has_match))
}

/// Reads `replacer.useBuffers`.
fn uses_buffers<'a>(env: Env<'a>, replacer: Value<'a>) -> Result<bool> {
    let flag = env.get(replacer, c"useBuffers")?;
    Ok(match env.kind(flag)? {
        Kind::Undefined | Kind::Null => false,
        Kind::Boolean => env.is_true(flag)?,
        Kind::Number => env.as_number(flag)? != 0.0,
        Kind::String => env.string_length(flag)?.is_some_and(|length| length > 0),
        _ => true,
    })
}

pub fn replace<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    let env = call.env;
    let re2 = receiver(call)?;
    let replacement = call.args[1];

    // ECMA-262 order: these conversions can run JavaScript, so they precede the reading
    let value = to_subject(env, call.data, call.args[0])?;
    let kind = env.kind(replacement)?;
    let has_replacer = kind == Kind::Function;
    let mut use_buffers = false;
    let mut template = Vec::new();
    let mut is_binary_template = false;
    if has_replacer {
        use_buffers = uses_buffers(env, replacement)?;
    } else if kind == Kind::String {
        template = env.utf8(replacement)?;
    } else if is_binary(env, call.data, replacement)? {
        is_binary_template = true;
    } else {
        template = env.utf8(env.coerce_to_string(replacement)?)?;
    }

    let mut buffer = TextBuffer::new();
    // SAFETY: the input is detached before a replacer runs, and nothing else runs JavaScript.
    let mut input = unsafe { Input::read(env, call.data, value, &re2.last_index, &mut buffer) }?;
    re2.report_text(env, input.subject().bytes.len());
    let Some(located) = input.locate(re2.last_index.get()) else {
        return Ok(value);
    };
    let start = first_position(re2, located);

    let (result, has_match) = if has_replacer {
        input.detach();
        replace_with_function(call, re2, input.subject(), start, value, use_buffers)?
    } else {
        let subject = input.subject();
        let template = if is_binary_template {
            // SAFETY: no JavaScript runs while the bytes are in use.
            unsafe { binary_data(env, call.data, replacement) }?.unwrap_or_default()
        } else {
            &template
        };
        let parts = parse_template(template, re2.regex.group_count(), &re2.regex.names);
        let limit = result_limit(subject, call.data);
        let mut result = Vec::new();
        if !can_exceed(limit, subject, template, &parts) {
            result.reserve(subject.bytes.len() + template.len());
        } else {
            // measure first, or a small input could take a lot of memory before it fails
            let mut budget = Budget { used: 0, limit };
            replace_with_template(&mut budget, re2, subject.bytes, start.byte, &parts);
            if budget.is_full() {
                return Err(INVALID_LENGTH);
            }
            if result.try_reserve_exact(budget.used).is_err() {
                return Err(INVALID_LENGTH);
            }
        }
        let first = replace_with_template(&mut result, re2, subject.bytes, start.byte, &parts);
        if let Some(found) = first
            && re2.flags.has(Flags::STICKY)
        {
            let index = start.index + subject.distance(start.byte, found.end);
            re2.last_index.set(index);
        }
        (result, first.is_some())
    };

    let is_sticky = re2.flags.has(Flags::STICKY);
    if re2.flags.has(Flags::GLOBAL) || (is_sticky && !has_match) {
        re2.last_index.set(0);
    }

    let subject = input.subject();
    if subject.is_buffer {
        env.buffer(&result)
    } else if !has_match && subject.is_ascii {
        // any other text can hold lone surrogates, which the conversion replaced
        Ok(value)
    } else {
        env.string(&result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(template: &[u8]) -> Vec<Part<'_>> {
        parse_template(template, 2, &[(b"n".to_vec(), 2)])
    }

    #[test]
    fn parses_references() {
        assert_eq!(
            parse(b"a$&b$1$02$`$'$<n>$$"),
            [
                Part::Text(b"a"),
                Part::Group(0),
                Part::Text(b"b"),
                Part::Group(1),
                Part::Group(2),
                Part::Before,
                Part::After,
                Part::Group(2),
                Part::Text(b"$"),
            ]
        );
        assert_eq!(parse(b"$13"), [Part::Group(1), Part::Text(b"3")]);
    }

    #[test]
    fn keeps_unknown_references() {
        for text in [
            &b"$"[..],
            b"$0",
            b"$00",
            b"$3",
            b"$34",
            b"$<n",
            b"$x",
            b"$\xC3",
        ] {
            assert_eq!(parse(text), [Part::Text(text)]);
        }
        assert_eq!(parse(b"$<x>a"), [Part::Text(b"a")]);
        assert_eq!(parse_template(b"$<n>", 1, &[]), [Part::Text(b"$<n>")]);
        assert_eq!(parse(b""), []);
    }
}
