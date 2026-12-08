#![allow(missing_docs)]

//! Regression test for issue #1005: an opening code fence inside a layout-table cell was
//! written at the end of the row's list item line. GFM does not open a fence after text, so
//! the closing fence opened one instead and every following block rendered as code.

use html_to_markdown_rs::convert;

const REPORTED_HTML: &str = r#"<table><tr><td><a href="/a">a</a> <a href="/b">b</a> <a href="/c">c</a><pre><code>code
</code></pre>After</td></tr></table><p>Next paragraph with a <a href="/n">link</a>.</p>"#;

fn content(html: &str) -> String {
    convert(html, None)
        .expect("conversion succeeds")
        .content
        .unwrap_or_default()
}

#[test]
fn should_start_the_opening_fence_on_its_own_indented_line() {
    let out = content(REPORTED_HTML);
    assert_eq!(
        out, "- [a](/a) [b](/b) [c](/c)\n\n  ```\n  code\n  ```\n\n  After\n\nNext paragraph with a [link](/n).\n",
        "actual: {out:?}"
    );
}

#[test]
fn should_keep_the_following_paragraph_outside_the_code_block() {
    let out = content(REPORTED_HTML);
    assert_eq!(out.matches("```").count(), 2, "one fence pair expected: {out:?}");
    for line in out.lines().filter(|line| line.contains("```")) {
        assert_eq!(
            line.trim(),
            "```",
            "a fence after text does not open one and the next fence starts code: {out:?}"
        );
    }
    let after_fence = out.rsplit("```").next().unwrap_or_default();
    assert!(
        after_fence.contains("Next paragraph with a [link](/n).\n"),
        "the paragraph after the table is inside the code block: {out:?}"
    );
}
