//! Regression tests for the container, blank-line, and marker findings.
//!
//! Each test pins one layout the scanner previously mis-read: thematic breaks
//! that look like list markers, Unicode blank lines, tab-separated headings and
//! list markers, unquoted lazy continuations, and quote-shaped fence content.

use super::{parse_fences, single_fence};

#[test]
fn a_thematic_break_is_not_a_list_marker() {
    // `- - -` is a thematic break, so the four-space lines after it are an
    // indented code block. Reading the break as three items would strip that
    // indentation and record a fence CommonMark sees as code.
    let fences = parse_fences(concat!(
        "- - -\n",
        "\n",
        "    <!-- tested-example: after-break -->\n",
        "    ```rust\n",
        "    let value = 1;\n",
        "    ```\n",
    ))
    .expect("the break and the code block must parse");

    assert!(
        fences.is_empty(),
        "the indented code must not be recorded as a fence, got {fences:?}"
    );
}

#[test]
fn a_non_breaking_space_line_is_not_blank() {
    // Only ASCII spaces and tabs make a line blank, so U+00A0 is content and
    // may not separate a marker from its fence.
    let error = parse_fences(concat!(
        "<!-- tested-example: nbsp-gap -->\n",
        "\u{a0}\n",
        "```rust\n",
        "let value = 1;\n",
        "```\n",
    ))
    .expect_err("a non-breaking-space line must not bridge the marker gap");

    assert!(
        error.contains("not followed by a fence"),
        "the error must report the dangling marker, got {error:?}"
    );
}

#[test]
fn an_atx_heading_may_be_followed_by_a_tab() {
    // The heading legitimately ends the list item, so the tab after the hashes
    // must not be mistaken for a lazy continuation.
    let fence = single_fence(
        concat!(
            "- Item\n",
            "#\tHeading\n\n```rust\n",
            "let value = 1;\n```\n"
        ),
        "a tab-separated heading after a list item",
    );

    assert!(
        fence.marker.is_none(),
        "the fence stays visible so the marker check can reject it"
    );
}

#[test]
fn an_unquoted_lazy_continuation_is_rejected() {
    // CommonMark keeps the quote and its item across the unquoted line, so the
    // later fence belongs to them; dropping both would hide it.
    let error = parse_fences(concat!(
        "> - Item\n",
        "continuation\n",
        ">\n",
        ">     ```rust\n",
        ">     let value = 1;\n",
        ">     ```\n",
    ))
    .expect_err("an unquoted continuation must not silently drop the quote");

    assert!(
        error.contains("without its marker"),
        "the error must explain the omitted quote prefix, got {error:?}"
    );
}

#[test]
fn a_tab_padded_list_marker_is_rejected() {
    let error = parse_fences(concat!(
        "  -\tItem\n",
        "\n    ```rust\n",
        "    let value = 1;\n    ```\n"
    ))
    .expect_err("a tab after a list marker must be rejected");

    assert!(
        error.contains("tab after a list marker"),
        "the error must explain the tab rejection, got {error:?}"
    );
}

#[test]
fn quote_shaped_lines_inside_a_fence_are_content() {
    // A `>` line inside a fence is literal text: opening a quote there would
    // end the fence's container and reject the following plain content.
    let text = concat!(
        "<!-- tested-example: quoted -->\n",
        "```text\n",
        "> quoted\n",
        "plain continuation\n",
        "```\n",
    );
    let fences = parse_fences(text).expect("quote-shaped fence content is literal");
    assert_eq!(
        fences.len(),
        1,
        "the fence must be recorded once, got {fences:?}"
    );
    let marker = fences.first().and_then(|fence| fence.marker);
    assert_eq!(
        marker,
        Some("quoted"),
        "the marker must label the fence, got {fences:?}"
    );
}

#[rstest::rstest]
#[case("```rust```")]
#[case("<!1>")]
#[case("2. two")]
#[case("-")]
fn a_block_start_that_cannot_interrupt_stays_a_continuation(#[case] line: &str) {
    // An inline code span, an invalid declaration prefix, an ordered list that
    // does not start at 1, and an empty item are all paragraph text under
    // `CommonMark`. The item therefore continues and its own fence must stay
    // reachable rather than being read as indented code behind the control.
    let text = format!(
        concat!(
            "<!-- tested-example: control -->\n",
            "```rust\n",
            "let control = 1;\n",
            "```\n",
            "\n",
            "- Item\n",
            "{line}\n",
            "\n",
            "    ```rust\n",
            "    let value = 1;\n",
            "    ```\n",
        ),
        line = line,
    );
    let error = parse_fences(&text).expect_err("the lazy continuation is rejected");
    assert!(
        error.contains(line) && error.contains("continues a list item"),
        "the line {line:?} must be reported as a lazy list continuation, got {error:?}"
    );
}

#[rstest::rstest]
#[case("1. one", 2)]
#[case(" 1. one", 2)]
#[case("-    item", 1)]
#[case("- Item 2", 2)]
#[case("<!DOCTYPE html>", 1)]
#[case("<!-- note -->", 1)]
fn a_valid_block_start_still_interrupts_a_list_item(#[case] line: &str, #[case] count: usize) {
    // Each of these opens a real block, including one indented by a single
    // space, so the item ends. Whether the indented fence below then lands
    // inside the new item or in indented code decides how many fences are
    // recorded, and the control's own fence must always be one of them.
    let text = format!(
        concat!(
            "<!-- tested-example: control -->\n",
            "```rust\n",
            "let control = 1;\n",
            "```\n",
            "\n",
            "- Item\n",
            "{line}\n",
            "\n",
            "    ```rust\n",
            "    let value = 1;\n",
            "    ```\n",
        ),
        line = line,
    );
    let fences = parse_fences(&text)
        .unwrap_or_else(|error| panic!("{line:?} must interrupt the paragraph, got {error:?}"));
    assert_eq!(
        fences.len(),
        count,
        "unexpected fence count for {line:?}, got {fences:?}"
    );
    assert!(
        fences.iter().any(|fence| fence.marker == Some("control")),
        "the control fence must be recorded for {line:?}, got {fences:?}"
    );
}

#[test]
fn a_heading_before_an_unquoted_line_ends_the_quote() {
    // A heading closes its paragraph, so the unquoted line below starts a new
    // top-level block instead of lazily continuing the quote.
    let text = concat!(
        "> # Heading\n",
        "Outside text\n",
        "\n",
        "<!-- tested-example: outside -->\n",
        "```rust\n",
        "let value = 1;\n",
        "```\n",
    );
    let fences = parse_fences(text).expect("the quote ends after the heading");
    assert_eq!(
        fences.len(),
        1,
        "the marked fence must be recorded, got {fences:?}"
    );
}

#[test]
fn an_ordered_sibling_item_continues_the_list() {
    // `2.` repeats the list's delimiter, so it starts a sibling item rather
    // than continuing the previous item's paragraph.
    let text = concat!(
        "1. Item\n",
        "2. second\n",
        "\n",
        "   <!-- tested-example: second -->\n",
        "   ```rust\n",
        "   let value = 1;\n",
        "   ```\n",
    );
    let fences = parse_fences(text).expect("the sibling item continues the list");
    assert_eq!(
        fences.len(),
        1,
        "the marked fence must be recorded, got {fences:?}"
    );
}

#[test]
fn a_spaces_only_marker_pads_like_an_empty_item() {
    let (indent, content) =
        super::super::containers::list_marker(super::super::containers::Line::new("-   "))
            .expect("the marker is recognised");
    assert_eq!(indent, 2, "an empty item reserves one space of padding");
    assert!(
        content.as_str().is_empty(),
        "the item has no content, got {:?}",
        content.as_str()
    );
}

#[test]
fn a_thematic_break_may_separate_its_marks_with_tabs() {
    assert!(
        super::super::blocks::is_thematic_break("*\t*\t*"),
        "tabs may separate the marks of a thematic break"
    );
}

#[test]
fn a_type_seven_tag_with_content_is_paragraph_text() {
    // Only one complete tag alone on its line opens a type 7 block; content
    // after the tag leaves it as paragraph text, so the fence interrupts it.
    let text = concat!(
        "<span>text\n",
        "<!-- tested-example: after -->\n",
        "```rust\n",
        "let value = 1;\n",
        "```\n",
    );
    let fences = parse_fences(text).expect("the span line is paragraph text");
    assert_eq!(
        fences.len(),
        1,
        "the marked fence must be recorded, got {fences:?}"
    );
}

#[test]
fn a_lone_complete_tag_still_opens_a_block() {
    let text = concat!(
        "<em>\n",
        "<!-- tested-example: hidden -->\n",
        "```rust\n",
        "let value = 1;\n",
        "```\n",
    );
    let error = parse_fences(text).expect_err("a marker inside HTML is rejected");
    assert!(
        error.contains("line 2") && error.contains("HTML block"),
        "the marker on line 2 must be rejected as HTML content, got {error:?}"
    );
}

#[test]
fn any_raw_text_terminator_ends_a_raw_text_block() {
    // `CommonMark` type 1 ends at any of the four closing tags.
    let text = concat!(
        "<script>\n",
        "\n",
        "</style>\n",
        "\n",
        "<!-- tested-example: after -->\n",
        "```rust\n",
        "let value = 1;\n",
        "```\n",
    );
    let fences = parse_fences(text).expect("the style tag ends the script block");
    assert_eq!(
        fences.len(),
        1,
        "the marked fence must be recorded, got {fences:?}"
    );
}

#[test]
fn a_marker_with_trailing_prose_is_not_a_marker() {
    let text = concat!(
        "<!-- tested-example: a --> prose\n",
        "```rust\n",
        "let value = 1;\n",
        "```\n",
    );
    let fences = parse_fences(text).expect("the marker is not recognised");
    assert_eq!(
        fences.len(),
        1,
        "the fence is still recorded, got {fences:?}"
    );
    assert!(
        fences.first().is_some_and(|fence| fence.marker.is_none()),
        "the fence must have no marker, got {fences:?}"
    );
}

#[test]
fn an_ordered_marker_without_a_terminator_is_not_a_sibling() {
    // `2.foo` is not a list marker at all, so it neither starts an item nor
    // continues the list; the item stays open and its fence remains visible.
    let text = concat!(
        "<!-- tested-example: control -->\n",
        "```rust\n",
        "let control = 1;\n",
        "```\n",
        "\n",
        "1. Item\n",
        "2.foo\n",
        "\n",
        "   ```rust\n",
        "   let value = 1;\n",
        "   ```\n",
    );
    let error = parse_fences(text).expect_err("the lazy continuation is rejected");
    assert!(
        error.contains("2.foo") && error.contains("continues a list item"),
        "the line must be reported as a lazy list continuation, got {error:?}"
    );
}

#[test]
fn a_hash_without_a_space_is_not_a_heading() {
    // `#not-a-heading` is paragraph text inside the item, so the paragraph is
    // still open and the unindented line below is a lazy continuation. Were it
    // mistaken for a heading, the item would be dropped silently.
    let text = concat!(
        "<!-- tested-example: control -->\n",
        "```rust\n",
        "let control = 1;\n",
        "```\n",
        "\n",
        "- Item\n",
        "  #not-a-heading\n",
        "outside\n",
        "\n",
        "    ```rust\n",
        "    let value = 1;\n",
        "    ```\n",
    );
    let error = parse_fences(text).expect_err("the lazy continuation is rejected");
    assert!(
        error.contains("outside") && error.contains("continues a list item"),
        "the unindented line must be reported as a lazy continuation, got {error:?}"
    );
}
