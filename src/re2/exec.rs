//! `exec()`, `test()`, and `search()`.

use super::{Re2, Spans, capture, receiver};
use crate::engine::{Anchor, Span};
use crate::env::EnvData;
use crate::flags::Flags;
use crate::input::{Input, TextBuffer};
use crate::napi::{Call, Result, Value};
use crate::text::{Position, Subject};

impl Re2 {
    #[inline]
    pub fn anchor(&self) -> Anchor {
        if self.flags.has(Flags::STICKY) {
            Anchor::Start
        } else {
            Anchor::Unanchored
        }
    }
}

/// Makes the array that `exec()` and `match()` return.
///
/// `offset` is the index that corresponds to the byte `start`.
pub fn make_result<'a>(
    call: &Call<'a, EnvData>,
    re2: &Re2,
    subject: Subject<'_>,
    spans: &[Span],
    index: usize,
    (offset, start): (usize, usize),
) -> Result<Value<'a>> {
    let env = call.env;
    let helpers = &call.data.helpers;
    let input = call.args[0];
    let index = env.size(index)?;
    let groups_maker = re2.groups_maker(env, call.data)?;

    if !re2.flags.has(Flags::HAS_INDICES) {
        return helpers.result(
            env,
            input,
            index,
            groups_maker,
            spans.len(),
            |env, group| capture(env, subject, spans[group]),
        );
    }

    let count = spans.len();
    helpers.result_with_indices(env, input, index, groups_maker, count, |env, item| {
        if item < count {
            return capture(env, subject, spans[item]);
        }
        let item = item - count;
        let span = spans[item / 2];
        if span == Span::UNMATCHED {
            return env.undefined();
        }
        let byte = if item.is_multiple_of(2) {
            span.start
        } else {
            span.end
        };
        env.size(offset + subject.distance(start, byte))
    })
}

pub fn exec<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    let env = call.env;
    let re2 = receiver(call)?;
    let mut buffer = TextBuffer::new();
    // SAFETY: the input is not used after JavaScript runs: the helpers call no user code.
    let input = unsafe { Input::read(env, call.data, call.args[0], &re2.last_index, &mut buffer) }?;
    let subject = input.subject();
    re2.report_text(env, subject.bytes.len());

    let uses_index = re2.is_global_or_sticky();
    let Position {
        index: offset,
        byte: start,
    } = match input.locate(re2.last_index.get()) {
        Some(position) => position,
        None if uses_index => {
            re2.last_index.set(0);
            return env.null();
        }
        None => Position::default(),
    };

    let mut spans = Spans::new(re2.regex.group_count() + 1);
    let spans = spans.as_mut();
    if !re2.regex.find(subject.bytes, start, re2.anchor(), spans) {
        if uses_index {
            re2.last_index.set(0);
        }
        return env.null();
    }

    let whole = spans[0];
    // node-re2 searches from `lastIndex` without the flags too, but counts from there
    let offset = if uses_index { offset } else { 0 };
    let index = offset + subject.distance(start, whole.start);
    if uses_index {
        let end = Position {
            index: index + subject.distance(whole.start, whole.end),
            byte: whole.end,
        };
        re2.last_index.set(end.index);
        input.remember(end);
    }

    make_result(call, re2, subject, spans, index, (offset, start))
}

pub fn test<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    let env = call.env;
    let re2 = receiver(call)?;
    let mut buffer = TextBuffer::new();
    // SAFETY: no JavaScript runs while the input is in use.
    let input = unsafe { Input::read(env, call.data, call.args[0], &re2.last_index, &mut buffer) }?;
    let subject = input.subject();
    re2.report_text(env, subject.bytes.len());

    if !re2.is_global_or_sticky() {
        let found = re2
            .regex
            .find(subject.bytes, 0, Anchor::Unanchored, &mut []);
        return env.boolean(found);
    }

    let mut spans = [Span::UNMATCHED];
    if let Some(start) = input.locate(re2.last_index.get())
        && re2
            .regex
            .find(subject.bytes, start.byte, re2.anchor(), &mut spans)
    {
        let end = Position {
            index: start.index + subject.distance(start.byte, spans[0].end),
            byte: spans[0].end,
        };
        re2.last_index.set(end.index);
        input.remember(end);
        env.boolean(true)
    } else {
        re2.last_index.set(0);
        env.boolean(false)
    }
}

/// Returns the index of the first match. It ignores `lastIndex`.
pub fn search<'a>(call: &Call<'a, EnvData>) -> Result<Value<'a>> {
    let env = call.env;
    let re2 = receiver(call)?;
    let mut buffer = TextBuffer::new();
    // SAFETY: no JavaScript runs while the input is in use.
    let input = unsafe { Input::read(env, call.data, call.args[0], &re2.last_index, &mut buffer) }?;
    let subject = input.subject();
    re2.report_text(env, subject.bytes.len());

    let mut spans = [Span::UNMATCHED];
    if re2.regex.find(subject.bytes, 0, re2.anchor(), &mut spans) {
        env.size(subject.distance(0, spans[0].start))
    } else {
        env.int(-1)
    }
}
