//! The result of stripping one line's containers.
//!
//! A scan records the containers the line still belongs to, its depth in each
//! kind, and the content left after the prefixes. The scanner and the HTML
//! tracker both read that record, so it lives here rather than beside either.

use super::blocks::is_ascii_blank;

/// Whether `line` holds nothing but the container prefixes around it.
///
/// A blank line inside a block quote is written `>` rather than left empty, so
/// testing only the raw text would report a marker above it as dangling and
/// break the blank-line allowance for quoted examples. Whitespace left after
/// the containers is still blank, because `CommonMark` does not start an
/// indented code block on a blank line. An indented code line with any other
/// content strips to no content at all; it is literal text, not a blank line,
/// so that case stays non-blank and still rejects a dangling marker.
pub(super) fn is_blank_line(line: &str, scan: &ContainerScan<'_>) -> bool {
    is_ascii_blank(line) || scan.content.is_some_and(is_ascii_blank)
}

/// Where one step of container stripping ended.
pub(super) enum Prefix<'a> {
    /// A container opened; the line continues from its content.
    Container(&'a str),
    /// Four spaces began an indented code block.
    IndentedCode,
    /// No further container opened; this is the line's content.
    Content(&'a str),
}

/// The content an indented code line keeps when it is blank.
///
/// A whitespace-only line is not code—`CommonMark` starts no indented code
/// block on a blank line—so it keeps its text for `is_blank_line`.
pub(super) fn indented_content(rest: &str) -> Option<&str> { is_ascii_blank(rest).then_some(rest) }

/// One line after its containers were stripped.
pub(super) struct ContainerScan<'a> {
    /// Identity of the innermost containing block, zero at the top level.
    pub(super) container: usize,
    /// Block-quote nesting depth.
    pub(super) quote_depth: usize,
    /// Number of list items containing the line.
    pub(super) list_depth: usize,
    /// The line's content, or `None` when it is indented code.
    pub(super) content: Option<&'a str>,
}
