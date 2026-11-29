//! Lexical classification of `CommonMark` HTML forms.
//!
//! A line that begins with `<` is one of the five marker forms, a block-level
//! tag, a raw-text element, or a complete tag alone on its line. Deciding which
//! is this module's whole job; [`super::html`] owns the block state that the
//! answer drives.

use super::line::Line;

/// How an HTML block ends.
pub(super) enum End {
    /// A blank line, as for a block-level tag or a complete tag on its line.
    Blank,
    /// Any of these literal terminators ends the block.
    ///
    /// A comment, declaration, or instruction has one; every raw-text block
    /// accepts all four closing tags, as `CommonMark`'s type 1 end condition
    /// names `</script>`, `</pre>`, `</style>`, and `</textarea>` together.
    Terminators(&'static [&'static str]),
}

/// Whether `content` opens an HTML block that may interrupt a paragraph.
///
/// `CommonMark` lets the block-level forms interrupt a paragraph, but a
/// complete tag alone on its line does not: `<em>` there is paragraph text, so
/// a list item continues across it rather than ending.
pub(super) fn interrupts_paragraph(line: Line<'_>) -> bool {
    let Some(rest) = line.as_str().trim_start_matches(' ').strip_prefix('<') else {
        return false;
    };
    if marker_form(rest).is_some() {
        return true;
    }
    let Some(tag) = tag_name(rest.strip_prefix('/').unwrap_or(rest)) else {
        return false;
    };
    INTERRUPTING_TAGS
        .iter()
        .any(|name| name.eq_ignore_ascii_case(tag))
}

/// The tag names whose HTML blocks may interrupt a paragraph.
///
/// The list combines `CommonMark`'s block tag names with its raw-text elements;
/// any other tag is inline and may not interrupt a paragraph.
const INTERRUPTING_TAGS: &[&str] = &[
    "address",
    "article",
    "aside",
    "base",
    "basefont",
    "blockquote",
    "body",
    "caption",
    "center",
    "col",
    "colgroup",
    "dd",
    "details",
    "dialog",
    "dir",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "frame",
    "frameset",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "header",
    "hr",
    "html",
    "iframe",
    "legend",
    "li",
    "link",
    "main",
    "menu",
    "menuitem",
    "nav",
    "noframes",
    "ol",
    "optgroup",
    "option",
    "p",
    "param",
    "pre",
    "script",
    "search",
    "section",
    "style",
    "summary",
    "table",
    "tbody",
    "td",
    "textarea",
    "tfoot",
    "th",
    "thead",
    "title",
    "tr",
    "track",
    "ul",
];

/// What a comment, declaration, or instruction opener does to a block.
pub(super) enum MarkerForm {
    /// The form opens a block that ends at the given condition.
    Opens(End),
    /// The form is complete on its own line and opens nothing.
    ClosesOnLine,
}

/// Classifies the text after `<` as a comment, declaration, or instruction.
///
/// `CommonMark` form 2 is `<!--`, form 3 is `<?`, form 4 is `<!` followed by
/// an ASCII letter, and form 5 is `<![CDATA[`. Anything else beginning with
/// `<!`—such as `<!1>`—is paragraph text, so it neither opens a block nor
/// interrupts a list item.
pub(super) fn marker_form(rest: &str) -> Option<MarkerForm> {
    if let Some(inner) = rest.strip_prefix('?') {
        return Some(opening(inner, "?>", End::Terminators(&["?>"])));
    }
    let inner = rest.strip_prefix('!')?;
    if let Some(after_open) = inner.strip_prefix("[CDATA[") {
        return Some(opening(after_open, "]]>", End::Terminators(&["]]>"])));
    }
    if let Some(after_dashes) = inner.strip_prefix("--") {
        return Some(opening(after_dashes, "-->", End::Terminators(&["-->"])));
    }
    if !inner.starts_with(|character: char| character.is_ascii_alphabetic()) {
        return None;
    }
    Some(opening(inner, ">", End::Terminators(&[">"])))
}

/// The form for `inner`, which opens a block unless its terminator is present.
fn opening(inner: &str, terminator: &str, end: End) -> MarkerForm {
    if inner.contains(terminator) {
        MarkerForm::ClosesOnLine
    } else {
        MarkerForm::Opens(end)
    }
}

/// The closing tag of a raw-text element, whose block ignores blank lines.
pub(super) fn raw_text_terminator(tag: &str) -> Option<End> {
    const RAW_TEXT: &[&str] = &["script", "pre", "style", "textarea"];
    const TERMINATORS: &[&str] = &["</script>", "</pre>", "</style>", "</textarea>"];
    let lower = tag.to_ascii_lowercase();
    RAW_TEXT
        .contains(&lower.as_str())
        .then_some(End::Terminators(TERMINATORS))
}

/// Whether `tag` names one of `CommonMark`'s block-level elements.
pub(super) fn is_block_tag(tag: &str) -> bool {
    INTERRUPTING_TAGS
        .iter()
        .any(|name| name.eq_ignore_ascii_case(tag))
}

/// Whether `rest` is one complete tag followed only by spaces or tabs.
///
/// This is `CommonMark`'s type 7 form, which cannot carry content after the
/// tag: `<em>` alone opens a block, while `<em>text` is paragraph content. A
/// `>` inside a quoted attribute value makes the test fail closed.
pub(super) fn complete_tag_only(rest: &str) -> bool {
    let Some(close) = rest.find('>') else {
        return false;
    };
    let (tag, closing) = rest.split_at(close);
    let after = closing.get(1..).unwrap_or_default();
    !tag.contains('<')
        && after
            .chars()
            .all(|character| matches!(character, ' ' | '\t'))
}

/// The tag name `text` begins, when a tag boundary follows it.
///
/// The name must start with an ASCII letter, so `<1>` is paragraph content. The
/// boundary test separates a tag from an autolink: `<details>` opens a block,
/// while `<https://example.org>` does not, because a tag name cannot be
/// followed by `:`.
pub(super) fn tag_name(text: &str) -> Option<&str> {
    let length = text
        .bytes()
        .take_while(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
        .count();
    let name = text.get(..length)?;
    if !name.starts_with(|character: char| character.is_ascii_alphabetic()) {
        return None;
    }
    let rest = text.get(length..).unwrap_or_default();
    let boundary = rest.is_empty() || rest.starts_with([' ', '\t', '>', '/']);
    boundary.then_some(name)
}
