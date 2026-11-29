//! The guide's scenario fence and the values its body carries.
//!
//! The scanner owns container and HTML recognition, so the fence is selected
//! by its marker rather than by searching the raw guide. The body excludes the
//! opener's info string, and `path` and `index` are read from inside the
//! `#[scenario(...)]` attribute.

use super::attributes::scenario_attribute;
use crate::guide_tests::parser::parse_fences;
/// Marker identifying the guide's scenario fence.
pub(super) const MARKER_LINE: &str = "<!-- tested-example: bevy-harness-scenario -->";

/// The attribute prefix naming the feature a fence binds.
const PATH_PREFIX: &str = "path = \"";

/// The attribute prefix selecting one scenario of that feature.
const INDEX_PREFIX: &str = "index = ";

/// The guide's scenario fence, located by the scanner itself.
pub(super) struct Fence<'a> {
    pub(super) body: &'a str,
    /// Whether the fence sat inside a block quote.
    pub(super) quoted: bool,
}

/// Returns the quoted text following `prefix` in `text`.
fn quoted_after<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let rest = text.get(text.find(prefix)? + prefix.len()..)?;
    rest.get(..rest.find('"')?)
}

impl<'a> Fence<'a> {
    /// Returns the fence body that `MARKER_LINE` introduces in `guide`.
    ///
    /// The scanner owns container and HTML recognition, so a marker-shaped
    /// line inside an earlier example stays literal and an info string never
    /// reaches the body. The body keeps its container prefixes as written.
    pub(super) fn in_guide(guide: &'a str) -> Option<Self> {
        let marker = MARKER_LINE
            .strip_prefix("<!-- tested-example: ")?
            .strip_suffix(" -->")?;
        parse_fences(guide)
            .ok()?
            .into_iter()
            .find(|fence| fence.marker == Some(marker))
            .map(|fence| Self {
                body: fence.body,
                quoted: fence.quoted,
            })
    }

    /// Returns the feature path the fence binds.
    pub(super) fn path(&self) -> Option<String> {
        let attribute = scenario_attribute(self.body, self.quoted)?;
        quoted_after(&attribute, PATH_PREFIX).map(str::to_owned)
    }

    /// Returns the zero-based scenario index the fence selects.
    pub(super) fn index(&self) -> Option<usize> {
        let attribute = scenario_attribute(self.body, self.quoted)?;
        let start = attribute.find(INDEX_PREFIX)? + INDEX_PREFIX.len();
        let digits: String = attribute
            .get(start..)?
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        digits.parse().ok()
    }
}
