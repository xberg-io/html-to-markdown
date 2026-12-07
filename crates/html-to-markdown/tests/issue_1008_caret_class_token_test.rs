#![allow(missing_docs)]

//! Regression test for issue #1008: any class containing the substring `caret` was rendered
//! as the Bootstrap dropdown marker `" > "`, so icon-font classes such as `fa-caret-down`
//! turned following text into a block quote.

use html_to_markdown_rs::convert;

fn content(html: &str) -> String {
    convert(html, None)
        .expect("conversion succeeds")
        .content
        .unwrap_or_default()
}

#[test]
fn should_not_treat_a_caret_icon_class_as_the_dropdown_marker() {
    let out = content(r#"<p><i class="fa fa-caret-down"></i>1.2%</p>"#);
    assert_eq!(out, "1.2%\n", "actual: {out:?}");
}

#[test]
fn should_keep_the_bootstrap_caret_marker() {
    let out = content(r#"<p><i class="caret"></i>1.2%</p>"#);
    assert_eq!(out, " > 1.2%\n", "actual: {out:?}");
}

#[test]
fn should_match_caret_as_one_token_among_others() {
    let out = content(r#"<p><i class="fa caret"></i>1.2%</p>"#);
    assert_eq!(out, " > 1.2%\n", "actual: {out:?}");
}
