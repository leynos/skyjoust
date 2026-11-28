//! The line fragment every scanner helper measures.
//!
//! Container stripping leaves a fragment whose leading whitespace, marker, and
//! trailing text are all measured from the same origin. Carrying that fragment
//! as its own type keeps bare strings out of the module calls, so a fragment
//! from one container is not passed where another container's fragment belongs.

use super::blocks::is_ascii_blank;

/// A line fragment measured from a container's content column.
///
/// Every helper below asks the same kind of question of the fragment: how many
/// spaces lead it, which marker opens it, what follows. Carrying those
/// operations on the fragment keeps bare strings out of the module's internal
/// calls, so a fragment from one container is not passed where another
/// container's fragment belongs.
#[derive(Clone, Copy)]
pub(super) struct Line<'a> {
    text: &'a str,
}

impl<'a> Line<'a> {
    pub(super) fn new(text: &'a str) -> Self { Self { text } }

    pub(super) fn as_str(self) -> &'a str { self.text }

    pub(super) fn is_blank(self) -> bool { is_ascii_blank(self.text) }

    pub(super) fn is_empty(self) -> bool { self.text.is_empty() }

    pub(super) fn len(self) -> usize { self.text.len() }

    pub(super) fn first_char(self) -> Option<char> { self.text.chars().next() }

    /// Whether the leading whitespace contains a tab.
    pub(super) fn has_tab_indent(self) -> bool {
        self.text
            .chars()
            .take_while(|character| character.is_whitespace())
            .any(|character| character == '\t')
    }

    /// Rejects a fragment whose indentation starts with a tab.
    ///
    /// `CommonMark` measures indentation in columns, and partial tab-stop
    /// arithmetic would either hide a fence or invent one. The guide uses
    /// spaces, so failing closed keeps the checker honest for the layout it
    /// actually receives. The check applies after every prefix strip, because
    /// a tab is harmless as a block quote's marker padding but ambiguous as
    /// the indentation of anything nested inside it.
    pub(super) fn reject_tab_indent(self) -> Result<Self, String> {
        if self.has_tab_indent() {
            return Err("a tab-indented line is not supported; use spaces".to_owned());
        }
        Ok(self)
    }

    pub(super) fn strip_char(self, prefix: char) -> Option<Self> {
        self.text.strip_prefix(prefix).map(Self::new)
    }

    /// Consumes exactly `count` leading spaces.
    pub(super) fn strip_spaces(self, count: usize) -> Option<Self> {
        let mut rest = self;
        for _ in 0..count {
            rest = rest.strip_char(' ')?;
        }
        Some(rest)
    }

    /// Splits at `count` bytes, failing when the fragment is shorter.
    pub(super) fn skip_bytes(self, count: usize) -> Option<Self> {
        self.text.get(count..).map(Self::new)
    }

    pub(super) fn leading_spaces(self) -> usize {
        self.text.bytes().take_while(|byte| *byte == b' ').count()
    }

    pub(super) fn leading_digits(self) -> usize {
        self.text.bytes().take_while(u8::is_ascii_digit).count()
    }

    /// Whether a marker is followed by whitespace or the end of the line.
    pub(super) fn is_marker_terminator(self) -> bool {
        self.is_empty() || self.text.starts_with(' ') || self.text.starts_with('\t')
    }

    /// Strips a block-quote marker with up to three leading spaces.
    pub(super) fn strip_quote_marker(self) -> Option<Self> {
        let leading = self.leading_spaces();
        if leading > 3 {
            return None;
        }
        let after = self.skip_bytes(leading)?.strip_char('>')?;
        Some(after.strip_quote_padding())
    }

    /// Strips the optional space or tab that may follow a block-quote marker.
    ///
    /// `CommonMark` locates content by column, with tab stops every four
    /// columns, so `>\t` begins a quoted line whose content is validly
    /// indented. Treating the tab as the marker's padding keeps a following
    /// fence delimiter visible to the checker; leaving it in place would hide
    /// the fence.
    pub(super) fn strip_quote_padding(self) -> Self {
        self.strip_char(' ')
            .or_else(|| self.strip_char('\t'))
            .unwrap_or(self)
    }
}
