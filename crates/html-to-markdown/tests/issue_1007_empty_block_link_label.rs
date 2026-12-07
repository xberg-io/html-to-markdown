//! Issue #1007: a link whose content is an empty block keeps one paragraph, with no stray
//! bracket text.

#![allow(missing_docs)]

use html_to_markdown_rs::convert;

#[test]
fn should_trim_line_breaks_from_a_label_that_holds_only_an_empty_block() {
    let html = "<div><a href=\"/x\">\n    <span><div></div>\n    </span>\n\n    </a></div>";

    let markdown = convert(html, None)
        .expect("conversion should succeed")
        .content
        .unwrap_or_default();

    assert_eq!(markdown, "[](/x)\n");
}
