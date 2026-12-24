//! GHSA-cj6q-7rch-8p8w: the passes over finished output neither free code nor switch off.
#![cfg(feature = "testkit")]

use std::time::{Duration, Instant};

use html_to_markdown_rs::{CodeBlockStyle, ConversionOptions, OutputFormat, TierStrategy, convert};

fn djot() -> ConversionOptions {
    ConversionOptions {
        output_format: OutputFormat::Djot,
        extract_metadata: false,
        ..Default::default()
    }
}

/// The HTML a Djot reader makes of `html` converted with `options`.
fn read_back(html: &str, options: &ConversionOptions) -> String {
    let content = convert(html, Some(options.clone()))
        .expect("conversion succeeds")
        .content
        .unwrap_or_default();
    jotdown::html::render_to_string(jotdown::Parser::new(&content))
}

/// Whether the rendered HTML holds a link to a script or an element with a handler.
fn is_live(rendered: &str) -> bool {
    rendered.contains("href=\"javascript:")
        || rendered
            .split('<')
            .skip(1)
            .any(|tag| tag.split('>').next().is_some_and(|tag| tag.contains(" onmouseover=")))
}

#[track_caller]
fn assert_inert(html: &str, options: &ConversionOptions) {
    let rendered = read_back(html, options);
    assert!(!is_live(&rendered), "{html} -> {rendered:?}");
}

#[test]
fn a_line_of_tildes_does_not_switch_the_djot_pass_off() {
    let html = "<sub><sub><sub>a b</sub></sub></sub><p><code>c</code>&lt;javascript:alert(1)&gt;</p>";
    assert_inert(html, &djot());
    assert_inert(
        html,
        &ConversionOptions {
            sub_symbol: "~".to_string(),
            ..djot()
        },
    );
}

#[test]
fn a_backtick_in_a_destination_opens_no_djot_code_span() {
    let handler = "<code>{onmouseover=\"alert(1)\"}</code>";
    for first in [
        "<a href=\"`\">x</a>",
        "<img src=\"`\">",
        "<a href=\"http://a.test/`\">http://a.test/`</a>",
    ] {
        assert_inert(&format!("<p>{first} {handler}</p>"), &djot());
    }
}

#[test]
fn elements_assemble_no_djot_footnote() {
    let code = "<code>]&lt;javascript:alert(1)&gt;</code>";
    for html in [
        format!("<p><a href=\"/x\"><sup>{code}</sup></a></p>"),
        format!("<p>[<sup>{code}</sup></p>"),
    ] {
        assert_inert(&html, &djot());
    }
}

#[test]
fn wrapping_frees_no_djot_code() {
    let options = ConversionOptions {
        wrap: true,
        wrap_width: 20,
        ..djot()
    };
    for html in [
        "<p><code>- \\</code>~&gt;<code>{onmouseover=\"alert(1)\"}</code></p>",
        "<p><code>aaaaaaaaaaaaaaaa \\`` &lt;javascript:alert(1)&gt;</code></p>",
        "<ul><li><code>aaaaaaaaaaaaaaaaaaaa \\`` &lt;javascript:alert(1)&gt;</code></li></ul>",
    ] {
        assert_inert(html, &options);
    }
}

#[test]
fn a_djot_code_block_is_fenced_in_the_indented_style() {
    let options = ConversionOptions {
        code_block_style: CodeBlockStyle::Indented,
        ..djot()
    };
    let content = convert("<pre>&lt;img src=x&gt;</pre>", Some(options))
        .expect("conversion succeeds")
        .content
        .unwrap_or_default();
    assert_eq!(content, "```\n<img src=x>\n```\n");
}

#[test]
fn an_indented_code_block_stays_indented_where_no_list_stands_before_it() {
    let options = ConversionOptions {
        code_block_style: CodeBlockStyle::Indented,
        ..Default::default()
    };
    for html in ["<p>a</p><pre>x</pre>", "<div><pre>x</pre></div><ul><li>b</li></ul>"] {
        let content = convert(html, Some(options.clone()))
            .expect("conversion succeeds")
            .content
            .unwrap_or_default();
        assert!(content.contains("    x\n"), "{html} -> {content:?}");
    }
}

#[test]
fn repairing_fences_changes_no_indented_code() {
    let options = ConversionOptions {
        code_block_style: CodeBlockStyle::Indented,
        ..Default::default()
    };
    let content = convert("<pre>a ```\nb</pre>", Some(options))
        .expect("conversion succeeds")
        .content
        .unwrap_or_default();
    assert_eq!(content, "    a ```\n    b\n");
}

#[test]
fn a_backtick_in_a_destination_is_percent_encoded() {
    let content = convert("<p><a href=\"```\">x</a></p><pre>y</pre>", None)
        .expect("conversion succeeds")
        .content
        .unwrap_or_default();
    assert_eq!(content, "[x](%60%60%60)\n\n```\ny\n```\n");
}

/// The time to convert `depth` nested marking elements around a `pre` of `lines` lines.
fn time_nested(element: &str, depth: usize, lines: usize, tier_strategy: TierStrategy) -> Duration {
    let html = format!(
        "{}<pre>{}</pre>{}",
        format!("<{element}>").repeat(depth),
        "a ``` b\n".repeat(lines),
        format!("</{element}>").repeat(depth)
    );
    let options = ConversionOptions {
        tier_strategy,
        ..Default::default()
    };
    let start = Instant::now();
    convert(&html, Some(options)).expect("conversion succeeds");
    start.elapsed()
}

#[test]
fn nested_marks_around_a_pre_do_not_read_it_once_each() {
    for element in ["b", "summary"] {
        let shallow = time_nested(element, 1, 40_000, TierStrategy::Auto);
        let deep = time_nested(element, 400, 40_000, TierStrategy::Auto);
        assert!(
            deep < shallow * 8 + Duration::from_millis(100),
            "{element}: {shallow:?} -> {deep:?}"
        );
    }
}
