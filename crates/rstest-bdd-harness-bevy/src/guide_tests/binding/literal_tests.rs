//! Regressions for literal content that could masquerade as attributes.
//!
//! A scenario opener inside a string or a comment must never supply the
//! values the fence binds.

use super::Fence;

#[test]
fn a_multiline_string_cannot_supply_the_scenario_index() {
    // The fake opener sits inside a string that continues onto the next line,
    // so it must not be selected; the real attribute supplies both values.
    let guide = concat!(
        "<!-- tested-example: bevy-harness-scenario -->\n",
        "```rust\n",
        "const _: &str = \"\n",
        "#[scenario(\n",
        "    index = 1,\n",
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
        fence.path().as_deref(),
        Some("a.feature"),
        "the attribute supplies the path"
    );
}

#[test]
fn a_comment_inside_the_attribute_cannot_supply_the_index() {
    // The comment inside the attribute mentions an index; only the real
    // argument may be read.
    let guide = concat!(
        "<!-- tested-example: bevy-harness-scenario -->\n",
        "```rust\n",
        "#[scenario(\n",
        "    path = \"a.feature\",\n",
        "    // index = 1,\n",
        "    index = 2,\n",
        ")]\n",
        "```\n",
    );
    let fence = Fence::in_guide(guide).expect("the fence is located");

    assert_eq!(
        fence.index(),
        Some(2),
        "the comment must not supply the index"
    );
    assert_eq!(
        fence.path().as_deref(),
        Some("a.feature"),
        "the attribute supplies the path"
    );
}

#[test]
fn a_comment_containing_the_closing_delimiter_keeps_the_attribute_open() {
    let guide = concat!(
        "<!-- tested-example: bevy-harness-scenario -->\n",
        "```rust\n",
        "#[scenario(\n",
        "    path = \"a.feature\",\n",
        "    // Close the attribute with )] after its arguments.\n",
        "    index = 2,\n",
        ")]\n",
        "```\n",
    );
    let fence = Fence::in_guide(guide).expect("the fence is located");

    assert_eq!(
        fence.index(),
        Some(2),
        "the comment's `)]` must not truncate"
    );
    assert_eq!(
        fence.path().as_deref(),
        Some("a.feature"),
        "the attribute must supply the path"
    );
}

#[test]
fn a_comment_marker_inside_a_string_is_not_a_comment() {
    // The path contains `//`; treating it as a comment would truncate the
    // attribute before the index.
    let guide = concat!(
        "<!-- tested-example: bevy-harness-scenario -->\n",
        "```rust\n",
        "#[scenario(path = \"dir//file.feature\", index = 2)]\n",
        "```\n",
    );
    let fence = Fence::in_guide(guide).expect("the fence is located");

    assert_eq!(
        fence.path().as_deref(),
        Some("dir//file.feature"),
        "the string must keep its `//` text"
    );
    assert_eq!(fence.index(), Some(2), "the index follows the string");
}
