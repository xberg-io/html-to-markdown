//! Page text must not open a block where the converter writes it at the start of a line.
#![allow(clippy::unwrap_used)]

use comrak::nodes::NodeValue;
use html_to_markdown_rs::{ConversionOptions, OutputFormat, TierStrategy, convert};

const MARKERS: [&str; 34] = [
    "#", "##", ">", "-", "+", "*", "- [ ]", "1.", "1)", "(1)", "a.", "a)", "(a)", "A.", "(A)", "i.", "iv)", "(x)",
    "I.", "(XI)", ":", ":::", "::::", "---", "***", "* * *", "- - -", "___", "~~~", "```", "|", "^", "{.c}", "[a]:",
];

const CONTAINERS: [&str; 13] = [
    "<p>{}</p>",
    "{}",
    "<div>{}</div>",
    r#"<div class="box">{}</div>"#,
    "<blockquote><p>{}</p></blockquote>",
    "<ul><li>{}</li></ul>",
    "<ul><li><p>x</p><p>{}</p></li></ul>",
    "<ol><li>{}</li></ol>",
    "<dl><dt>t</dt><dd>{}</dd></dl>",
    "<figure><figcaption>{}</figcaption></figure>",
    "<details><summary>{}</summary><p>b</p></details>",
    "<p>x</p><section>{}</section>",
    "<table><tr><th>h</th></tr></table><p>{}</p>",
];

/// The inline shapes of one marker followed by a word, each with the shape of the word alone.
fn shapes(marker: &str) -> Vec<(String, &'static str)> {
    let escaped = marker.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let (head, rest) = marker.split_at(1);
    let head = head.replace('>', "&gt;");
    let rest = rest.replace('>', "&gt;");
    vec![
        (format!("{escaped} w"), "Z"),
        (escaped.clone(), "Z"),
        (format!(" &#32;{escaped} w"), "Z"),
        (format!("<span>{escaped}</span> w"), "Z"),
        (format!("<span>{head}</span>{rest} w"), "Z"),
        (format!("<span></span>{escaped} w"), "Z"),
        (format!("{head}<!--c-->{rest} w"), "Z"),
        (format!("<br>{escaped} w"), "<br>Z"),
        (format!("first<br>{escaped} w"), "first<br>Z"),
        (format!("first\n{escaped} w"), "first\nZ"),
    ]
}

fn render(html: &str, format: OutputFormat, tier_strategy: TierStrategy, wrap: bool) -> String {
    let options = ConversionOptions {
        output_format: format,
        tier_strategy,
        wrap,
        wrap_width: 1,
        ..Default::default()
    };
    convert(html, Some(options)).unwrap().content.unwrap_or_default()
}

fn djot_blocks(djot: &str) -> Vec<&'static str> {
    use jotdown::{Container, Event};
    jotdown::Parser::new(djot)
        .filter_map(|event| match event {
            Event::Start(container, _) => match container {
                Container::Heading { .. } => Some("heading"),
                Container::Blockquote => Some("quote"),
                Container::List { .. } => Some("list"),
                Container::ListItem | Container::TaskListItem { .. } => Some("item"),
                Container::DescriptionList => Some("definitions"),
                Container::Div { .. } => Some("div"),
                Container::CodeBlock { .. } | Container::RawBlock { .. } => Some("code"),
                Container::Table => Some("table"),
                Container::Footnote { .. } => Some("footnote"),
                Container::Paragraph => Some("paragraph"),
                _ => None,
            },
            Event::ThematicBreak(_) => Some("break"),
            _ => None,
        })
        .collect()
}

fn markdown_blocks(markdown: &str) -> Vec<&'static str> {
    let arena = comrak::Arena::new();
    let mut options = comrak::Options::default();
    options.extension.table = true;
    comrak::parse_document(&arena, markdown, &options)
        .descendants()
        .filter_map(|node| match &node.data.borrow().value {
            NodeValue::Heading(_) => Some("heading"),
            NodeValue::BlockQuote => Some("quote"),
            NodeValue::List(_) => Some("list"),
            NodeValue::Item(_) => Some("item"),
            NodeValue::CodeBlock(_) => Some("code"),
            NodeValue::Table(_) => Some("table"),
            NodeValue::ThematicBreak(_) => Some("break"),
            NodeValue::Paragraph => Some("paragraph"),
            _ => None,
        })
        .collect()
}

fn structure_failures(format: OutputFormat, wrap: bool) -> (usize, Vec<String>) {
    let blocks = match format {
        OutputFormat::Djot => djot_blocks,
        _ => markdown_blocks,
    };
    let mut cases = 0;
    let mut failures = Vec::new();
    for marker in MARKERS {
        for (shape, neutral) in shapes(marker) {
            for container in CONTAINERS {
                let html = container.replace("{}", &shape);
                let output = render(&html, format, TierStrategy::Auto, wrap);
                let expected = render(&container.replace("{}", neutral), format, TierStrategy::Auto, wrap);
                cases += 1;
                if blocks(&output) != blocks(&expected) {
                    failures.push(format!("{html:?} -> {output:?}, expected the shape of {expected:?}"));
                }
            }
        }
    }
    (cases, failures)
}

#[test]
fn should_add_no_block_structure_to_djot_for_text_that_looks_like_a_marker() {
    for wrap in [false, true] {
        let (cases, failures) = structure_failures(OutputFormat::Djot, wrap);
        assert_eq!(cases, MARKERS.len() * 10 * CONTAINERS.len());
        assert!(
            failures.is_empty(),
            "wrap={wrap}: {} of {cases} failed:\n{}",
            failures.len(),
            failures[..failures.len().min(40)].join("\n")
        );
    }
}

#[test]
fn should_add_no_block_structure_to_markdown_for_text_that_looks_like_a_marker() {
    for wrap in [false, true] {
        let (cases, failures) = structure_failures(OutputFormat::Markdown, wrap);
        assert_eq!(cases, MARKERS.len() * 10 * CONTAINERS.len());
        assert!(
            failures.is_empty(),
            "wrap={wrap}: {} of {cases} failed:\n{}",
            failures.len(),
            failures[..failures.len().min(40)].join("\n")
        );
    }
}

#[test]
fn should_escape_line_start_markers_in_djot_paragraphs() {
    for (html, expected) in [
        ("<p># PWNED</p>", "\\# PWNED\n"),
        ("<p>&gt; quoted</p>", "\\> quoted\n"),
        ("<p>- item</p>", "\\- item\n"),
        ("<p>---</p>", "\\-\\-\\-\n"),
        ("<p>1. item</p>", "1\\. item\n"),
        ("<p>(a) item</p>", "\\(a) item\n"),
        ("<p>::: box</p>", "\\::: box\n"),
        ("<p>hello</p>", "hello\n"),
    ] {
        assert_eq!(
            render(html, OutputFormat::Djot, TierStrategy::Auto, false),
            expected,
            "{html}"
        );
    }
}

#[test]
fn should_leave_real_blocks_and_code_unchanged() {
    let html = "<h1># t</h1><ul><li>a</li></ul><pre><code># not a heading\n- x</code></pre><p><code># y</code></p>\
                <p><strong>1. Intro</strong></p><p><a href=\"/a\">1. Intro</a></p>";
    for (format, strong) in [(OutputFormat::Markdown, "**"), (OutputFormat::Djot, "*")] {
        let output = render(html, format, TierStrategy::Auto, false);
        assert!(output.contains("# # t\n") || output.contains("# \\# t\n"), "{output}");
        assert!(output.contains("- a\n"), "{output}");
        assert!(output.contains("```\n# not a heading\n- x\n```"), "{output}");
        assert!(output.contains("`# y`"), "{output}");
        assert!(output.contains(&format!("{strong}1. Intro{strong}")), "{output}");
        assert!(output.contains("[1. Intro](/a)"), "{output}");
    }
}
