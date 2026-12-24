//! `offsets()`: where the matches are, without copies of their text.

use std::ffi::CStr;

use super::{Spans, receiver};
use crate::engine::Span;
use crate::env::EnvData;
use crate::flags::Flags;
use crate::input::{Input, TextBuffer};
use crate::napi::{Call, Env, Error, Kind, Result, Value};
use crate::text::{Position, clamped_char_size};

const BAD_OPTIONS: Error = Error::Type("Expected an object with options as the 2nd argument.");
const BAD_GROUPS: Error = Error::Range("groups must be a non-negative integer");
const BAD_LIMIT: Error = Error::Range("limit must be a positive integer");
const LONG_INPUT: Error = Error::Range("The input is too long for 32-bit offsets.");
const LONG_RESULT: Error = Error::Range("Too many offsets: use the limit option.");

const NUMBER_SIZE: usize = size_of::<i32>();

/// The whole number that `number` is, if it fits in 32 bits.
fn to_count(number: f64) -> Option<usize> {
    ((0.0..=f64::from(u32::MAX)).contains(&number) && number.fract() == 0.0)
        .then_some(number as usize)
}

/// Reads an option that must be a number, `None` if it is not there.
fn read_number<'a>(
    env: Env<'a>,
    options: Value<'a>,
    name: &CStr,
    invalid: Error,
) -> Result<Option<f64>> {
    let value = env.get(options, name)?;
    match env.kind(value)? {
        Kind::Undefined => Ok(None),
        Kind::Number => env.as_number(value).map(Some),
        _ => Err(invalid),
    }
}

/// Returns the number of groups, and the largest number of matches. It can run JavaScript.
fn read_options<'a>(env: Env<'a>, options: Value<'a>) -> Result<(usize, Option<usize>)> {
    match env.kind(options)? {
        Kind::Undefined => return Ok((0, None)),
        Kind::Null => return Err(BAD_OPTIONS),
        _ => {}
    }
    let groups = match read_number(env, options, c"groups", BAD_GROUPS)? {
        Some(number) => to_count(number).ok_or(BAD_GROUPS)?,
        None => 0,
    };
    let limit = match read_number(env, options, c"limit", BAD_LIMIT)? {
        None | Some(f64::INFINITY) => None,
        Some(number) => Some(
            to_count(number)
                .filter(|&limit| limit > 0)
                .ok_or(BAD_LIMIT)?,
        ),
    };
    Ok((groups, limit))
}

/// Appends a pair of offsets. `lib/helpers.js` expects this byte order.
fn push_pair(result: &mut Vec<u8>, start: i32, end: i32) {
    result.extend_from_slice(&start.to_le_bytes());
    result.extend_from_slice(&end.to_le_bytes());
}

pub fn offsets<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    let env = call.env;
    let helpers = &call.data.helpers;
    let re2 = receiver(call)?;
    // getters of the options can run JavaScript, so they precede the reading of the input
    let (group_count, limit) = read_options(env, call.args[1])?;

    let mut buffer = TextBuffer::new();
    // SAFETY: the input is not used after JavaScript runs: the helpers call no user code.
    let input = unsafe { Input::read(env, call.data, call.args[0], &re2.last_index, &mut buffer) }?;
    let subject = input.subject();
    let text = subject.bytes;
    re2.report_text(env, text.len());
    if i32::try_from(text.len()).is_err() {
        return Err(LONG_INPUT);
    }

    // each match takes as many pairs as asked for, even if the pattern has fewer groups
    let known_groups = group_count.min(re2.regex.group_count());
    let missing_groups = group_count - known_groups;
    let match_size = group_count
        .saturating_add(1)
        .saturating_mul(2 * NUMBER_SIZE);

    let is_global = re2.flags.has(Flags::GLOBAL);
    let uses_index = re2.is_global_or_sticky();
    let mut spans = Spans::new(known_groups + 1);
    let spans = spans.as_mut();
    let mut result = Vec::new();
    // without a limit nothing is left to find, so the next call starts over
    let mut next = Position::default();

    let from = if uses_index { re2.last_index.get() } else { 0 };
    let mut position = input.locate(from);
    let mut count = 0;
    while let Some(Position { index, byte }) = position
        && re2.regex.find(text, byte, re2.anchor(), spans)
    {
        // a result has at most as many bytes as the longest string
        if result.len().saturating_add(match_size) > helpers.max_string_length {
            return Err(LONG_RESULT);
        }

        let whole = spans[0];
        let start = index + subject.distance(byte, whole.start);
        for &span in spans.iter() {
            if span == Span::UNMATCHED {
                push_pair(&mut result, -1, -1);
            } else {
                // both fit: an index is never larger than the size of the text
                let from = start + subject.distance(whole.start, span.start);
                let to = from + subject.distance(span.start, span.end);
                push_pair(&mut result, from as i32, to as i32);
            }
        }
        for _ in 0..missing_groups {
            push_pair(&mut result, -1, -1);
        }

        let mut end = Position {
            index: start + subject.distance(whole.start, whole.end),
            byte: whole.end,
        };
        if !is_global {
            next = end;
            break;
        }
        if whole.is_empty() {
            // advance one character, or the loop never ends
            if end.byte == text.len() {
                end.index += 1;
                end.byte += 1;
            } else {
                let size = clamped_char_size(text, end.byte);
                end.byte += size;
                end.index += if subject.has_byte_offsets() {
                    size
                } else if size == 4 {
                    2
                } else {
                    1
                };
            }
        }
        position = Some(end);
        count += 1;
        if limit.is_some() {
            // as in exec(), only a call that finds nothing resets it
            next = end;
            if limit == Some(count) {
                break;
            }
        }
    }

    if uses_index {
        re2.last_index.set(next.index);
        if next.byte <= text.len() {
            input.remember(next);
        }
    }
    helpers.offsets(env, env.buffer(&result)?)
}

#[cfg(test)]
mod tests {
    use super::to_count;

    #[test]
    fn converts_counts() {
        assert_eq!(to_count(0.0), Some(0));
        assert_eq!(to_count(-0.0), Some(0));
        assert_eq!(to_count(4_294_967_295.0), Some(u32::MAX as usize));
        for number in [-1.0, 1.5, 4_294_967_296.0, f64::NAN, f64::INFINITY] {
            assert_eq!(to_count(number), None);
        }
    }
}
