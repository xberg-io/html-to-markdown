//! Issue #1009: a link inside a code block writes its text, never Markdown link syntax.

#![allow(missing_docs)]

use html_to_markdown_rs::convert;

#[test]
fn should_write_only_the_link_text_inside_a_code_block() {
    let html = "<pre><a href=\"/pkg#Foo\">Foo</a> := 1\nbar()</pre>";

    let markdown = convert(html, None)
        .expect("conversion should succeed")
        .content
        .unwrap_or_default();

    assert_eq!(markdown, "```\nFoo := 1\nbar()\n```\n");
}
