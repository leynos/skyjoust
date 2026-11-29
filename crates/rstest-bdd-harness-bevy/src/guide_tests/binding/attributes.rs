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
pub(super) fn scenario_attribute(body: &str, quoted: bool) -> Option<String> {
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
        let end = attribute_end(rest)?;
        return rest.get(..end).map(strip_comments);
    }
    None
}

/// Returns the byte offset of the attribute's closing `)]`.
///
/// The scan skips strings and comments, so a `)]` inside either does not end
/// the attribute early.
fn attribute_end(text: &str) -> Option<usize> {
    let characters: Vec<char> = text.chars().collect();
    let mut cursor = Cursor::default();
    let mut string = StringState::default();
    let mut depth = 0usize;
    while let Some(character) = cursor.get(&characters) {
        if depth > 0 {
            cursor = advance_comment(&characters, cursor, &mut depth);
            continue;
        }
        if string.open {
            cursor = string.advance(&characters, cursor);
            continue;
        }
        match (character, cursor.ahead().get(&characters)) {
            ('/', Some('/')) => cursor = skip_line_comment(&characters, cursor),
            ('/', Some('*')) => {
                depth = 1;
                cursor = cursor.ahead().ahead();
            }
            ('"', _) => {
                string.open = true;
                cursor = cursor.ahead();
            }
            (')', Some(']')) => return Some(byte_offset(&characters, cursor)),
            _ => cursor = cursor.ahead(),
        }
    }
    None
}

/// The byte offset of `cursor` within the line's characters.
fn byte_offset(characters: &[char], cursor: Cursor) -> usize {
    characters
        .iter()
        .take(cursor.0)
        .map(|character| character.len_utf8())
        .sum()
}

/// Returns `text` with its comments removed.
///
/// A comment inside a `#[scenario(...)]` attribute must not supply a value, so
/// arguments are searched in the attribute's code only. String literals are
/// kept, and a `//` runs to the end of its line.
fn strip_comments(text: &str) -> String {
    let characters: Vec<char> = text.chars().collect();
    let mut cursor = Cursor::default();
    let mut string = StringState::default();
    let mut depth = 0usize;
    let mut code = String::new();
    while let Some(character) = cursor.get(&characters) {
        if depth > 0 {
            cursor = advance_comment(&characters, cursor, &mut depth);
        } else if string.open {
            cursor = string.advance(&characters, cursor);
            code.push(character);
        } else {
            match (character, cursor.ahead().get(&characters)) {
                ('/', Some('/')) => cursor = skip_line_comment(&characters, cursor),
                ('/', Some('*')) => {
                    depth = 1;
                    cursor = cursor.ahead().ahead();
                }
                ('"', _) => {
                    string.open = true;
                    code.push(character);
                    cursor = cursor.ahead();
                }
                _ => {
                    code.push(character);
                    cursor = cursor.ahead();
                }
            }
        }
    }
    code
}

/// Skips a `//` comment, keeping its line ending.
fn skip_line_comment(characters: &[char], mut position: Cursor) -> Cursor {
    while let Some(character) = position.get(characters) {
        position = position.ahead();
        if character == '\n' {
            break;
        }
    }
    position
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
    /// The ordinary string state, carried across lines.
    ///
    /// Rust strings may span lines, so a literal opened on one line keeps the
    /// following lines literal until its closing quote.
    string: StringState,
}

impl Literals {
    /// Updates the lexical state and reports whether the line is literal.
    fn skips(&mut self, text: Text<'_>) -> bool {
        let was_literal = self.raw_hashes.is_some() || self.comment_depth > 0;
        let enters = self.scan(text.as_str());
        was_literal || enters
    }

    /// Scans one line, reporting whether it enters a string or comment.
    ///
    /// A line can hold code before a comment (`let x = 1; /*`), a completed
    /// string before one (`let s = "x"; /*`), or a character literal such as
    /// `'"'`, so the scan tracks strings, character literals, raw strings, and
    /// nested block comments together.
    fn scan(&mut self, line: &str) -> bool {
        let characters: Vec<char> = line.chars().collect();
        let mut cursor = Cursor::default();
        let entered = self.in_literal();
        while cursor.get(&characters).is_some() {
            if let Some(next) = self.advance_literal(&characters, cursor) {
                cursor = next;
                continue;
            }
            let Some(next) = self.code_step(&characters, cursor) else {
                break;
            };
            cursor = next;
        }
        // A string that opens and closes on the line leaves it as code; only a
        // literal still open at the end hides what follows.
        entered || self.in_literal()
    }

    /// Whether any string, raw string, or comment is open.
    fn in_literal(&self) -> bool {
        self.raw_hashes.is_some() || self.comment_depth > 0 || self.string.open
    }

    /// Advances while a literal is open, if one is.
    fn advance_literal(&mut self, characters: &[char], cursor: Cursor) -> Option<Cursor> {
        if let Some(hashes) = self.raw_hashes {
            return Some(advance_raw(
                characters,
                cursor,
                hashes,
                &mut self.raw_hashes,
            ));
        }
        if self.comment_depth > 0 {
            return Some(advance_comment(characters, cursor, &mut self.comment_depth));
        }
        let open = self.string.open;
        open.then(|| self.string.advance(characters, cursor))
    }

    /// Advances one character of code, or returns `None` at a line comment.
    fn code_step(&mut self, characters: &[char], cursor: Cursor) -> Option<Cursor> {
        let character = cursor.get(characters)?;
        match (character, cursor.ahead().get(characters)) {
            ('/', Some('/')) => None,
            ('/', Some('*')) => {
                self.comment_depth = 1;
                Some(cursor.ahead().ahead())
            }
            ('"', _) => {
                self.string.open = true;
                Some(cursor.ahead())
            }
            ('\'', _) => Some(skip_char_literal(characters, cursor)),
            ('r', _) if opens_raw(characters, cursor) => {
                let hashes = raw_hashes(characters, cursor);
                self.raw_hashes = Some(hashes);
                Some(cursor.ahead_by(hashes + 2))
            }
            _ => Some(cursor.ahead()),
        }
    }
}

/// A character position within the scanned line.
#[derive(Clone, Copy, Default)]
struct Cursor(usize);

impl Cursor {
    fn get(self, characters: &[char]) -> Option<char> { characters.get(self.0).copied() }

    fn ahead(self) -> Self { Self(self.0 + 1) }

    fn ahead_by(self, count: usize) -> Self { Self(self.0 + count) }
}

/// Whether a normal string is open and whether the last character escaped.
#[derive(Default)]
struct StringState {
    open: bool,
    escaped: bool,
}

impl StringState {
    /// Advances one character, updating the string and escape state.
    fn advance(&mut self, characters: &[char], cursor: Cursor) -> Cursor {
        match cursor.get(characters) {
            Some('\\') if !self.escaped => self.escaped = true,
            Some('"') if !self.escaped => self.open = false,
            _ => self.escaped = false,
        }
        cursor.ahead()
    }
}

/// Advances an open raw string by one character, clearing it when it closes.
fn advance_raw(
    characters: &[char],
    cursor: Cursor,
    hashes: usize,
    raw: &mut Option<usize>,
) -> Cursor {
    let closes = cursor.get(characters) == Some('"') && closes_raw(characters, cursor, hashes);
    if closes {
        *raw = None;
    }
    cursor.ahead()
}

/// Advances an open block comment by one delimiter.
fn advance_comment(characters: &[char], cursor: Cursor, depth: &mut usize) -> Cursor {
    match (cursor.get(characters), cursor.ahead().get(characters)) {
        (Some('/'), Some('*')) => {
            *depth += 1;
            cursor.ahead().ahead()
        }
        (Some('*'), Some('/')) => {
            *depth = depth.saturating_sub(1);
            cursor.ahead().ahead()
        }
        _ => cursor.ahead(),
    }
}

/// Whether `cursor` starts a raw string that is not inside an identifier.
fn opens_raw(characters: &[char], cursor: Cursor) -> bool {
    let boundary = cursor.0 == 0
        || characters
            .get(cursor.0 - 1)
            .is_none_or(|previous| !previous.is_alphanumeric() && *previous != '_');
    if !boundary || cursor.get(characters) != Some('r') {
        return false;
    }
    let hashes = raw_hashes(characters, cursor);
    cursor.ahead_by(hashes).ahead().get(characters) == Some('"')
}

/// The number of `#` characters after the `r` at `cursor`.
fn raw_hashes(characters: &[char], cursor: Cursor) -> usize {
    characters
        .get(cursor.0 + 1..)
        .unwrap_or_default()
        .iter()
        .take_while(|character| **character == '#')
        .count()
}

/// Whether the quote at `cursor` closes a raw string with `hashes` hashes.
fn closes_raw(characters: &[char], cursor: Cursor, hashes: usize) -> bool {
    raw_hashes_from(characters, cursor) >= hashes
}

/// The number of `#` characters immediately after `cursor`.
fn raw_hashes_from(characters: &[char], cursor: Cursor) -> usize {
    characters
        .get(cursor.0 + 1..)
        .unwrap_or_default()
        .iter()
        .take_while(|character| **character == '#')
        .count()
}

/// Skips a character literal starting at `cursor`, returning the next cursor.
fn skip_char_literal(characters: &[char], cursor: Cursor) -> Cursor {
    let escaped = cursor.ahead().get(characters) == Some('\\');
    let close = if escaped {
        cursor.ahead_by(3)
    } else {
        cursor.ahead_by(2)
    };
    if close.get(characters) == Some('\'') {
        close.ahead()
    } else {
        cursor.ahead()
    }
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
