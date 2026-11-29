//! Property tests for the fence scanner's closing, containment, and marker
//! rules.
//!
//! The example tables pin individual layouts; these properties cover the
//! generated space around them, so a rule change that still satisfies every
//! named example but breaks a family of inputs is caught here.

use proptest::prelude::*;

use super::{parse_fences, single_fence};
use crate::guide_tests::parser::lexicon::Delimiter;

proptest! {
    /// A closer closes an opener only on the documented rule.
    #[test]
    fn a_closer_closes_only_on_the_documented_rule(
        character in prop::sample::select(vec!['`', '~']),
        opener_len in 3usize..8,
        closer_len in 3usize..10,
        suffix in "[ \\t]{0,3}|x|```",
    ) {
        let opener = Delimiter { character, length: opener_len };
        let closer = Delimiter { character, length: closer_len };
        let closes = closer_len >= opener_len
            && suffix.chars().all(|c| c == ' ' || c == '\t');
        prop_assert_eq!(
            closer.closes(opener, &suffix),
            closes,
            "character {:?}, run {} against {}, suffix {:?}",
            character, closer_len, opener_len, suffix
        );
    }

    /// A marker-shaped line inside raw HTML is never counted as a fence.
    #[test]
    fn a_fence_inside_html_never_counts(
        // Only blocks whose terminator does not occur in the marker line: a
        // comment or declaration would end on the `-->` it contains.
        opener in prop::sample::select(vec!["<script>", "<![CDATA[", "<?php"]),
        blanks in 0usize..3,
    ) {
        let text = format!(
            "{opener}\n{}<!-- tested-example: hidden -->\n```rust\nlet value = 1;\n```\n",
            "\n".repeat(blanks)
        );
        prop_assert!(
            parse_fences(&text).is_err(),
            "a fence inside {opener} must be rejected"
        );
    }

    /// A block-level tag rejects a fence on the line after it.
    #[test]
    fn a_block_tag_hides_the_following_fence(tag in prop::sample::select(vec!["div", "details"])) {
        let text = format!(
            "<{tag}>\n<!-- tested-example: hidden -->\n```rust\nlet value = 1;\n```\n"
        );
        prop_assert!(
            parse_fences(&text).is_err(),
            "a fence inside <{tag}> must be rejected"
        );
    }

    /// A fence never survives the end of the container that opened it.
    #[test]
    fn a_fence_never_survives_its_container(
        opener in prop::sample::select(vec!["> ", "- "]),
        blanks in 0usize..3,
    ) {
        let text = format!(
            "{opener}```rust\n{opener}let value = 1;\n{}outside\n",
            "\n".repeat(blanks)
        );
        prop_assert!(
            parse_fences(&text).is_err(),
            "the fence opened by {opener:?} must not survive the dedent"
        );
    }

    /// A marker attaches to its fence across any run of blank lines.
    #[test]
    fn a_marker_attaches_across_blank_lines(blanks in 0usize..5) {
        let text = format!(
            "<!-- tested-example: example -->\n{}```rust\nlet value = 1;\n```\n",
            "\n".repeat(blanks)
        );
        let fence = single_fence(&text, "the marked fence");
        prop_assert_eq!(fence.marker, Some("example"), "after {} blanks", blanks);
    }

    /// Prose between a marker and its fence is rejected.
    #[test]
    fn prose_between_marker_and_fence_is_rejected(word in "[a-z]{1,8}") {
        let text = format!(
            "<!-- tested-example: example -->\n{word}\n```rust\nlet value = 1;\n```\n"
        );
        prop_assert!(
            parse_fences(&text).is_err(),
            "prose {word:?} must separate the marker from its fence"
        );
    }
}

#[test]
fn a_crlf_checkout_parses_like_lf() {
    // `\r` is part of the line ending, not content: a marker, a fence, and a
    // body must parse and slice identically when the file uses CRLF.
    let text = "<!-- tested-example: example -->\r\n```rust\r\nlet value = 1;\r\n```\r\n";
    let fence = single_fence(text, "the CRLF fence");

    assert_eq!(
        fence.marker,
        Some("example"),
        "the CRLF marker must be read"
    );
    assert_eq!(
        fence.body, "let value = 1;\r\n",
        "the body must keep the raw bytes after the opener"
    );
}
