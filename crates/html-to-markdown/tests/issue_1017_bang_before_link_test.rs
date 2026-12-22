#![allow(missing_docs)]

//! Regression test for issue #1017: a literal `!` right before an `<a>` element fused with the
//! generated `[label](href)` into image syntax, even with `escape_misc` enabled.

use html_to_markdown_rs::{ConversionOptions, LinkStyle, convert};

fn content_with(html: &str, options: ConversionOptions) -> String {
    convert(html, Some(options))
        .expect("conversion succeeds")
        .content
        .unwrap_or_default()
}

fn escaped(html: &str) -> String {
    content_with(
        html,
        ConversionOptions {
            escape_misc: true,
            ..ConversionOptions::default()
        },
    )
}

#[test]
fn should_escape_a_bang_before_a_link() {
    for html in [
        r#"<p>!<a href="https://example.com/x.png">alt</a></p>"#,
        r#"<p><span>!</span><a href="https://example.com/x.png">alt</a></p>"#,
    ] {
        assert_eq!(escaped(html), "\\![alt](https://example.com/x.png)\n", "input: {html}");
    }
}

#[test]
fn should_escape_a_bang_before_a_link_in_a_table_cell() {
    let out = escaped(r#"<table><tr><td>!<a href="https://example.com/x.png">alt</a></td></tr></table>"#);
    assert!(out.contains("| \\![alt](https://example.com/x.png)"), "actual: {out:?}");
}

#[test]
fn should_escape_a_bang_before_a_reference_link() {
    let out = content_with(
        r#"<p>!<a href="https://example.com/x.png">alt</a></p>"#,
        ConversionOptions {
            escape_misc: true,
            link_style: LinkStyle::Reference,
            ..ConversionOptions::default()
        },
    );
    assert!(out.starts_with("\\![alt][1]\n"), "actual: {out:?}");
}

#[test]
fn should_not_double_escape_the_bang() {
    let out = content_with(
        r#"<p>!<a href="https://example.com/x.png">alt</a></p>"#,
        ConversionOptions {
            escape_misc: true,
            escape_ascii: true,
            ..ConversionOptions::default()
        },
    );
    assert!(out.starts_with("\\!["), "actual: {out:?}");
}

#[test]
fn should_escape_a_bang_that_follows_a_literal_backslash() {
    let out = escaped(r#"<p>\!<a href="https://example.com/x.png">alt</a></p>"#);
    assert_eq!(out, "\\\\\\![alt](https://example.com/x.png)\n", "actual: {out:?}");
}

#[test]
fn should_keep_the_bang_unescaped_without_escape_misc() {
    let out = content_with(
        r#"<p>!<a href="https://example.com/x.png">alt</a></p>"#,
        ConversionOptions {
            escape_misc: false,
            ..ConversionOptions::default()
        },
    );
    assert_eq!(out, "![alt](https://example.com/x.png)\n", "actual: {out:?}");
}
