//! GHSA-cj6q-7rch-8p8w: only the blocks that the converter wrote are repaired, and every one is.
#![cfg(feature = "testkit")]

use std::time::{Duration, Instant};

use comrak::{Arena, Options, nodes::NodeValue, parse_document};
use html_to_markdown_rs::{
    CodeBlockStyle, ConversionOptions, LinkStyle, OutputFormat, TierStrategy, WhitespaceMode, convert,
};

const PRE: &str = "<pre>&lt;zz onerror=1&gt;</pre>";

fn options(code_block_style: CodeBlockStyle) -> ConversionOptions {
    ConversionOptions {
        code_block_style,
        extract_metadata: false,
        ..Default::default()
    }
}

fn converted(html: &str, options: ConversionOptions) -> String {
    convert(html, Some(options))
        .expect("conversion succeeds")
        .content
        .unwrap_or_default()
}

#[track_caller]
fn assert_code_stays_code(html: &str, options: &ConversionOptions) {
    for tier_strategy in [TierStrategy::Auto, TierStrategy::Tier2] {
        let content = converted(
            html,
            ConversionOptions {
                tier_strategy,
                ..options.clone()
            },
        );
        let arena = Arena::new();
        let live = parse_document(&arena, &content, &Options::default())
            .descendants()
            .any(|node| match &node.data.borrow().value {
                NodeValue::HtmlInline(literal) => literal.contains("<zz"),
                NodeValue::HtmlBlock(block) => block.literal.contains("<zz"),
                _ => false,
            });
        assert!(!live, "{html} -> {content:?}");
    }
}

#[test]
fn inline_content_before_a_block_does_not_disable_its_repair() {
    for first in [
        "<code>C:\\</code> ",
        "<code>&lt;</code>",
        "<a href=\"`\">x</a>",
        "<img src=\"`\">",
    ] {
        assert_code_stays_code(
            &format!("<p>{first}<b>{PRE}</b></p>"),
            &options(CodeBlockStyle::Backticks),
        );
    }
}

#[test]
fn blocks_after_other_blocks_stay_code() {
    let pre = PRE;
    assert_code_stays_code(
        &format!("<option><pre>a</pre></option>&gt;<abbr>{pre}</abbr>"),
        &options(CodeBlockStyle::Backticks),
    );
    for html in [
        format!("<label><pre>a</pre></label>- x{pre}"),
        format!("<ul><li><pre>```</pre></li></ul><p>b</p>{pre}"),
        format!("<li>{pre}</li>{pre}"),
        format!("<ol><li>q<b>{pre}</b></li><li>{pre}</li></ol>"),
        format!("<blockquote><p></p>{pre}</blockquote>"),
        format!("<dl><dt></dt><dd>{pre}</dd></dl>"),
    ] {
        assert_code_stays_code(&html, &options(CodeBlockStyle::Indented));
    }
    assert_code_stays_code(
        &format!("<p><del><del>a</del></del></p><b>{pre}</b>"),
        &options(CodeBlockStyle::Tildes),
    );
    assert_code_stays_code(
        &format!("<p>~<del>a</del></p>{pre}"),
        &options(CodeBlockStyle::Backticks),
    );
}

#[test]
fn long_runs_of_backticks_in_code_take_linear_time() {
    let run = "`".repeat(200_000);
    let html = format!("<pre>{run}x{run}x{run}</pre>");
    let start = Instant::now();
    converted(&html, options(CodeBlockStyle::Backticks));
    assert!(start.elapsed() < Duration::from_secs(2), "{:?}", start.elapsed());
}

#[test]
fn destinations_are_not_edited() {
    let djot = ConversionOptions {
        output_format: OutputFormat::Djot,
        ..options(CodeBlockStyle::Backticks)
    };
    assert_eq!(
        converted("<a href=\"/x[^1]\">t</a><img src=\"/x[^1]\">", djot.clone()),
        "[t](/x[^1])![](/x[^1])\n"
    );
    assert_eq!(
        converted(
            "<a href=\"/x[^1]\">t</a>",
            ConversionOptions {
                link_style: LinkStyle::Reference,
                ..djot
            }
        ),
        "[t][1]\n\n[1]: /x[^1]\n"
    );
    assert_eq!(
        converted(
            "<a href=\"/a~~~\">t</a><pre>x</pre>",
            ConversionOptions {
                link_style: LinkStyle::Reference,
                ..options(CodeBlockStyle::Tildes)
            }
        ),
        "[t][1]\n\n~~~\nx\n~~~\n\n[1]: /a~~~\n"
    );
}

#[test]
fn preserved_html_is_not_edited() {
    let options = ConversionOptions {
        preserve_tags: vec!["div".to_string()],
        ..options(CodeBlockStyle::Backticks)
    };
    assert_eq!(
        converted("<div>a\n```\n~~~\nb</div><pre>x</pre>", options),
        "<div>a\n```\n~~~\nb</div>\n\n```\nx\n```\n"
    );
}

#[test]
fn struck_text_in_struck_text_takes_one_pair_of_marks() {
    assert_eq!(
        converted("<p><del><s>a</s></del></p>", options(CodeBlockStyle::Backticks)),
        "~~a~~\n"
    );
}

#[test]
fn djot_wrap_holds_code_spans_whatever_the_page_holds() {
    let controls = "\u{1}\u{2}\u{3}\u{4}\u{5}\u{6}\u{e}\u{f}\u{e000}\u{e001}";
    let html = format!("<p>{controls}</p><p><code>aaaaaaaaaaaaaaaa \\`` &lt;javascript:alert(1)&gt;</code></p>");
    let content = converted(
        &html,
        ConversionOptions {
            output_format: OutputFormat::Djot,
            wrap: true,
            wrap_width: 20,
            ..options(CodeBlockStyle::Backticks)
        },
    );
    let rendered = jotdown::html::render_to_string(jotdown::Parser::new(&content));
    assert!(!rendered.contains("href=\"javascript:"), "{content:?} -> {rendered:?}");
}

/// A page with a `pre` in every place whose rendered text is collected.
const COLLECTED: &str = "<h1><pre>a</pre></h1><a href=\"/x\"><pre>b</pre></a><table><tr><td><pre>c</pre></td></tr></table>\
    <table><tr><td><ul><li><pre>d</pre></li></ul></td></tr></table><ul><li><b><pre>e</pre></b></li></ul>\
    <blockquote><em><pre>f</pre></em></blockquote><code><pre>g</pre></code><pre><pre>h</pre></pre>\
    <button><pre>i</pre></button><figure><figcaption><pre>j</pre></figcaption></figure>\
    <details><summary><pre>k</pre></summary></details><dl><dt><pre>l</pre></dt><dd><pre>m</pre></dd></dl>";

/// A mark as a page can write one: the number of a conversion is not known to it.
const FORGED: &str = "\u{fdd0}0000000000000000f\u{fdd1}";

fn assert_no_mark(text: &str) {
    let unforged = text
        .replace(FORGED, "")
        .replace("\\u{fdd0}0000000000000000f\\u{fdd1}", "");
    assert!(
        !unforged.contains('\u{fdd0}') && !unforged.contains("\\u{fdd0}"),
        "{text}"
    );
}

#[test]
fn no_result_holds_a_mark() {
    for code_block_style in [
        CodeBlockStyle::Backticks,
        CodeBlockStyle::Indented,
        CodeBlockStyle::Tildes,
    ] {
        for include_document_structure in [false, true] {
            for whitespace_mode in [WhitespaceMode::Normalized, WhitespaceMode::Strict] {
                let options = ConversionOptions {
                    include_document_structure,
                    whitespace_mode,
                    code_block_style,
                    ..Default::default()
                };
                let result = convert(&format!("<p>{FORGED}</p>{COLLECTED}"), Some(options)).expect("conversion");
                assert!(result.content.as_deref().unwrap_or_default().contains(FORGED));
                assert_no_mark(&format!("{result:?}"));
            }
        }
    }
}

#[cfg(feature = "visitor")]
#[test]
fn a_visitor_sees_no_mark() {
    use std::sync::{Arc, Mutex};

    use html_to_markdown_rs::visitor::{HtmlVisitor, NodeContext, VisitResult, VisitorHandle};

    #[derive(Debug, Default)]
    struct Seen(Vec<String>);

    impl Seen {
        fn keep(&mut self, text: &str) -> VisitResult {
            self.0.push(text.to_owned());
            VisitResult::Continue
        }
    }

    impl HtmlVisitor for Seen {
        fn visit_element_end(&mut self, _: &NodeContext<'_>, output: &str) -> VisitResult {
            self.keep(output)
        }
        fn visit_link(&mut self, _: &NodeContext<'_>, _: &str, text: &str, _: Option<&str>) -> VisitResult {
            self.keep(text)
        }
        fn visit_heading(&mut self, _: &NodeContext<'_>, _: u32, text: &str, _: Option<&str>) -> VisitResult {
            self.keep(text)
        }
        fn visit_list_item(&mut self, _: &NodeContext<'_>, _: bool, _: &str, text: &str) -> VisitResult {
            self.keep(text)
        }
        fn visit_list_end(&mut self, _: &NodeContext<'_>, _: bool, output: &str) -> VisitResult {
            self.keep(output)
        }
        fn visit_blockquote(&mut self, _: &NodeContext<'_>, content: &str, _: usize) -> VisitResult {
            self.keep(content)
        }
        fn visit_table_end(&mut self, _: &NodeContext<'_>, output: &str) -> VisitResult {
            self.keep(output)
        }
        fn visit_emphasis(&mut self, _: &NodeContext<'_>, text: &str) -> VisitResult {
            self.keep(text)
        }
        fn visit_strong(&mut self, _: &NodeContext<'_>, text: &str) -> VisitResult {
            self.keep(text)
        }
    }

    let seen = Arc::new(Mutex::new(Seen::default()));
    let visitor: VisitorHandle = seen.clone();
    let options = ConversionOptions {
        visitor: Some(visitor),
        ..Default::default()
    };
    let result = convert(COLLECTED, Some(options)).expect("conversion");
    assert_no_mark(&format!("{result:?}"));
    let seen = std::mem::take(&mut seen.lock().expect("visitor").0);
    assert!(seen.iter().any(|text| text.contains("```")), "{seen:?}");
    assert_no_mark(&format!("{seen:?}"));
}
