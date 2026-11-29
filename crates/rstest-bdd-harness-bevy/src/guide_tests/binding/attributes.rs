//! Reading attributes and step patterns from a fence body.
//!
//! A body line is an attribute only when it is Rust code: a line inside a raw
//! string or a block comment is literal text, and a `>` prefix is a container
//! marker only when the fence itself was quoted. `path` and `index` are read
//! from inside the `#[scenario(...)]` attribute, so a comment cannot shadow
//! them.

use super::{ATTRIBUTES, Fence, Pattern};

/// Strips the block-quote prefixes a quoted body line carries.
fn strip_quote_prefixes(line: Text<'_>) -> Text<'_> {
    let mut rest = line.as_str();
    loop {
        let trimmed = rest.trim_start_matches(' ');
        let Some(after) = trimmed.strip_prefix('>') else {
            return Text(trimmed);
        };
        rest = after.strip_prefix([' ', '\t']).unwrap_or(after);
    }
}

/// One body line, already stripped of its container prefixes.
#[derive(Clone, Copy)]
struct Text<'a>(&'a str);

impl<'a> Text<'a> {
    fn as_str(self) -> &'a str { self.0 }
}

/// Returns the text after the `#[scenario(` attribute's opening.
///
/// Both `path` and `index` are read from inside the attribute, so a comment
/// mentioning either name cannot shadow the real value.
pub(super) fn scenario_attribute(body: &str, quoted: bool) -> Option<&str> {
    let mut literals = Literals::default();
    let mut offset = 0;
    for raw in body.split_inclusive('\n') {
        let line = raw.strip_suffix('\n').unwrap_or(raw);
        let text = if quoted {
            strip_quote_prefixes(Text(line))
        } else {
            Text(line.trim_start())
        };
        if literals.skips(text) || !text.as_str().starts_with("#[scenario(") {
            offset += raw.len();
            continue;
        }
        let start = offset + (line.len() - text.as_str().len());
        let rest = body.get(start + "#[scenario(".len()..)?;
        return rest.get(..rest.find(")]")?);
    }
    None
}

/// Returns the step patterns `fence` publishes, in body order.
pub(super) fn published_patterns<'a>(fence: &Fence<'a>) -> Vec<Pattern<'a>> {
    let mut literals = Literals::default();
    let mut patterns = Vec::new();
    for line in fence.body.lines() {
        let text = if fence.quoted {
            strip_quote_prefixes(Text(line))
        } else {
            Text(line.trim_start())
        };
        if literals.skips(text) {
            continue;
        }
        if let Some(pattern) = published(text, fence.quoted) {
            patterns.push(pattern);
        }
    }
    patterns
}

/// Tracks whether the scan is inside a raw string or a block comment.
#[derive(Default)]
struct Literals {
    /// Hash count of the open raw string, when one is open.
    raw_hashes: Option<usize>,
    /// Nesting depth of the open block comment, zero when none is open.
    ///
    /// Rust block comments nest, so `/* /* */` leaves one comment open.
    comment_depth: usize,
}

impl Literals {
    /// Updates the literal state and reports whether `text` is literal.
    fn skips(&mut self, text: Text<'_>) -> bool {
        match (self.raw_hashes, self.comment_depth) {
            (Some(hashes), _) => self.close_raw(text, hashes),
            (None, depth) if depth > 0 => self.advance_comment(text),
            (None, _) => self.opens_literal(text),
        }
    }

    /// Advances an open raw string, reporting that the line is literal.
    fn close_raw(&mut self, text: Text<'_>, hashes: usize) -> bool {
        if closes_raw_string(text, hashes) {
            self.raw_hashes = None;
        }
        true
    }

    /// Advances an open block comment, reporting that the line is literal.
    fn advance_comment(&mut self, text: Text<'_>) -> bool {
        self.comment_depth = comment_depth(text.as_str(), self.comment_depth);
        true
    }

    /// Opens a literal when `text` starts one, reporting that it did.
    fn opens_literal(&mut self, text: Text<'_>) -> bool {
        if let Some((hashes, rest)) = raw_string_opener(text) {
            if !closes_raw_string(rest, hashes) {
                self.raw_hashes = Some(hashes);
            }
            return true;
        }
        let depth = comment_depth(text.as_str(), 0);
        if depth > 0 {
            self.comment_depth = depth;
            return true;
        }
        false
    }
}

/// Returns the hash count and remaining text when `text` opens a raw string.
fn raw_string_opener(text: Text<'_>) -> Option<(usize, Text<'_>)> {
    let bytes = text.as_str().as_bytes();
    for (index, byte) in bytes.iter().enumerate() {
        let continues_identifier = bytes
            .get(index.wrapping_sub(1))
            .is_some_and(|previous| previous.is_ascii_alphanumeric() || *previous == b'_');
        if *byte != b'r' || continues_identifier {
            continue;
        }
        let mut cursor = index + 1;
        while bytes.get(cursor) == Some(&b'#') {
            cursor += 1;
        }
        if bytes.get(cursor) == Some(&b'"') {
            return Some((cursor - index - 1, Text(text.as_str().get(cursor + 1..)?)));
        }
    }
    None
}

/// The block-comment depth after scanning `text` from `start` depth.
///
/// Rust's block comments nest, so the scan counts openers and closers rather
/// than stopping at the first `*/`. A `/*` after a quote on the same line is
/// treated as string content, which keeps `let s = "/*";` from opening one.
fn comment_depth(text: &str, start: usize) -> usize {
    // Inside a comment every character is comment text, so the scan covers the
    // whole line. A fresh comment opens only where `/*` is not string content.
    let scan_from = if start > 0 {
        0
    } else {
        let Some(open) = text.find("/*") else {
            return 0;
        };
        if text.get(..open).is_some_and(|before| before.contains('"')) {
            return 0;
        }
        open
    };
    let mut characters = text.get(scan_from..).unwrap_or_default().chars().peekable();
    let mut depth = start;
    while let Some(character) = characters.next() {
        match (character, characters.peek().copied()) {
            ('/', Some('*')) => {
                depth += 1;
                characters.next();
            }
            ('*', Some('/')) => {
                depth = depth.saturating_sub(1);
                characters.next();
            }
            _ => {}
        }
    }
    depth
}

/// Whether `text` closes a raw string opened with `hashes` hashes.
fn closes_raw_string(text: Text<'_>, hashes: usize) -> bool {
    text.as_str().contains(&format!("\"{}", "#".repeat(hashes)))
}

/// Returns the step attribute `line` declares, if it declares one.
fn published(line: Text<'_>, quoted: bool) -> Option<Pattern<'_>> {
    let normalized = if quoted {
        strip_quote_prefixes(line)
    } else {
        Text(line.as_str().trim_start())
    };
    let trimmed = normalized.as_str();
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
