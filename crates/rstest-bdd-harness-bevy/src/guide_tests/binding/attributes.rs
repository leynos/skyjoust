//! Reading attributes and step patterns from a fence body.
//!
//! A body line is an attribute only when it is Rust code: a line inside a raw
//! string or a block comment is literal text, and a `>` prefix is a container
//! marker only when the fence itself was quoted. `path` and `index` are read
//! from inside the `#[scenario(...)]` attribute, so a comment cannot shadow
//! them.

use super::{ATTRIBUTES, Fence, Pattern};

/// Strips the block-quote prefixes a quoted body line carries.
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

/// Returns the text after the `#[scenario(` attribute's opening.
///
/// Both `path` and `index` are read from inside the attribute, so a comment
/// mentioning either name cannot shadow the real value.
pub(super) fn scenario_attribute(body: &str) -> Option<&str> {
    let start = body.find("#[scenario(")? + "#[scenario(".len();
    body.get(start..)
}

/// Returns the step patterns `fence` publishes, in body order.
pub(super) fn published_patterns<'a>(fence: &Fence<'a>) -> Vec<Pattern<'a>> {
    let mut literals = Literals::default();
    let mut patterns = Vec::new();
    for line in fence.body.lines() {
        let text = normalized(line, fence.quoted);
        if literals.skips(text) {
            continue;
        }
        if let Some(pattern) = published(text, fence.quoted) {
            patterns.push(pattern);
        }
    }
    patterns
}

/// The body line with any container prefix removed.
fn normalized(line: &str, quoted: bool) -> &str {
    if quoted {
        strip_quote_prefixes(line)
    } else {
        line.trim_start()
    }
}

/// Tracks whether the scan is inside a raw string or a block comment.
#[derive(Default)]
struct Literals {
    /// Hash count of the open raw string, when one is open.
    raw_hashes: Option<usize>,
    /// Whether a block comment is open.
    block_comment: bool,
}

impl Literals {
    /// Updates the literal state and reports whether `text` is literal.
    fn skips(&mut self, text: &str) -> bool {
        if let Some(hashes) = self.raw_hashes {
            return self.advance_raw(text, hashes);
        }
        if self.block_comment {
            return self.advance_comment(text);
        }
        self.opens_literal(text)
    }

    /// Advances an open raw string, reporting that the line is literal.
    fn advance_raw(&mut self, text: &str, hashes: usize) -> bool {
        if closes_raw_string(text, hashes) {
            self.raw_hashes = None;
        }
        true
    }

    /// Advances an open block comment, reporting that the line is literal.
    fn advance_comment(&mut self, text: &str) -> bool {
        if text.contains("*/") {
            self.block_comment = false;
        }
        true
    }

    /// Opens a literal when `text` starts one, reporting that it did.
    fn opens_literal(&mut self, text: &str) -> bool {
        if let Some((hashes, rest)) = raw_string_opener(text) {
            if !closes_raw_string(rest, hashes) {
                self.raw_hashes = Some(hashes);
            }
            return true;
        }
        if let Some(rest) = text.strip_prefix("/*") {
            if !rest.contains("*/") {
                self.block_comment = true;
            }
            return true;
        }
        false
    }
}

/// Returns the hash count and remaining text when `text` opens a raw string.
fn raw_string_opener(text: &str) -> Option<(usize, &str)> {
    let bytes = text.as_bytes();
    for (index, byte) in bytes.iter().enumerate() {
        if *byte != b'r' || continues_identifier(bytes, index) {
            continue;
        }
        let mut cursor = index + 1;
        while bytes.get(cursor) == Some(&b'#') {
            cursor += 1;
        }
        if bytes.get(cursor) == Some(&b'"') {
            return Some((cursor - index - 1, text.get(cursor + 1..)?));
        }
    }
    None
}

/// Whether the byte at `index` continues an identifier.
fn continues_identifier(bytes: &[u8], index: usize) -> bool {
    bytes
        .get(index.wrapping_sub(1))
        .is_some_and(|previous| previous.is_ascii_alphanumeric() || *previous == b'_')
}

/// Whether `text` closes a raw string opened with `hashes` hashes.
fn closes_raw_string(text: &str, hashes: usize) -> bool {
    text.contains(&format!("\"{}", "#".repeat(hashes)))
}

/// Returns the step attribute `line` declares, if it declares one.
fn published(line: &str, quoted: bool) -> Option<Pattern<'_>> {
    let trimmed = if quoted {
        strip_quote_prefixes(line)
    } else {
        line.trim_start()
    };
    ATTRIBUTES.iter().find_map(|(prefix, keyword)| {
        trimmed
            .strip_prefix(prefix)?
            .strip_suffix("\")]")
            .map(|text| Pattern {
                keyword: *keyword,
                text,
            })
    })
}
