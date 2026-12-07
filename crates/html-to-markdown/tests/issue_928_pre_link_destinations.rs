#![allow(missing_docs)]

use html_to_markdown_rs::{ConversionOptions, TierStrategy, convert};

#[test]
fn should_write_the_text_of_a_link_inside_a_preformatted_block() {
    // ~keep Issue #1009 supersedes #928: Markdown cannot hold a link inside a code block, so
    // ~keep only the text of the link is code.
    let html = "<pre><a href=\"https://example.com/action\">Open</a></pre>";
    for tier_strategy in [TierStrategy::Auto, TierStrategy::Tier2] {
        let actual = convert(
            html,
            Some(ConversionOptions {
                tier_strategy,
                ..ConversionOptions::default()
            }),
        )
        .expect("preformatted conversion should succeed")
        .content
        .unwrap_or_default();
        assert_eq!(actual, "```\nOpen\n```\n");
    }
}

#[test]
fn should_omit_empty_local_anchors_inside_preformatted_blocks() {
    for (html, expected) in [
        ("<pre><a href=\"#L1\" id=\"L1\"></a>print</pre>", "```\nprint\n```\n"),
        ("<pre><a href=\"#L1\" id=\"L1\"> </a>print</pre>", "```\n print\n```\n"),
    ] {
        let actual = convert(html, None)
            .expect("preformatted conversion should succeed")
            .content
            .unwrap_or_default();
        assert_eq!(actual, expected);
    }
}

#[test]
fn should_keep_empty_preformatted_link_labels_as_text() {
    for (body, expected) in [
        ("<a href=/x></a>", "```\na  b\n```\n"),
        ("<a href=/x> </a>", "```\na   b\n```\n"),
        ("<a href=/x><video src=/media></video></a>", "```\na  b\n```\n"),
        ("<a href=/x><img src=/image></a>", "```\na  b\n```\n"),
    ] {
        let actual = convert(&format!("<pre>a {body} b</pre>"), None)
            .expect("preformatted conversion should succeed")
            .content
            .unwrap_or_default();
        assert_eq!(actual, expected);
    }
}
