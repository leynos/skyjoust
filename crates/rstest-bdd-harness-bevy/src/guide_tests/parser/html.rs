//! `CommonMark` HTML-block tracking for the fence scanner.
//!
//! A line beginning with an HTML tag opens an HTML block, and everything in
//! that block is raw HTML until a blank line or the end of its container.
//! `CommonMark` gives no meaning to a fence inside such a block, and rustdoc
//! runs the same parser, so an apparent Rust fence there is not an executable
//! example. The scanner therefore refuses the layout instead of recording a
//! fence the guide does not really contain; the author separates the HTML from
//! the example with a blank line, after which recognition resumes.
//!
//! A comment or declaration that closes on its own line—including the guide's
//! `tested-example` markers—does not open a block, and neither does an autolink.

use super::{
    blocks::is_ascii_blank,
    containers::Line,
    html_forms::{
        End,
        MarkerForm,
        complete_tag_only,
        is_block_tag,
        marker_form,
        raw_text_terminator,
        tag_name,
    },
    scan::ContainerScan,
};

/// The scanner's action for one line while HTML blocks are tracked.
enum Verdict {
    /// The line is raw HTML; nothing else on it is Markdown.
    Content,
    /// The line holds a marker or fence delimiter inside an HTML block.
    Fence,
    /// The line is not inside an HTML block; scan it as Markdown.
    Markdown,
}

/// An open HTML block: its container and how it ends.
struct OpenBlock {
    container: usize,
    end: End,
}

/// Whether an HTML block is open and where the next line belongs.
///
/// The opener's container is recorded because a block cannot outlive the block
/// quote or list item that holds it: a line outside that container ends the
/// HTML and is ordinary Markdown again.
#[derive(Default)]
pub(super) struct HtmlBlocks {
    open: Option<OpenBlock>,
}

impl HtmlBlocks {
    /// Rejects a fence or marker found inside an open HTML block.
    ///
    /// Returns whether the line was HTML content the caller must not scan.
    pub(super) fn intercept(
        &mut self,
        scan: &ContainerScan<'_>,
        line_number: usize,
    ) -> Result<bool, String> {
        match self.visit(scan) {
            Verdict::Fence => Err(format!(
                "the marker or fence on line {line_number} is inside an HTML block, where \
                 CommonMark and rustdoc give it no meaning; separate the example from the HTML \
                 with a blank line"
            )),
            Verdict::Content => Ok(true),
            Verdict::Markdown => Ok(false),
        }
    }

    /// Whether an HTML block is open in `container`.
    ///
    /// The scanner asks before opening a container, because a `>` or list
    /// marker inside raw HTML is content rather than a new container. The
    /// container identity is part of the question: a block cannot outlive the
    /// quote or item that holds it, so a line outside that container ends the
    /// HTML even though the tracker has not visited the line yet.
    pub(super) fn is_open_in(&self, container: usize) -> bool {
        self.open
            .as_ref()
            .is_some_and(|block| block.container == container)
    }

    /// Classifies a line while a block is open, ending the block if it does.
    fn visit_open(&mut self, scan: &ContainerScan<'_>) -> Verdict {
        let Some(block) = self.open.take() else {
            return Verdict::Markdown;
        };
        if scan.container != block.container {
            // The abandoned block's container ended here, but this line may
            // open a fresh block of its own, so it is classified again from
            // the start rather than assumed to be Markdown.
            return self.visit(scan);
        }
        if ends_here(&block, scan.content) {
            // A terminating line is still part of the HTML: the `-->` or
            // closing tag that ends the block occurs on it, so anything else
            // there is literal text rather than a marker or fence.
            return match block.end {
                End::Blank => Verdict::Markdown,
                End::Terminators(_) => Verdict::Content,
            };
        }
        self.open = Some(block);
        if scan
            .content
            .is_some_and(|content| is_fence_or_marker(Line::new(content)))
        {
            Verdict::Fence
        } else {
            Verdict::Content
        }
    }

    /// Classifies the line by its stripped content and the state carried over.
    fn visit(&mut self, scan: &ContainerScan<'_>) -> Verdict {
        if self.open.is_some() {
            return self.visit_open(scan);
        }
        let Some(content) = scan.content else {
            return Verdict::Markdown;
        };
        let Some(end) = block_end(Line::new(content)) else {
            return Verdict::Markdown;
        };
        self.open = Some(OpenBlock {
            container: scan.container,
            end,
        });
        Verdict::Content
    }
}

/// Whether the stripped content is a `CommonMark` blank line.
///
/// `None` is indented code, which is content and keeps a block open.
fn is_blank_content(content: Option<&str>) -> bool { content.is_some_and(is_ascii_blank) }

/// Whether `block`'s end condition is satisfied by `content`.
///
/// A blank-terminated block ends at a blank line; a raw-text block such as
/// `<script>` ends only at its own closing tag, so a fence inside it stays
/// literal however many blank lines it holds.
fn ends_here(block: &OpenBlock, content: Option<&str>) -> bool {
    match block.end {
        End::Blank => is_blank_content(content),
        End::Terminators(terminators) => content.is_some_and(|text| {
            terminators
                .iter()
                .any(|terminator| contains_ignore_ascii_case(text, terminator))
        }),
    }
}

/// Whether `text` contains `needle`, ignoring ASCII case.
///
/// HTML tag names are case-insensitive, so `</SCRIPT>` closes a `<script>`
/// block opened in any case.
fn contains_ignore_ascii_case(text: &str, needle: &str) -> bool {
    text.to_ascii_lowercase()
        .contains(&needle.to_ascii_lowercase())
}

/// How `content` opens an HTML block, when it opens one that outlives its line.
///
/// A form that closes on its own line—a comment with `-->`, a processing
/// instruction with `?>`, a declaration with `>`—does not open a block, so
/// Markdown after it is unaffected.
fn block_end(line: Line<'_>) -> Option<End> {
    let trimmed = line.as_str().trim_start_matches(' ');
    let rest = trimmed.strip_prefix('<')?;
    match marker_form(rest) {
        Some(MarkerForm::Opens(end)) => return Some(end),
        Some(MarkerForm::ClosesOnLine) => return None,
        None => {}
    }
    if let Some(closing) = rest.strip_prefix('/') {
        // A closing tag opens a blank-terminated block either because it names
        // a block-level element (type 6) or because it is a complete tag alone
        // on its line (type 7); it opens nothing a later tag closes.
        let tag = tag_name(closing)?;
        return (is_block_tag(tag) || complete_tag_only(rest)).then_some(End::Blank);
    }
    let tag = tag_name(rest)?;
    if let Some(end) = raw_text_terminator(tag) {
        let End::Terminators(terminators) = end else {
            return Some(end);
        };
        let closed = terminators
            .iter()
            .any(|terminator| contains_ignore_ascii_case(trimmed, terminator));
        return (!closed).then_some(end);
    }
    if is_block_tag(tag) {
        return Some(End::Blank);
    }
    // `CommonMark` type 7 is one complete tag followed only by spaces or tabs.
    complete_tag_only(rest).then_some(End::Blank)
}

/// Whether `content` carries a marker or a fence delimiter.
///
/// Inside an HTML block either one would be recorded as Markdown by a scanner
/// that ignored the block, so both are rejected together. A delimiter's run
/// must repeat one character, so mixed punctuation in literal HTML is content.
fn is_fence_or_marker(line: Line<'_>) -> bool {
    let trimmed = line.as_str().trim_start_matches(' ');
    if trimmed.starts_with("<!-- tested-example:") {
        return true;
    }
    let Some(first) = trimmed
        .chars()
        .next()
        .filter(|character| matches!(character, '`' | '~'))
    else {
        return false;
    };
    trimmed
        .chars()
        .take_while(|character| *character == first)
        .count()
        >= 3
}
