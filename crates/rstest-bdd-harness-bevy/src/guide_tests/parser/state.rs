//! The fence records the scanner hands back.
//!
//! A finished fence carries its language, its marker, the body between the
//! delimiters, and whether it sat inside a block quote. An open fence carries
//! the container identity that decides which delimiter closes it, with the
//! depths used for diagnostics.

use super::lexicon::Delimiter;

#[derive(Debug)]
pub(in crate::guide_tests) struct Fence<'a> {
    pub(in crate::guide_tests) language: &'a str,
    pub(in crate::guide_tests) marker: Option<&'a str>,
    /// The lines between the opener and the closer, as written.
    ///
    /// The body keeps its container prefixes and excludes the opener's info
    /// string, so a reader cannot mistake info-string text for an attribute.
    pub(in crate::guide_tests) body: &'a str,
    /// Whether the opener sat inside a block quote.
    ///
    /// A body line's `>` prefix is a container marker only when the fence
    /// itself is quoted; inside a top-level fence it is literal content.
    pub(in crate::guide_tests) quoted: bool,
}

/// An open fence awaiting its closing delimiter.
pub(super) struct OpenFence<'a> {
    /// Byte offset just past the opener's line, where the body begins.
    pub(super) body_start: usize,
    /// Identity of the innermost container holding the opener.
    ///
    /// Only a delimiter in that same container closes the block; a quoted line
    /// inside a top-level fence is content. A sibling container of equal depth
    /// is outside the fence's container, which a depth count alone could not
    /// distinguish.
    pub(super) container: usize,
    /// Block-quote nesting depth at the opener, for diagnostics.
    pub(super) quote_depth: usize,
    /// Number of list items containing the opener, for diagnostics.
    pub(super) list_depth: usize,
    pub(super) delimiter: Delimiter,
    pub(super) language: &'a str,
    pub(super) marker: Option<&'a str>,
}
