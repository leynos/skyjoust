//! Matching a published step pattern against a scenario step.
//!
//! A pattern is literal text with `{name:type}` placeholders. Matching walks
//! the literals in order and requires each captured value to satisfy its
//! placeholder's type, so a drifted pattern fails the binding check.

use rstest::rstest;

/// A pattern split at its first placeholder.
pub(super) struct Placeholder<'a> {
    /// Text the captured value must follow.
    literal: &'a str,
    /// The `name:type` spec between the braces.
    spec: &'a str,
    /// Everything after the closing brace.
    tail: &'a str,
}

/// Whether `pattern`, with `{name:type}` placeholders, matches `text`.
impl<'a> Placeholder<'a> {
    /// Splits `pattern` at its first placeholder, if it has one.
    fn split(pattern: &'a str) -> Option<Self> {
        let open = pattern.find('{')?;
        let (literal, after_open) = pattern.split_at(open);
        let close = after_open.find('}')?;
        Some(Self {
            literal,
            spec: after_open.get(1..close)?,
            tail: after_open.get(close + 1..)?,
        })
    }

    /// Whether `captured` satisfies this placeholder's type.
    fn binds(&self, captured: &str) -> bool {
        !captured.is_empty()
            && match self.spec.split_once(':').map_or("", |(_, ty)| ty) {
                "u32" => captured.chars().all(|character| character.is_ascii_digit()),
                _ => true,
            }
    }
}

pub(super) fn matches_text(pattern: &str, text: &str) -> bool {
    let Some(placeholder) = Placeholder::split(pattern) else {
        return text == pattern;
    };
    let Some(rest) = text.strip_prefix(placeholder.literal) else {
        return false;
    };
    let next_literal = placeholder.tail.split('{').next().unwrap_or_default();
    if next_literal.is_empty() {
        return placeholder.binds(rest);
    }
    let Some(position) = rest.find(next_literal) else {
        return false;
    };
    let Some((captured, remaining)) = rest.split_at_checked(position) else {
        return false;
    };
    placeholder.binds(captured) && matches_text(placeholder.tail, remaining)
}

#[rstest]
#[case(("the counter reads {value:u32}", "the counter reads 3", true))]
#[case(("the counter reads {value:u32}", "the counter reads three", false))]
#[case(("advances {count:u32} times", "advances 2 times", true))]
#[case(("advances {count:u32} times", "advances 2 ticks", false))]
#[case(("a plain pattern", "a plain pattern", true))]
#[case(("a plain pattern", "another pattern", false))]
fn placeholder_matching_is_decided_by_the_pattern(#[case] case: (&str, &str, bool)) {
    let (pattern, text, expected) = case;

    assert_eq!(
        matches_text(pattern, text),
        expected,
        "pattern {pattern:?} against {text:?}"
    );
}
