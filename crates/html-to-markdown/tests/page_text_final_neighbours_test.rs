//! GHSA-cj6q-7rch-8p8w: page text stays text whatever is trimmed or joined around it.
#![cfg(feature = "testkit")]

use comrak::{Arena, Options, nodes::NodeValue, parse_document};
use html_to_markdown_rs::{ConversionOptions, NewlineStyle, OutputFormat, TierStrategy, WhitespaceMode, convert};

const ELEMENTS: &str = "a abbr acronym address article aside audio b bdi bdo big blockquote button \
    caption center cite code data dd del details dfn div dl dt em figcaption figure font footer form h1 \
    h2 header i ins kbd label legend li main mark math nav q rb rp rt rtc ruby s samp small span strike \
    strong sub summary sup svg td th time tt u ul var video pre p output object picture custom-element";

const WHITE_SPACE: &[&str] = &[" ", "\n", "\t", "  ", " \n ", "\u{a0}", "\u{2003}", "<br>", "\n\n\n"];

/// The text before the end of an element, and what follows the element.
const SPLITS: &[(&str, &str)] = &[
    ("&lt;", "img src=x onerror=alert(1)&gt;"),
    ("&lt;!", "</p><p>x&gt; &lt;img src=x onerror=alert(1)&gt;"),
    ("&lt;javascript:alert(1)", "&gt;"),
    ("\\", "&lt;javascript:alert(1)&gt;"),
    ("`&lt", "javascript:alert(1)`&gt;"),
    ("[a]", "(javascript:x)"),
];

fn render(html: &str, output_format: OutputFormat, whitespace_mode: WhitespaceMode) -> Vec<String> {
    let mut outputs = Vec::new();
    for tier_strategy in [TierStrategy::Auto, TierStrategy::Tier2, TierStrategy::Tier1] {
        let options = ConversionOptions {
            output_format,
            whitespace_mode,
            tier_strategy,
            ..Default::default()
        };
        if let Ok(result) = convert(html, Some(options)) {
            outputs.push(result.content.unwrap_or_default());
        }
    }
    assert!(!outputs.is_empty(), "{html} did not convert");
    outputs
}

fn markdown_leak(content: &str) -> bool {
    let arena = Arena::new();
    let mut options = Options::default();
    options.extension.autolink = false;
    parse_document(&arena, content, &options)
        .descendants()
        .any(|node| match &node.data.borrow().value {
            NodeValue::HtmlInline(_) | NodeValue::HtmlBlock(_) => true,
            NodeValue::Link(link) | NodeValue::Image(link) => link.url.starts_with("javascript:"),
            _ => false,
        })
}

fn assert_no_markdown_leak(html: &str) {
    for whitespace_mode in [WhitespaceMode::Normalized, WhitespaceMode::Strict] {
        for content in render(html, OutputFormat::Markdown, whitespace_mode) {
            assert!(!markdown_leak(&content), "{html:?} -> {content:?}");
        }
    }
}

fn assert_output(html: &str, output_format: OutputFormat, expected: &str) {
    for content in render(html, output_format, WhitespaceMode::Normalized) {
        assert_eq!(content, expected, "{html}");
    }
}

#[test]
fn trimmed_white_space_joins_no_page_text_into_markup() {
    let mut runs = 0;
    for element in ELEMENTS.split_whitespace() {
        for space in WHITE_SPACE {
            for (head, tail) in SPLITS {
                assert_no_markdown_leak(&format!("<p><{element}>{head}{space}</{element}>{tail}</p>"));
                assert_no_markdown_leak(&format!("<p>{head}<{element}>{space}</{element}>{tail}</p>"));
                runs += 2;
            }
        }
    }
    assert!(runs > 7_900, "{runs}");
}

#[test]
fn a_page_angle_bracket_is_escaped_wherever_it_stands() {
    for format in [OutputFormat::Markdown, OutputFormat::Djot] {
        assert_output("<p><ruby>&lt; </ruby>img&gt;</p>", format, "\\<img>\n");
        assert_output("<p>1 &lt; 2</p>", format, "1 \\< 2\n");
        assert_output("<p><rp>\\ </rp>&lt;img&gt;</p>", format, "\\\\\\<img>\n");
    }
}

#[test]
fn a_djot_attribute_set_after_a_code_span_stays_text() {
    assert_output(
        "<p><code>g</code>{onmouseover=\"alert(1)\"}</p>",
        OutputFormat::Djot,
        "`g`{}\\{onmouseover=\"alert(1)\"\\}\n",
    );
    assert_output(
        "<p>`g`{onmouseover=alert}</p>",
        OutputFormat::Djot,
        "\\`g\\`\\{onmouseover=alert\\}\n",
    );
}

#[test]
fn a_page_backtick_opens_no_code_span() {
    for html in [
        "<p><rp>`&lt </rp>javascript:alert(1)`&gt;</p>",
        "<p>`<kbd>\\</kbd><code>`{=html}</code></p>",
        "<p>`<kbd>\\</kbd><code>`&lt;img src=x onerror=alert(1)&gt;</code></p>",
    ] {
        assert_no_markdown_leak(html);
        for content in render(html, OutputFormat::Djot, WhitespaceMode::Normalized) {
            assert!(content.starts_with("\\`"), "{html} -> {content:?}");
        }
    }
}

#[test]
fn two_code_spans_stay_two_runs_of_backticks() {
    let code = "<code>`&lt;img src=x onerror=alert(1)&gt;</code>";
    let wide = format!("<ruby>{}</ruby>", " ".repeat(100));
    for html in [
        format!("<p><code>\\</code>{code}</p>"),
        format!("<p><code>\\</code><ruby> </ruby>{code}</p>"),
        format!("<p><code>\\</code>{wide}{code}</p>"),
        format!("<p><kbd>\\</kbd>{code}</p>"),
        format!("<p><b><code>\\</code></b><b>{code}</b></p>"),
    ] {
        assert_no_markdown_leak(&html);
    }
}

#[test]
fn a_mark_around_a_pre_leaves_its_fence_whole() {
    let pre = "<pre>&lt;img src=x onerror=alert(1)&gt;</pre>";
    for element in ELEMENTS.split_whitespace().filter(|element| *element != "pre") {
        for html in [
            format!("<p><{element}>{pre}</{element}></p>"),
            format!("<{element}><div>{pre}</div></{element}>"),
            format!("<ul><li><{element}>t{pre}t</{element}></li></ul>"),
        ] {
            assert_no_markdown_leak(&html);
        }
    }
    assert_no_markdown_leak(&format!(
        "<table><tr><td><b><caption><div>{pre}</div></caption></b></td></tr></table>"
    ));
    assert_no_markdown_leak(&format!("<b><a><ul><li>{pre}</li></ul></a></b>"));
    assert_output(
        "<p><b><pre>x</pre></b></p>",
        OutputFormat::Markdown,
        "**\n```\nx\n```\n**\n",
    );
}

#[test]
fn djot_front_matter_holds_no_markup() {
    let options = ConversionOptions {
        output_format: OutputFormat::Djot,
        extract_metadata: true,
        ..Default::default()
    };
    for html in [
        "<title>x{onmouseover=\"alert(1)\"}</title><p>v</p>",
        "<meta name=\"description\" content=\"[^`]{=html}&lt;javascript:x&gt;\"><p>v</p>",
        "<meta name=\"a{.b}\" content=\"v\"><p>v</p>",
    ] {
        let content = convert(html, Some(options.clone()))
            .unwrap()
            .content
            .unwrap_or_default();
        assert!(content.starts_with("---\n"), "{html} -> {content:?}");
        assert!(!content.contains(['{', '[', '`', '<']), "{html} -> {content:?}");
    }
}

#[test]
fn a_djot_footnote_does_not_start_in_page_text() {
    assert_output(
        "<p>[^<code>]&lt;javascript:alert(1)&gt;</code></p>",
        OutputFormat::Djot,
        "\\[^`]<javascript:alert(1)>`\n",
    );
}

#[test]
fn a_trimmed_hard_break_leaves_no_backslash_before_page_text() {
    for element in ["audio", "video"] {
        for inner in ["<br>", "a<br>", "\\<br>", "<span><br></span>"] {
            let html = format!("<p><{element}>{inner}</{element}>&lt;img src=x onerror=alert(1)&gt;</p>");
            assert_no_markdown_leak(&html);
            for newline_style in [NewlineStyle::Spaces, NewlineStyle::Backslash] {
                let options = ConversionOptions {
                    newline_style,
                    ..Default::default()
                };
                let content = convert(&html, Some(options)).unwrap().content.unwrap_or_default();
                assert!(!markdown_leak(&content), "{html} -> {content:?}");
            }
        }
    }
}
