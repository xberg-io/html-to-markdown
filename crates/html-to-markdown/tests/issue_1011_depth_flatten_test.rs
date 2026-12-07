#![allow(missing_docs)]

//! Regression tests for issue #1011: the text below `max_depth` is flattened into the output
//! instead of being dropped.

use html_to_markdown_rs::{ConversionOptions, OutputFormat, WarningKind, convert};

const DEPTH_WARNING: &str =
    "DOM traversal reached the effective depth limit of 1024; the structure below it was flattened.";

fn nested_divs(depth: usize, inner: &str) -> String {
    format!(
        "<html><body>{}{inner}{}</body></html>",
        "<div>".repeat(depth),
        "</div>".repeat(depth)
    )
}

#[test]
fn should_flatten_the_text_below_the_default_depth_limit() {
    let html = nested_divs(2000, "deep text<p>after</p>");

    let result = convert(&html, None).expect("conversion succeeds");

    assert_eq!(result.content.as_deref(), Some("deep text\n\nafter\n"));
    assert_eq!(result.warnings.len(), 1);
    assert_eq!(result.warnings[0].kind, WarningKind::DepthLimitExceeded);
    assert_eq!(result.warnings[0].message, DEPTH_WARNING);
}

#[test]
fn should_flatten_a_hundred_thousand_nested_elements_without_a_trailing_block() {
    let html = nested_divs(100_000, "deep text");

    let result = convert(&html, None).expect("conversion succeeds");

    assert_eq!(result.content.as_deref(), Some("deep text\n"));
    assert_eq!(result.warnings.len(), 1);
    assert_eq!(result.warnings[0].kind, WarningKind::DepthLimitExceeded);
    assert_eq!(result.warnings[0].message, DEPTH_WARNING);
}

#[test]
fn should_flatten_blocks_and_join_inline_content_at_an_explicit_low_limit() {
    let html = "<html><body><div><div><div><div><div><span>one</span> two<p>three</p><p>four</p></div></div></div></div></div></body></html>";

    let result = convert(
        html,
        Some(ConversionOptions {
            max_depth: Some(4),
            ..Default::default()
        }),
    )
    .expect("conversion succeeds");

    assert_eq!(result.content.as_deref(), Some("one two\n\nthree\n\nfour\n"));
    assert_eq!(result.warnings[0].kind, WarningKind::DepthLimitExceeded);
}

#[test]
fn should_flatten_the_text_of_a_plain_conversion_too() {
    let html = nested_divs(2000, "deep text<p>after</p>");

    let result = convert(
        &html,
        Some(ConversionOptions {
            output_format: OutputFormat::Plain,
            ..Default::default()
        }),
    )
    .expect("conversion succeeds");

    assert_eq!(result.content.as_deref(), Some("deep text\n\nafter\n"));
    assert_eq!(result.warnings[0].kind, WarningKind::DepthLimitExceeded);
}
