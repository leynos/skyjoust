//! Container tracking and list-marker recognition for the fence scanner.
//!
//! `CommonMark` nests block quotes and list items in the order they open, and
//! each level measures the next one's indentation from its own content column.
//! A list inside a block quote and a block quote inside a list therefore need
//! opposite prefix handling. The scanner keeps one stack in opening order, so a
//! line is matched against each container from outermost to innermost, and a
//! container that fails to match ends there together with everything inside it.

use super::blocks::{is_blank_after_prefixes, starts_block};
/// The fragment type, re-exported so callers keep naming `containers::Line`.
pub(super) use super::line::Line;

/// One open container with the identity a fence records.
#[derive(Clone, Copy)]
struct Entry {
    kind: Kind,
    /// Stable identity, unique for the parser's lifetime.
    ///
    /// A fence remembers the id of its innermost container. Because an id is
    /// never reused, comparing ids distinguishes "still inside the same
    /// container" from "a sibling container of the same depth", which a count
    /// alone cannot do.
    id: usize,
}

/// The kind of container an entry represents.
#[derive(Clone, Copy)]
enum Kind {
    /// A block quote, matched by a `>` marker on the line.
    Quote,
    /// A list item, matched by indentation to its content column.
    Item {
        content_indent: usize,
        /// The ordered delimiter of the list this item belongs to, if ordered.
        ///
        /// A later marker is a sibling only when it repeats this delimiter;
        /// a bullet item has none, so an ordered marker never continues it.
        ordered: Option<char>,
    },
}

/// Stack of containers open at the current line, in opening order.
#[derive(Default)]
pub(super) struct Containers {
    entries: Vec<Entry>,
    next_id: usize,
    /// Whether the previous line was blank, which ends lazy continuations.
    ///
    /// Defaults to `true` so the first line is never read as continuing a list
    /// item that has not opened yet.
    previous_blank: bool,
    /// Whether the previous line was an `ATX` or setext heading.
    ///
    /// A heading closes its paragraph, so a later unindented line begins a new
    /// block rather than lazily continuing one.
    previous_heading: bool,
}

impl Containers {
    /// Matches open containers against `line`, ending those it has left.
    ///
    /// A tab in the line's own indentation is rejected before any container is
    /// matched, because it would make the indentation each container measures
    /// ambiguous. Tabs exposed only after a container prefix are caught by the
    /// scanner as it strips the next prefix.
    pub(super) fn match_line<'a>(&mut self, line: Line<'a>) -> Result<Line<'a>, String> {
        let mut rest = line.reject_tab_indent()?;
        let matched = self.match_open_containers(&mut rest)?;
        self.entries.truncate(matched);
        self.previous_blank = is_blank_after_prefixes(line);
        Ok(rest)
    }

    /// Counts the open containers the line still belongs to.
    ///
    /// The first container the line has left ends the walk, because everything
    /// nested inside it is left with it. `rest` advances past each matched
    /// container so the next level measures from the correct column. A list
    /// item left by a line that continues its paragraph is rejected rather than
    /// dropped: `CommonMark` keeps the item open there, so dropping it would
    /// hide any fence the continuation holds.
    fn match_open_containers(&self, rest: &mut Line<'_>) -> Result<usize, String> {
        let mut matched = 0;
        for entry in &self.entries {
            let Some(after) = match_entry(*entry, *rest) else {
                self.reject_unnested(*entry, *rest)?;
                break;
            };
            *rest = after;
            matched += 1;
        }
        Ok(matched)
    }

    /// Whether `line` starts a sibling item of `entry`'s list.
    ///
    /// `CommonMark` starts a new item at the list's own column, so a line that
    /// does not reach the previous item's content column may still be a
    /// sibling. Only an ordered marker with the same delimiter qualifies, and
    /// only when the marker can interrupt a paragraph at all.
    /// Accepts a sibling list item and rejects a lazy continuation.
    fn reject_unnested(&self, entry: Entry, line: Line<'_>) -> Result<(), String> {
        if is_sibling_item(entry, line) {
            return Ok(());
        }
        self.reject_lazy_continuation(entry, line)
    }

    /// Rejects `line` when it lazily continues `entry`'s paragraph.
    ///
    /// Returning `Ok` means the container legitimately ends at this line.
    fn reject_lazy_continuation(&self, entry: Entry, line: Line<'_>) -> Result<(), String> {
        if !self.is_lazy_continuation(line) {
            return Ok(());
        }
        let (what, remedy) = match entry.kind {
            Kind::Quote => (
                "a block quote without its marker",
                "prefix it with > or separate it from the quote with a blank line",
            ),
            Kind::Item { .. } => (
                "a list item without its indentation",
                "indent it to the item's content column or separate it from the list with a blank \
                 line",
            ),
        };
        Err(format!(
            "the line {:?} continues {what}, which this checker does not support; {remedy}",
            line.as_str()
        ))
    }

    /// Whether `line` lazily continues an open container's paragraph.
    ///
    /// A non-blank line following non-blank content, which is neither blank nor
    /// a new block, continues a `CommonMark` paragraph without its container
    /// prefix. The scanner cannot represent that, so it fails closed.
    fn is_lazy_continuation(&self, line: Line<'_>) -> bool {
        !self.previous_blank
            && !self.previous_heading
            && !line.is_blank()
            && !line.has_tab_indent()
            && !starts_block(line)
    }

    /// Records whether the scanned line held an `ATX` heading.
    ///
    /// The heading must be measured after the containers are stripped, because
    /// `> # Heading` opens the quote and holds the heading inside it.
    pub(super) fn observe_heading(&mut self, is_heading: bool) {
        self.previous_heading = is_heading;
    }

    /// The identity of the innermost open container, or zero at the top level.
    pub(super) fn innermost(&self) -> usize { self.entries.last().map_or(0, |entry| entry.id) }

    /// Container identities open at the current line, outermost first.
    pub(super) fn path(&self) -> Vec<usize> { self.entries.iter().map(|entry| entry.id).collect() }

    pub(super) fn quote_depth(&self) -> usize {
        self.entries
            .iter()
            .filter(|entry| matches!(entry.kind, Kind::Quote))
            .count()
    }

    pub(super) fn list_depth(&self) -> usize {
        self.entries
            .iter()
            .filter(|entry| matches!(entry.kind, Kind::Item { .. }))
            .count()
    }

    pub(super) fn open_quote(&mut self) { self.push(Kind::Quote); }

    pub(super) fn open_item(&mut self, content_indent: usize, ordered: Option<char>) {
        self.push(Kind::Item {
            content_indent,
            ordered,
        });
    }

    fn push(&mut self, kind: Kind) {
        self.next_id += 1;
        self.entries.push(Entry {
            kind,
            id: self.next_id,
        });
    }
}

/// Whether `line` starts a sibling item of `entry`'s list.
///
/// `CommonMark` starts a new item at the list's own column, so a line that does
/// not reach the previous item's content column may still be a sibling. Only an
/// ordered marker repeating the list's delimiter qualifies; a bullet item has
/// none, so an ordered marker never continues it.
fn is_sibling_item(entry: Entry, line: Line<'_>) -> bool {
    let Kind::Item { ordered, .. } = entry.kind else {
        return false;
    };
    ordered.is_some_and(|previous| Some(previous) == ordered_delimiter(line))
}

/// Matches one open container against `line`, consuming its prefix.
///
/// Returns the remaining fragment, or `None` when the line has left the
/// container. A blank line satisfies a list item without consuming anything:
/// the item stays open and resumes if a later line reaches its content column.
fn match_entry(entry: Entry, line: Line<'_>) -> Option<Line<'_>> {
    let Kind::Item { content_indent, .. } = entry.kind else {
        return line.strip_quote_marker();
    };
    if line.is_blank() {
        return Some(line);
    }
    line.strip_spaces(content_indent)
}

/// Spaces a tab advances from `column`, with tab stops every four columns.
///
/// `CommonMark` measures indentation in columns, so a tab after a list marker
/// pads content to the next tab stop rather than by a fixed width. The low two
/// bits give the column's offset within its stop; the estate lint that denies
/// division and remainder operators is why the offset is taken that way.
fn tab_stop_padding(column: usize) -> usize { 4 - (column & 3) }

/// Recognizes a `CommonMark` list marker.
///
/// Returns the content indentation relative to `line` and the content that
/// follows the marker on the same line. Bullet markers are one character;
/// ordered markers are one to nine digits plus `.` or `)`. Either form must be
/// followed by whitespace or the end of the line, so `-foo` and `1.foo` are
/// not list items.
pub(super) fn list_marker(line: Line<'_>) -> Option<(usize, Line<'_>)> {
    let (marker_len, rest) = list_marker_kind(line)?;
    let (padding, content) = marker_padding(line, rest)?;
    Some((marker_len + padding, content))
}

/// Splits the padding after a marker from the item's content.
fn marker_padding<'a>(line: Line<'a>, rest: Line<'a>) -> Option<(usize, Line<'a>)> {
    if rest.is_empty() || rest.is_blank() {
        // An item whose suffix is empty or only spaces reserves the marker's
        // virtual trailing space, so `-   ` pads like `-` rather than taking
        // the marker-padding rules for a row of spaces.
        return Some((1, Line::new("")));
    }
    if let Some(after_tab) = rest.strip_char('\t') {
        let column = line.len() - rest.len();
        return Some((tab_stop_padding(column), after_tab));
    }
    space_padding(rest)
}

/// Splits space padding from the item's content.
fn space_padding(rest: Line<'_>) -> Option<(usize, Line<'_>)> {
    let spaces = rest.leading_spaces();
    if spaces == 0 {
        return None;
    }
    // `CommonMark` uses one space of padding when five or more follow, so the
    // remaining spaces indent content inside the item.
    let padding = if spaces > 4 { 1 } else { spaces };
    Some((padding, rest.skip_bytes(padding)?))
}

/// Splits the marker itself from the text after it.
fn list_marker_kind(line: Line<'_>) -> Option<(usize, Line<'_>)> {
    let first = line.first_char()?;
    if matches!(first, '-' | '+' | '*') {
        let rest = line.strip_char(first)?;
        return rest.is_marker_terminator().then_some((1, rest));
    }
    let digits = line.leading_digits();
    if !(1..=9).contains(&digits) {
        return None;
    }
    let after_digits = line.skip_bytes(digits)?;
    let delimiter = after_digits.first_char()?;
    if !matches!(delimiter, '.' | ')') {
        return None;
    }
    let rest = after_digits.skip_bytes(delimiter.len_utf8())?;
    rest.is_marker_terminator().then_some((digits + 1, rest))
}

/// The delimiter of `line`'s ordered list marker, when it has one.
///
/// The delimiter is `.` or `)`; `CommonMark` starts a new list when it changes.
pub(super) fn ordered_delimiter(line: Line<'_>) -> Option<char> {
    let digits = line.leading_digits();
    if !(1..=9).contains(&digits) {
        return None;
    }
    let after_digits = line.skip_bytes(digits)?;
    let delimiter = after_digits.first_char()?;
    if !matches!(delimiter, '.' | ')') {
        return None;
    }
    // `2.foo` is not a list marker: the delimiter must be followed by
    // whitespace or the end of the line.
    let rest = after_digits.skip_bytes(delimiter.len_utf8())?;
    rest.is_marker_terminator().then_some(delimiter)
}

/// The start number of `line`'s ordered list marker, when it has one.
///
/// `CommonMark` lets only an ordered list that starts at 1 interrupt a
/// paragraph, so block-start recognition needs the number. Bullet markers
/// return `None`.
pub(super) fn ordered_marker_start(line: Line<'_>) -> Option<u64> {
    let digits = line.leading_digits();
    if !(1..=9).contains(&digits) {
        return None;
    }
    let after_digits = line.skip_bytes(digits)?;
    if !matches!(after_digits.first_char()?, '.' | ')') {
        return None;
    }
    line.as_str().get(..digits)?.parse().ok()
}

/// Whether `line` pads its list marker with a tab.
///
/// `CommonMark` measures that tab from the marker's physical column, which this
/// scanner does not track through stripped fragments, so it fails closed rather
/// than computing the wrong content column.
pub(super) fn opens_tab_padded_item(line: Line<'_>) -> bool {
    let Some((_, rest)) = list_marker_kind(line) else {
        return false;
    };
    rest.as_str()
        .chars()
        .take_while(|character| matches!(character, ' ' | '\t'))
        .any(|character| character == '\t')
}
