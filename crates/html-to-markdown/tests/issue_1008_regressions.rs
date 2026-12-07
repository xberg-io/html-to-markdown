// ~keep The inner attribute below is a crate-level Rust attribute, not a shell shebang.
#![allow(missing_docs)]

//! Regression tests for #1008: which empty caret icons become a `>` separator.

use html_to_markdown_rs::convert;

fn markdown(html: &str) -> String {
    convert(html, None).unwrap().content.unwrap_or_default()
}

#[test]
fn empty_icon_with_caret_in_a_longer_class_name_is_dropped() {
    for html in [
        r#"<p><i class="fa fa-caret-down"></i>1.2%</p>"#,
        r#"<p><i class="fa-caret-up"></i>1.2%</p>"#,
        r#"<p><em class="icon-caret"></em>1.2%</p>"#,
    ] {
        assert_eq!(markdown(html), "1.2%\n", "input: {html}");
    }
}

#[test]
fn separator_carets_are_still_rendered_between_text() {
    for html in [
        r#"<p>Menu<i class="caret"></i>Item</p>"#,
        "<p>Menu<i class=\"icon\tcaret\"></i>Item</p>",
        r#"<p>Menu<i class="anticon anticon-caret-right"></i>Item</p>"#,
    ] {
        assert_eq!(markdown(html), "Menu > Item\n", "input: {html}");
    }
}

#[test]
fn separator_caret_at_the_start_of_a_line_does_not_open_a_block_quote() {
    for html in [
        r#"<p><i class="caret"></i>1.2%</p>"#,
        r#"<p><i class="fa fa-caret-right"></i>1.2%</p>"#,
        r#"<p>Intro</p><p><i class="fa fa-caret-right"></i>1.2%</p>"#,
    ] {
        assert!(markdown(html).ends_with("1.2%\n"), "input: {html}");
        assert!(!markdown(html).contains('>'), "input: {html}");
    }
}
