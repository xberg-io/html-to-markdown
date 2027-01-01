//! Block quotes and list items add a marker or an indent to each line of their content, so the
//! output grows with the nesting depth times the number of lines. Past 64 levels of quotes and list
//! items together, a further quote, list or item is converted as a plain block.

use html_to_markdown_rs::{ConversionOptions, ConversionResult, TierStrategy, WarningKind, convert};

const LIMIT: usize = 64;

fn nested(open: &str, close: &str, depth: usize, content: &str) -> String {
    format!("{}{content}{}", open.repeat(depth), close.repeat(depth))
}

fn convert_with(html: &str, tier_strategy: TierStrategy) -> ConversionResult {
    let options = ConversionOptions {
        tier_strategy,
        ..ConversionOptions::default()
    };
    convert(html, Some(options)).expect("conversion succeeds")
}

fn markdown(result: &ConversionResult) -> &str {
    result.content.as_deref().unwrap_or_default()
}

fn has_depth_warning(result: &ConversionResult) -> bool {
    result
        .warnings
        .iter()
        .any(|warning| warning.kind == WarningKind::DepthLimitExceeded)
}

#[test]
fn should_keep_every_quote_marker_up_to_the_limit() {
    let html = nested("<blockquote>", "</blockquote>", LIMIT, "text");

    for strategy in [TierStrategy::Auto, TierStrategy::Tier2] {
        let result = convert_with(&html, strategy);

        assert_eq!(markdown(&result), format!("{}text\n", "> ".repeat(LIMIT)));
        assert!(!has_depth_warning(&result));
    }
}

#[test]
fn should_stop_adding_quote_markers_past_the_limit() {
    let content = r#"a<br><a href="https://example.com/">link</a>"#;
    let html = nested("<blockquote>", "</blockquote>", 1000, content);

    for strategy in [TierStrategy::Auto, TierStrategy::Tier2] {
        let result = convert_with(&html, strategy);

        let prefix = "> ".repeat(LIMIT);
        assert_eq!(
            markdown(&result),
            format!("{prefix}a  \n{prefix}[link](https://example.com/)\n")
        );
        assert!(has_depth_warning(&result));
    }
}

#[test]
fn should_stop_indenting_list_items_past_the_limit() {
    let html = nested(
        "<ul><li>",
        "</li></ul>",
        300,
        r#"<a href="https://example.com/">link</a>"#,
    );

    for strategy in [TierStrategy::Auto, TierStrategy::Tier2] {
        let result = convert_with(&html, strategy);

        let longest = markdown(&result).lines().map(str::len).max().unwrap_or(0);
        assert!(longest <= 4 * LIMIT + 32, "a line of {longest} bytes");
        assert!(markdown(&result).contains("[link](https://example.com/)"));
        assert!(has_depth_warning(&result));
    }
}

#[test]
fn should_bound_the_output_of_preformatted_lines_in_deep_containers() {
    let content = format!("<pre>{}y</pre>", "x\n".repeat(500));
    for (open, close) in [
        ("<blockquote>", "</blockquote>"),
        ("<ul><li>", "</li></ul>"),
        ("<ol><li>", "</li></ol>"),
        ("<blockquote><ul><li>", "</li></ul></blockquote>"),
    ] {
        let html = nested(open, close, 300, &content);

        let result = convert_with(&html, TierStrategy::Auto);

        let longest = markdown(&result).lines().map(str::len).max().unwrap_or(0);
        assert!(longest <= 4 * LIMIT + 32, "{open}: a line of {longest} bytes");
        assert!(markdown(&result).lines().count() >= 500, "{open}: the code is kept");
    }
}

#[test]
fn should_keep_text_of_sibling_blocks_past_the_limit_apart() {
    let content = "one<blockquote>two</blockquote>three<ul><li>four</li><li>five</li></ul>six";
    let html = nested("<blockquote>", "</blockquote>", LIMIT, content);

    let result = convert_with(&html, TierStrategy::Auto);

    let words: Vec<&str> = markdown(&result)
        .split_whitespace()
        .filter(|word| *word != ">")
        .collect();
    assert_eq!(words, ["one", "two", "three", "four", "five", "six"]);
}

#[test]
fn should_keep_the_text_of_nested_containers_a_bounded_number_of_times_in_the_structure() {
    let words = |html: String| {
        let options = ConversionOptions {
            include_document_structure: true,
            ..Default::default()
        };
        let result = convert(&html, Some(options)).expect("conversion succeeds");
        let structure = format!("{:?}{:?}", result.document, result.metadata);
        structure.matches("needle").count()
    };

    let heading = words(format!(
        "{}needle{}",
        "<h1><div>".repeat(200),
        "</div></h1>".repeat(200)
    ));
    let pre = words(format!("{}needle{}", "<pre>".repeat(200), "</pre>".repeat(200)));

    assert!((1..=32).contains(&heading), "headings hold the text {heading} times");
    assert!((1..=4).contains(&pre), "code blocks hold the text {pre} times");
}

#[test]
fn should_annotate_a_bounded_number_of_nested_elements() {
    let html = format!("{}<p>text</p>{}", "<em><div>".repeat(200), "</div></em>".repeat(200));
    let options = ConversionOptions {
        include_document_structure: true,
        ..Default::default()
    };

    let result = convert(&html, Some(options)).expect("conversion succeeds");

    let document = format!("{:?}", result.document);
    let annotations = document.matches("Italic").count();
    assert!((1..=64).contains(&annotations), "{annotations} annotations");
}
