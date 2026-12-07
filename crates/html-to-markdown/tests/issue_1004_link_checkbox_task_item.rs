//! Issue #1004: a link that holds the checkbox of a task item keeps its destination.

#![allow(missing_docs)]

use html_to_markdown_rs::convert;

#[test]
fn should_keep_a_link_that_holds_the_checkbox_of_a_task_item() {
    let html = "<ul><li><a href=\"/search?filter=free-shipping\"><div><input type=\"checkbox\"><label><span>Free shipping</span></label></div></a></li></ul>";

    let markdown = convert(html, None)
        .expect("conversion should succeed")
        .content
        .unwrap_or_default();

    assert_eq!(markdown, "- [ ] [Free shipping](/search?filter=free-shipping)\n");
}
