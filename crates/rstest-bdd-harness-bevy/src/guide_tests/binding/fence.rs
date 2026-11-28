//! Locating the guide's scenario fence and reading its body.
//!
//! The fence may use either delimiter character and may sit at the top level,
//! in a block quote, or in a list item. Only the lines between the opener and
//! the closer form the body, so an info string cannot supply the attributes
//! the body must carry.

use rstest::rstest;

/// Marker identifying the guide's scenario fence.
pub(super) const MARKER_LINE: &str = "<!-- tested-example: bevy-harness-scenario -->";

/// The attribute prefix naming the feature a fence binds.
const PATH_PREFIX: &str = "path = \"";

/// The attribute prefix selecting one scenario of that feature.
const INDEX_PREFIX: &str = "index = ";

/// The guide's scenario fence, already located in the published text.
pub(super) struct Fence<'a> {
    pub(super) body: &'a str,
}

impl<'a> Fence<'a> {
    /// Returns the fence body that `marker` introduces in `guide`.
    ///
    /// The opener may use either delimiter character and may sit inside a
    /// block quote or list item, and the body ends at a line holding only the
    /// opener's delimiter, repeated at least as many times. Only the lines
    /// between the opener and the closer are returned, so an info string cannot
    /// supply the `path` or `index` attributes the body must carry.
    pub(super) fn in_guide(guide: &'a str) -> Option<Self> {
        let after_marker = guide.get(guide.find(MARKER_LINE)?..)?;
        let mut lines = after_marker.split_inclusive('\n');
        let (character, length) = lines
            .by_ref()
            .find_map(|line| fence_delimiter(line.trim_end_matches(['\n', '\r'])))?;
        let body_start = after_marker.len() - lines.clone().map(str::len).sum::<usize>();
        let mut offset = body_start;
        for line in lines {
            let text = line.trim_end_matches(['\n', '\r']);
            if closes_fence(text, character, length) {
                return after_marker
                    .get(body_start..offset)
                    .map(|body| Self { body });
            }
            offset += line.len();
        }
        None
    }

    /// Returns the feature path the fence binds.
    pub(super) fn path(&self) -> Option<&'a str> { quoted_after(self.body, PATH_PREFIX) }

    /// Returns the zero-based scenario index the fence selects.
    pub(super) fn index(&self) -> Option<usize> {
        let start = self.body.find(INDEX_PREFIX)? + INDEX_PREFIX.len();
        let digits: String = self
            .body
            .get(start..)?
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        digits.parse().ok()
    }
}

/// Strips the block-quote prefixes that may precede any line of a fence.
fn strip_quote_prefixes(line: &str) -> &str {
    let mut rest = line;
    loop {
        let trimmed = rest.trim_start_matches(' ');
        let Some(after) = trimmed.strip_prefix('>') else {
            return trimmed;
        };
        rest = after.strip_prefix([' ', '\t']).unwrap_or(after);
    }
}

/// Strips the block-quote and list prefixes that may precede a fence opener.
///
/// An opener may follow a list marker on the same line; a closer may not, so
/// only [`strip_quote_prefixes`] and indentation apply there. The returned body
/// keeps every line as written.
fn strip_prefixes(line: &str) -> &str {
    let rest = strip_quote_prefixes(line);
    strip_list_marker(rest).unwrap_or(rest)
}

/// Strips one list marker and its padding from `text`, when it opens an item.
fn strip_list_marker(text: &str) -> Option<&str> {
    let first = text.chars().next()?;
    let marker_len = if matches!(first, '-' | '+' | '*') {
        first.len_utf8()
    } else {
        let digits = text.bytes().take_while(u8::is_ascii_digit).count();
        if !(1..=9).contains(&digits) {
            return None;
        }
        let delimiter = text.get(digits..)?.chars().next()?;
        if !matches!(delimiter, '.' | ')') {
            return None;
        }
        digits + delimiter.len_utf8()
    };
    let rest = text.get(marker_len..)?;
    rest.starts_with([' ', '\t'])
        .then(|| rest.trim_start_matches([' ', '\t']))
}

/// The delimiter of `line`'s fence opener, if it has one.
///
/// An opener may be indented by up to three spaces. A backtick fence's info
/// string cannot contain a backtick, so an inline code span is not an opener.
fn fence_delimiter(line: &str) -> Option<(char, usize)> {
    let unindented = strip_prefixes(line);
    let trimmed = unindented.trim_start_matches(' ');
    if line.len() - trimmed.len() > 3 {
        return None;
    }
    let character = trimmed.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let length = trimmed.chars().take_while(|c| *c == character).count();
    if length < 3 {
        return None;
    }
    let trailing = trimmed.get(length..)?;
    if character == '`' && trailing.contains('`') {
        return None;
    }
    Some((character, length))
}

/// Whether `line` closes a fence of `character` at least `length` long.
///
/// A closer may be indented by up to three spaces and carries only trailing
/// spaces or tabs.
fn closes_fence(line: &str, character: char, length: usize) -> bool {
    let unquoted = strip_quote_prefixes(line);
    let trimmed = unquoted.trim_start_matches(' ');
    if line.len() - trimmed.len() > 3 {
        return false;
    }
    let run = trimmed.chars().take_while(|c| *c == character).count();
    run >= length && trimmed.chars().skip(run).all(|c| matches!(c, ' ' | '\t'))
}

/// Returns the quoted text following `prefix` in `text`.
fn quoted_after<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let rest = text.get(text.find(prefix)? + prefix.len()..)?;
    rest.get(..rest.find('"')?)
}

#[rstest]
#[case("```rust", "```", true)]
#[case("~~~rust", "~~~", true)]
#[case("  ```rust", "  ```", true)]
#[case("````rust", "```", false)]
fn the_locator_accepts_every_fence_form(
    #[case] opener: &str,
    #[case] closer: &str,
    #[case] found: bool,
) {
    // The locator mirrors the scanner: either delimiter character, an opener
    // and closer indented by up to three spaces, and a closer at least as long
    // as the opener.
    let guide = format!("{MARKER_LINE}\n{opener}\npath = \"a.feature\"\n{closer}\n");
    let located = Fence::in_guide(&guide);

    assert_eq!(
        located.is_some(),
        found,
        "opener {opener:?} with closer {closer:?} must be found only when valid"
    );
    if found {
        let body = located.expect("the fence was located");
        assert!(
            body.path() == Some("a.feature"),
            "the body must include the path attribute, got {:?}",
            body.body
        );
    }
}

#[test]
fn the_info_string_cannot_supply_the_attributes() {
    let guide = format!(
        "{MARKER_LINE}\n~~~rust path = \"tests/features/wrong.feature\" index = \
         7\n#[scenario(path = \"tests/features/right.feature\", index = 2)]\n~~~\n"
    );
    let fence = Fence::in_guide(&guide).expect("the fence is located");

    assert_eq!(
        fence.path(),
        Some("tests/features/right.feature"),
        "the attribute must supply the path, not the info string"
    );
    assert_eq!(
        fence.index(),
        Some(2),
        "the attribute must supply the index, not the info string"
    );
    assert!(
        !fence.body.contains("~~~rust"),
        "the body must start after the opener, got {:?}",
        fence.body
    );
}

#[rstest]
#[case("> ~~~rust\n> path = \"a.feature\"\n> index = 3\n> ~~~\n")]
#[case("- ```rust\n  path = \"a.feature\"\n  index = 3\n  ```\n")]
fn a_quoted_or_listed_fence_is_located(#[case] block: &str) {
    let guide = format!("{MARKER_LINE}\n{block}");
    let fence = Fence::in_guide(&guide).unwrap_or_else(|| panic!("{block:?} must be located"));

    assert_eq!(
        fence.path(),
        Some("a.feature"),
        "the path must be read from {block:?}"
    );
    assert_eq!(
        fence.index(),
        Some(3),
        "the index must be read from {block:?}"
    );
}
