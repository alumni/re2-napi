//! `match()`: `String.prototype.match()` with the arguments swapped.

use super::exec::make_result;
use super::{Spans, capture, receiver};
use crate::engine::Span;
use crate::env::EnvData;
use crate::flags::Flags;
use crate::input::{Input, TextBuffer};
use crate::napi::{Call, Result, Value};
use crate::text::{Position, clamped_char_size};

pub fn r#match<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    let env = call.env;
    let re2 = receiver(call)?;
    let mut buffer = TextBuffer::new();
    // SAFETY: the input is not used after JavaScript runs: the helpers call no user code.
    let input = unsafe { Input::read(env, call.data, call.args[0], &re2.last_index, &mut buffer) }?;
    let subject = input.subject();
    let text = subject.bytes;
    re2.report_text(env, text.len());

    if re2.flags.has(Flags::GLOBAL) {
        let mut found = Vec::new();
        let mut spans = [Span::UNMATCHED];
        let mut start = 0;
        while re2.regex.find(text, start, re2.anchor(), &mut spans) {
            let span = spans[0];
            found.push(span);
            start = if !span.is_empty() {
                span.end
            } else if span.start < text.len() {
                // advance one character, or the loop never ends
                span.start + clamped_char_size(text, span.start)
            } else {
                break;
            };
        }
        re2.last_index.set(0);
        if found.is_empty() {
            return env.null();
        }
        return call.data.helpers.list(env, found.len(), |env, index| {
            capture(env, subject, found[index])
        });
    }

    // not global: like exec()
    let is_sticky = re2.flags.has(Flags::STICKY);
    let from = if is_sticky { re2.last_index.get() } else { 0 };
    let Some(Position {
        index: offset,
        byte: start,
    }) = input.locate(from)
    else {
        re2.last_index.set(0);
        return env.null();
    };
    let mut spans = Spans::new(re2.regex.group_count() + 1);
    let spans = spans.as_mut();
    if !re2.regex.find(text, start, re2.anchor(), spans) {
        if is_sticky {
            re2.last_index.set(0);
        }
        return env.null();
    }
    if is_sticky {
        re2.last_index
            .set(offset + subject.distance(start, spans[0].end));
    }
    let index = subject.distance(0, spans[0].start);
    make_result(call, re2, subject, spans, index, (offset, start))
}
