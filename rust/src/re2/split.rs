//! `split()`: `String.prototype.split()` with the first two arguments swapped.

use super::{Spans, piece, receiver};
use crate::engine::{Anchor, Span};
use crate::env::EnvData;
use crate::input::{Input, TextBuffer, to_subject};
use crate::napi::{Call, Kind, Result, Value};
use crate::text::clamped_char_size;

/// ECMA-262 `ToUint32`
fn to_uint32(number: f64) -> u32 {
    const MODULUS: f64 = 4_294_967_296.0;
    if number.is_finite() {
        number.trunc().rem_euclid(MODULUS) as u32
    } else {
        0
    }
}

pub fn split<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    let env = call.env;
    let helpers = &call.data.helpers;
    let re2 = receiver(call)?;
    let empty = || helpers.list(env, 0, |env, _| env.undefined());

    // ECMA-262 order: both conversions can run JavaScript, so they precede the reading
    let value = to_subject(env, call.data, call.args[0])?;
    let limit = if env.kind(call.args[1])? == Kind::Undefined {
        u32::MAX
    } else {
        to_uint32(env.to_number(call.args[1])?)
    } as usize;
    if limit == 0 {
        return empty();
    }

    let mut buffer = TextBuffer::new();
    // SAFETY: the input is not used after JavaScript runs: the helpers call no user code.
    let input = unsafe { Input::read(env, call.data, value, &re2.last_index, &mut buffer) }?;
    let subject = input.subject();
    let text = subject.bytes;
    re2.report_text(env, text.len());

    if text.is_empty() {
        return if re2.regex.find(text, 0, Anchor::Unanchored, &mut []) {
            empty()
        } else {
            helpers.list(env, 1, |_, _| Ok(value))
        };
    }

    let mut spans = Spans::new(re2.regex.group_count() + 1);
    let spans = spans.as_mut();
    let mut pieces = Vec::new();
    let (mut piece_start, mut search_from) = (0, 0);

    // the SplitMatcher of ECMA-262: an unanchored search stands in for its sticky probes
    while search_from < text.len() && re2.regex.find(text, search_from, Anchor::Unanchored, spans) {
        let found = spans[0];
        if found.start == text.len() {
            break;
        }
        search_from = if found.is_empty() {
            found.start + clamped_char_size(text, found.start)
        } else {
            found.end
        };
        if found.end == piece_start {
            continue;
        }
        pieces.push(Span {
            start: piece_start,
            end: found.start,
        });
        pieces.extend_from_slice(&spans[1..]);
        piece_start = found.end;
        if pieces.len() >= limit {
            break;
        }
    }
    if pieces.len() < limit {
        pieces.push(Span {
            start: piece_start,
            end: text.len(),
        });
    }

    helpers.list(env, pieces.len().min(limit), |env, index| {
        match pieces[index].of(text) {
            Some(bytes) => piece(env, subject, bytes),
            None => env.undefined(),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::to_uint32;

    #[test]
    fn converts_limits() {
        assert_eq!(to_uint32(1.9), 1);
        assert_eq!(to_uint32(-1.0), u32::MAX);
        assert_eq!(to_uint32(4_294_967_297.0), 1);
        assert_eq!(to_uint32(f64::NAN), 0);
        assert_eq!(to_uint32(f64::INFINITY), 0);
        assert_eq!(to_uint32(-0.5), 0);
    }
}
