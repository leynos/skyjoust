//! Checks that the users' guide's scenario example binds its feature scenario.
//!
//! Rustdoc compiles the guide's `#[scenario]` fence but strips the generated
//! `#[test]` item, so nothing at runtime proves that the fence's step patterns
//! still match the feature scenario it selects. This module supplies that
//! check from the same loader that reads the published guide: it extracts the
//! fence's `path` and `index`, the scenario's steps from the feature text, and
//! the published `#[given]`/`#[when]`/`#[then]` patterns, then requires every
//! scenario step to be matched by a published pattern of the same keyword.
//! A drifted pattern therefore fails the crate's suite even though the
//! fence's hidden driver still calls the step functions directly.

use rstest::rstest;

#[path = "binding/attributes.rs"]
mod attributes;
#[path = "binding/fence.rs"]
mod fence;
#[path = "binding/matching.rs"]
mod matching;

use attributes::published_patterns;
use fence::{Fence, MARKER_LINE};
use matching::matches_text;

/// Feature text the guide's scenario example binds.
const FEATURE: &str = include_str!("../../tests/features/bevy_scenario.feature");

/// The step attributes the guide may publish, with their keywords.
pub(super) const ATTRIBUTES: [(&str, Keyword); 3] = [
    ("#[given(\"", Keyword::Given),
    ("#[when(\"", Keyword::When),
    ("#[then(\"", Keyword::Then),
];

/// The Gherkin keywords a step may carry, with their line prefixes.
const KEYWORDS: [(&str, Keyword); 3] = [
    ("Given ", Keyword::Given),
    ("When ", Keyword::When),
    ("Then ", Keyword::Then),
];

#[test]
fn every_published_pattern_binds_a_step_of_the_selected_scenario() {
    let fence = Fence::in_guide(super::GUIDE).expect("the guide carries the scenario fence");
    assert_eq!(
        fence.path(),
        Some("tests/features/bevy_scenario.feature"),
        "the fence must bind the feature this crate ships"
    );
    let index = fence.index().expect("the fence selects a scenario");
    assert_eq!(
        Feature::name(index).as_deref(),
        Some("Steps share one application across ticks"),
        "the attribute index must select the scenario the guide's driver runs"
    );
    let steps = Feature::steps(index);
    let patterns = published_patterns(&fence);

    assert_eq!(
        steps.len(),
        5,
        "scenario index {index} must have the five steps this test checks, got {steps:?}"
    );
    for step in &steps {
        assert!(
            patterns.iter().any(|pattern| pattern.matches(step)),
            "the {} step {:?} has no published pattern of that keyword; published: {patterns:?}",
            step.keyword,
            step.text
        );
    }
}

/// A step keyword: `Given`, `When`, or `Then`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Keyword {
    Given,
    When,
    Then,
}

impl std::fmt::Display for Keyword {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = match self {
            Self::Given => "Given",
            Self::When => "When",
            Self::Then => "Then",
        };
        formatter.write_str(name)
    }
}

/// One step of a scenario: its keyword and the text after it.
#[derive(Debug)]
struct Step<'a> {
    pub(super) keyword: Keyword,
    pub(super) text: &'a str,
}

/// One published step pattern: its keyword and the `{name:type}` text.
#[derive(Debug)]
pub(super) struct Pattern<'a> {
    keyword: Keyword,
    text: &'a str,
}

impl Pattern<'_> {
    /// Whether this published pattern binds `step`.
    fn matches(&self, step: &Step<'_>) -> bool {
        self.keyword == step.keyword && matches_text(self.text, step.text)
    }
}

/// The scenarios of the guide's feature file.
struct Feature;

impl Feature {
    /// Returns the `Scenario:` name at zero-based `index`.
    fn name(index: usize) -> Option<String> {
        FEATURE
            .lines()
            .filter_map(|line| line.trim().strip_prefix("Scenario:"))
            .nth(index)
            .map(|name| name.trim().to_owned())
    }

    /// Returns the steps of the scenario at zero-based `index`.
    ///
    /// The scenario macro's `index` attribute is zero-based, so `index = 1`
    /// selects the file's second scenario.
    fn steps(index: usize) -> Vec<Step<'static>> {
        let mut current = 0;
        let mut previous = Keyword::Given;
        let mut steps = Vec::new();
        for line in FEATURE.lines().map(str::trim) {
            if line.starts_with("Scenario:") {
                current += 1;
                previous = Keyword::Given;
                continue;
            }
            if current == index + 1
                && let Some(step) = classified_step(line, &mut previous)
            {
                steps.push(step);
            }
        }
        steps
    }
}

/// Returns the step `line` describes, resolving `And`/`But` to `previous`.
fn classified_step<'a>(line: &'a str, previous: &mut Keyword) -> Option<Step<'a>> {
    if let Some((prefix, keyword)) = KEYWORDS.iter().find(|(prefix, _)| line.starts_with(prefix)) {
        *previous = *keyword;
        return line.strip_prefix(prefix).map(|text| Step {
            keyword: *keyword,
            text,
        });
    }
    let text = line
        .strip_prefix("And ")
        .or_else(|| line.strip_prefix("But "))?;
    Some(Step {
        keyword: *previous,
        text,
    })
}

#[rstest]
#[case(">   ```rust\n>   #[scenario(path = \"a.feature\", index = 3)]\n>   ```\n")]
#[case("-    ```rust\n     #[scenario(path = \"a.feature\", index = 3)]\n     ```\n")]
fn a_contained_fence_measures_from_its_container(#[case] block: &str) {
    // Three spaces after a quote marker, and a list item's own content column,
    // are both inside the indentation the scanner accepts.
    let guide = format!("{MARKER_LINE}\n{block}");
    let fence = Fence::in_guide(&guide).unwrap_or_else(|| panic!("{block:?} must be located"));

    assert_eq!(
        fence.path(),
        Some("a.feature"),
        "the path must be read from {block:?}"
    );
    assert_eq!(
        fence.index(),
        Some(3),
        "the index must be read from {block:?}"
    );
}

#[test]
fn a_quoted_fence_publishes_its_patterns() {
    let guide = format!("{MARKER_LINE}\n> ```rust\n> #[given(\"a step\")]\n> ```\n");
    let fence = Fence::in_guide(&guide).expect("the quoted fence is located");
    let patterns = published_patterns(&fence);

    assert_eq!(
        patterns.len(),
        1,
        "the quoted attribute must be published, got {patterns:?}"
    );
}

#[test]
fn a_quote_prefix_inside_a_fence_is_literal() {
    // The `> ```` line is content of the top-level fence, not its closer, so
    // the whole body must be returned.
    let guide = format!(
        "{MARKER_LINE}\n```markdown\n> ```\n#[scenario(path = \"a.feature\", index = 4)]\n```\n"
    );
    let fence = Fence::in_guide(&guide).expect("the fence is located");

    assert!(
        fence.body.contains("> ```"),
        "the quoted line must remain in the body, got {:?}",
        fence.body
    );
    assert_eq!(fence.index(), Some(4), "the body must reach the index");
}

#[test]
fn a_marker_shaped_line_inside_a_fence_is_literal() {
    // The decoy marker is fence content; the real marker follows the fence.
    let guide = concat!(
        "<!-- tested-example: decoy -->\n",
        "```markdown\n",
        "<!-- tested-example: bevy-harness-scenario -->\n",
        "path = \"wrong.feature\"\n",
        "```\n",
        "<!-- tested-example: bevy-harness-scenario -->\n",
        "```rust\n",
        "#[scenario(path = \"right.feature\", index = 2)]\n",
        "```\n",
    );
    let fence = Fence::in_guide(guide).expect("the real fence is located");

    assert_eq!(
        fence.path(),
        Some("right.feature"),
        "the literal marker must not be selected"
    );
    assert_eq!(fence.index(), Some(2), "the real fence supplies the index");
}

#[test]
fn the_info_string_cannot_supply_the_attributes() {
    let guide = concat!(
        "<!-- tested-example: bevy-harness-scenario -->\n",
        "~~~rust path = \"tests/features/wrong.feature\" index = 7\n",
        "#[scenario(path = \"tests/features/right.feature\", index = 2)]\n",
        "~~~\n",
    );
    let fence = Fence::in_guide(guide).expect("the fence is located");

    assert_eq!(
        fence.path(),
        Some("tests/features/right.feature"),
        "the attribute must supply the path, not the info string"
    );
    assert_eq!(
        fence.index(),
        Some(2),
        "the attribute must supply the index, not the info string"
    );
}

#[test]
fn a_quoted_pattern_in_a_rust_fence_is_literal() {
    // The `>` line is string content inside a top-level Rust fence, so it must
    // not be counted as a published step.
    let guide = concat!(
        "<!-- tested-example: bevy-harness-scenario -->\n",
        "```rust\n",
        "const TEXT: &str = r#\"\n",
        "> #[given(\"a fake step\")]\n",
        "\"#;\n",
        "```\n",
    );
    let fence = Fence::in_guide(guide).expect("the fence is located");

    assert!(
        published_patterns(&fence).is_empty(),
        "literal string content must not publish a pattern, got {:?}",
        published_patterns(&fence)
    );
}

#[rstest]
#[case("```rust", "```", true)]
#[case("~~~rust", "~~~", true)]
#[case("  ```rust", "  ```", true)]
#[case("````rust", "```", false)]
fn the_locator_accepts_every_fence_form(
    #[case] opener: &str,
    #[case] closer: &str,
    #[case] found: bool,
) {
    let guide = format!(
        "{MARKER_LINE}\n{opener}\n#[scenario(path = \"a.feature\", index = 0)]\n{closer}\n"
    );
    let located = Fence::in_guide(&guide);

    assert_eq!(
        located.is_some(),
        found,
        "opener {opener:?} with closer {closer:?} must be found only when valid"
    );
    if found {
        let fence = located.expect("the fence was located");
        assert_eq!(
            fence.path(),
            Some("a.feature"),
            "the body must carry the path"
        );
    }
}

#[rstest]
#[case("// index = 1, path = \"wrong.feature\"\n")]
#[case("// #[scenario(path = \"wrong.feature\", index = 1)]\n")]
fn a_comment_cannot_shadow_the_scenario_attribute(#[case] comment: &str) {
    let guide = format!(
        "{MARKER_LINE}\n```rust\n{comment}#[scenario(path = \"a.feature\", index = 2)]\n```\n"
    );
    let fence = Fence::in_guide(&guide).expect("the fence is located");

    assert_eq!(
        fence.index(),
        Some(2),
        "the comment {comment:?} must not be selected"
    );
    assert_eq!(
        fence.path(),
        Some("a.feature"),
        "the real attribute must supply the path, not {comment:?}"
    );
}

#[rstest]
#[case("const TEXT: &str = r#\"\n#[given(\"a fake step\")]\n\"#;\n")]
#[case("const _: () = (); /*\n#[given(\"a fake step\")]\n*/\n")]
#[case("/* outer\n    /* nested */\n#[given(\"a fake step\")]\n*/\n")]
#[case("/* outer\n\" /* inner */\n#[given(\"a fake step\")]\n*/\n")]
#[case("const TEXT: &str = r\"\n#[given(\"a fake step\")]\n\";\n")]
#[case("const NOTE: &str = \"note\"; /*\n#[given(\"a fake step\")]\n*/\n")]
fn literal_content_does_not_publish_a_pattern(#[case] literal: &str) {
    let guide = format!("{MARKER_LINE}\n```rust\n{literal}#[given(\"the real step\")]\n```\n");
    let fence = Fence::in_guide(&guide).expect("the fence is located");
    let patterns = published_patterns(&fence);

    assert_eq!(
        patterns.len(),
        1,
        "only the real attribute may be published for {literal:?}, got {patterns:?}"
    );
    assert_eq!(
        patterns.first().map(|pattern| pattern.text),
        Some("the real step"),
        "the literal content must be ignored"
    );
}

#[test]
fn a_multiline_string_cannot_supply_the_scenario_index() {
    // The fake opener sits inside a string that continues onto the next line,
    // so it must not be selected; the real attribute supplies both values.
    let guide = concat!(
        "<!-- tested-example: bevy-harness-scenario -->\n",
        "```rust\n",
        "const _: &str = \"\n",
        "#[scenario(path = \"wrong.feature\", index = 1,\n",
        "\";\n",
        "#[scenario(path = \"a.feature\", index = 2)]\n",
        "```\n",
    );
    let fence = Fence::in_guide(guide).expect("the fence is located");

    assert_eq!(
        fence.index(),
        Some(2),
        "the string must not supply the index"
    );
    assert_eq!(
        fence.path(),
        Some("a.feature"),
        "the attribute supplies the path"
    );
}
