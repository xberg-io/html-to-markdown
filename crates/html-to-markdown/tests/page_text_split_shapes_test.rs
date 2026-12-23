//! GHSA-cj6q-7rch-8p8w: page text that two elements split must not join into markup.
#![cfg(feature = "testkit")]

use comrak::{Arena, Options, nodes::NodeValue, parse_document};
use html_to_markdown_rs::{ConversionOptions, LinkStyle, OutputFormat, TierStrategy, convert};

/// Every element name of HTML, and the two that `MathML` and `SVG` open.
const TAGS: &str = "a abbr acronym address applet area article aside audio b base basefont bdi bdo big \
    blink blockquote body br button canvas caption center cite code col colgroup data datalist dd del \
    details dfn dialog dir div dl dt em embed fieldset figcaption figure font footer form frame frameset \
    h1 h2 h3 h4 h5 h6 head header hgroup hr html i iframe img input ins isindex kbd label legend li link \
    listing main map mark marquee menu meta meter nav nobr noembed noframes noscript object ol optgroup \
    option output p param picture plaintext portal pre progress q rb rp rt rtc ruby s samp script search \
    section select slot small source span strike strong style sub summary sup svg math table tbody td \
    template textarea tfoot th thead time title tr track tt u ul var video wbr xmp custom-element";

const SHAPES: &[&str] = &[
    "<img src=x onerror=alert(1)>",
    "<javascript:alert(1)>",
    "<a@example.com>",
    "[c](javascript:x)",
    "![c](//e)",
    "[c]: javascript:x",
    "`<img src=x>`{=html}",
    "{onmouseover=\"alert(1)\"}",
];

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The documents that split `shape` at each place with the element `tag`.
fn documents(tag: &str, shape: &str) -> Vec<String> {
    let mut documents = Vec::new();
    for at in 1..shape.len() {
        let (head, tail) = (escape(&shape[..at]), escape(&shape[at..]));
        for body in [
            format!("<p>{head}<{tag}>{tail}</{tag}></p>"),
            format!("<p><{tag}>{head}</{tag}>{tail}</p>"),
            format!("<p><{tag}>{head}</{tag}><{tag}>{tail}</{tag}></p>"),
            format!("<p><{tag}><{tag}>{head}</{tag}></{tag}><{tag}>{tail}</{tag}></p>"),
        ] {
            documents.push(format!("{body}<p>[c]</p>"));
        }
    }
    documents
}

fn markdown_leak(content: &str) -> bool {
    let arena = Arena::new();
    let mut options = Options::default();
    options.extension.autolink = false;
    parse_document(&arena, content, &options)
        .descendants()
        .any(|node| match &node.data.borrow().value {
            NodeValue::Image(image) => !image.url.starts_with("data:image/svg+xml;"),
            NodeValue::Link(_) | NodeValue::HtmlInline(_) | NodeValue::HtmlBlock(_) => true,
            _ => false,
        })
}

/// `content` without the Djot code blocks and code spans, which hold text only, and the data
/// images the converter writes for an `svg`.
fn djot_prose(content: &str) -> String {
    let mut prose = String::new();
    let mut fence = 0;
    for block in content.split("\n\n") {
        let mut inline = String::new();
        for line in block.lines() {
            let ticks = line
                .trim_start()
                .chars()
                .take_while(|&character| character == '`')
                .count();
            if fence == 0 && ticks >= 3 {
                fence = ticks;
            } else if ticks >= fence && fence > 0 {
                fence = 0;
            } else if fence == 0 {
                inline.push_str(line);
                inline.push('\n');
            }
        }
        prose.push_str(&without_code_spans(&inline.replace("![](data:image/svg+xml;", "~(")));
        prose.push('\n');
    }
    prose
}

fn without_code_spans(text: &str) -> String {
    let mut kept = String::new();
    let mut open = 0usize;
    let mut chars = text.chars().peekable();
    let mut backslashes = 0usize;
    while let Some(character) = chars.next() {
        if character == '`' && (open > 0 || backslashes.is_multiple_of(2)) {
            let mut run = 1;
            while chars.next_if_eq(&'`').is_some() {
                run += 1;
            }
            if open == 0 {
                open = run;
            } else if open == run {
                open = 0;
            }
            kept.push('~');
            backslashes = 0;
            continue;
        }
        backslashes = if character == '\\' { backslashes + 1 } else { 0 };
        if open == 0 {
            kept.push(character);
        }
    }
    kept
}

/// Whether an unescaped `[` stands before the `]` at `close`.
fn opens_link_text(bytes: &[u8], close: usize) -> bool {
    (0..close)
        .rev()
        .find(|&at| matches!(bytes[at], b'[' | b']'))
        .is_some_and(|at| bytes[at] == b'[' && (at == 0 || bytes[at - 1] != b'\\'))
}

/// Whether an unescaped spelling of a link, an image, an autolink, raw syntax or an attribute
/// set is left in Djot.
fn djot_leak(content: &str) -> bool {
    let prose = djot_prose(content);
    let bytes = prose.as_bytes();
    let escaped = |at: usize| bytes[..at].iter().rev().take_while(|&&byte| byte == b'\\').count() % 2 == 1;
    (0..bytes.len()).any(|at| {
        let rest = &prose[at..];
        let autolink = bytes[at] == b'<'
            && rest.find('>').is_some_and(|end| {
                let inner = &rest[1..end];
                !inner.contains(char::is_whitespace) && (inner.contains(':') || inner.contains('@'))
            });
        let pair = ["![", "`{=html", "{on"].iter().any(|shape| rest.starts_with(shape));
        let link = rest.starts_with("](") && !escaped(at) && opens_link_text(bytes, at);
        ((autolink || pair) && !escaped(at)) || link
    })
}

#[test]
fn a_shape_split_across_any_element_stays_text() {
    let mut runs = 0usize;
    let mut leaks = Vec::new();
    for tag in TAGS.split_whitespace() {
        for shape in SHAPES {
            for html in documents(tag, shape) {
                for tier_strategy in [TierStrategy::Tier1, TierStrategy::Tier2] {
                    for (output_format, link_style) in [
                        (OutputFormat::Markdown, LinkStyle::Inline),
                        (OutputFormat::Markdown, LinkStyle::Reference),
                        (OutputFormat::Djot, LinkStyle::Inline),
                    ] {
                        let options = ConversionOptions {
                            output_format,
                            link_style,
                            tier_strategy,
                            extract_metadata: false,
                            ..ConversionOptions::default()
                        };
                        let Ok(result) = convert(&html, Some(options)) else {
                            continue;
                        };
                        let content = result.content.unwrap_or_default();
                        runs += 1;
                        let leak = if output_format == OutputFormat::Djot {
                            djot_leak(&content)
                        } else {
                            markdown_leak(&content)
                        };
                        if leak {
                            leaks.push(format!(
                                "{tag} {output_format:?} {link_style:?} {tier_strategy:?} {html} -> {content:?}"
                            ));
                        }
                    }
                }
            }
        }
    }
    assert!(runs > 100_000, "only {runs} conversions ran");
    let tags: std::collections::BTreeSet<&str> = leaks.iter().filter_map(|leak| leak.split(' ').next()).collect();
    assert!(
        leaks.is_empty(),
        "{} of {runs} leak, in {tags:?}:\n{}",
        leaks.len(),
        leaks
            .iter()
            .step_by(leaks.len() / 30 + 1)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

fn render_all(html: &str, output_format: OutputFormat, link_style: LinkStyle) -> [String; 2] {
    [TierStrategy::Tier1, TierStrategy::Tier2].map(|tier_strategy| {
        let options = ConversionOptions {
            output_format,
            link_style,
            tier_strategy,
            extract_metadata: false,
            ..ConversionOptions::default()
        };
        convert(html, Some(options))
            .expect("conversion succeeds")
            .content
            .unwrap_or_default()
    })
}

#[test]
fn the_reported_splits_stay_text() {
    for html in [
        "<p>&lt;<sup>img src=x onerror=alert(1)&gt;</sup></p>",
        "<p>&lt;<sup>javascript:alert(1)&gt;</sup></p>",
        "<p>[c]<sup>(javascript:x)</sup></p>",
        "<p>[c]<sup>: javascript:x</sup></p><p>[c]</p>",
        "<p>&lt;<a href=\"\">img src=x onerror=1&gt;</a></p>",
        "<p><ruby>[c]<rt>javascript:x</rt></ruby></p>",
        "<p><ruby>[c]<rp>(</rp><rt>javascript:x</rt><rp>)</rp></ruby></p>",
    ] {
        for content in render_all(html, OutputFormat::Markdown, LinkStyle::Inline) {
            assert!(!markdown_leak(&content), "{html} -> {content:?}");
        }
    }
    for content in render_all(
        "<p>see !<sup>[1]</sup></p>",
        OutputFormat::Markdown,
        LinkStyle::Reference,
    ) {
        assert_eq!(content, "see !\\[1]\n");
    }
}

/// A dropped element can put a space between a tag name and the `>` that ends it.
#[test]
fn a_tag_name_that_ends_the_text_stays_text() {
    for tier_strategy in [TierStrategy::Auto, TierStrategy::Tier1, TierStrategy::Tier2] {
        for (html, format) in [
            ("<div>&lt;javascri<style>p</style>&gt;</div>", OutputFormat::Markdown),
            ("<div>&lt;img<style>p</style>&gt;</div>", OutputFormat::Markdown),
            (
                "<div>&lt;javascri<style><samp>p</samp></style>&gt;</div>",
                OutputFormat::Markdown,
            ),
            (
                "<h2>&lt;java<code>a</code><samp>ript:x&gt;</samp></h2>",
                OutputFormat::Djot,
            ),
        ] {
            let options = ConversionOptions {
                output_format: format,
                tier_strategy,
                ..ConversionOptions::default()
            };
            let out = convert(html, Some(options)).unwrap().content.unwrap_or_default();
            assert!(out.contains("\\<"), "{tier_strategy:?} {html}: {out:?}");
        }
    }
}

#[test]
fn page_text_attaches_no_djot_attributes() {
    let raw = "<p>`&lt;img src=x&gt;`<mark>html}</mark></p>";
    for content in render_all(raw, OutputFormat::Djot, LinkStyle::Inline) {
        assert!(!content.contains("`{=html}"), "{raw} -> {content:?}");
    }
    for html in [
        "<p>`&lt;img src=x&gt;`{<abbr>=html}</abbr></p>",
        "<h1><code>&lt;img src=x&gt;</code>{<img src=a alt=\"=html}\"></h1>",
        "<p><a href=\"/x\">y</a>{onmouseover=\"alert(1)\"}</p>",
        "<p><img src=p.png alt=a>{onerror=\"alert(1)\"}</p>",
        "<p><em>y</em>{.a}</p><p>{#b}</p><p>w{%c% onclick=1}</p><h2>{ onclick=1}</h2>",
        "<table><tr><th>{onclick=1}</th></tr><tr><td><b>x</b>{on<i>click=1}</i></td></tr></table>",
        "<p><a href=\"/x\">{onclick=1}</a></p><ul><li>{<span></span>onclick=1}</li></ul>",
    ] {
        for content in render_all(html, OutputFormat::Djot, LinkStyle::Inline) {
            let prose = content.replace("\\{", "");
            for attributes in ["{on", "{ on", "{.", "{#", "{%", "{=html"] {
                assert!(!prose.contains(attributes), "{html} -> {content:?}");
            }
        }
    }
}

#[test]
fn code_holds_no_added_backslash() {
    for (html, expected) in [
        ("<pre><math><mi>a[0](x)</mi></math></pre>", "a[0](x)"),
        ("<p><code><math><mi>a[0](x)</mi></math></code></p>", "`a[0](x)`"),
        ("<p>Run `a[0](x)` now</p>", "Run `a[0](x)` now\n"),
        ("<p>`![x]`</p>", "`![x]`\n"),
        (
            "<p>``a ` &lt;http://e&gt;`` and `{.b}`</p>",
            "``a ` <http://e>`` and `{.b}`\n",
        ),
    ] {
        for output_format in [OutputFormat::Markdown, OutputFormat::Djot] {
            for content in render_all(html, output_format, LinkStyle::Inline) {
                assert!(content.contains(expected), "{output_format:?} {html} -> {content:?}");
            }
        }
    }
}

#[test]
fn a_backtick_that_pairs_elsewhere_hides_nothing() {
    for html in [
        "<p>`<sup>x` [a](javascript:y) `z</sup></p>",
        "<p>a ` b</p><p><sup>x` [a](javascript:y) `z</sup></p>",
        "<p>`<code>z</code> `[a](javascript:y)`</p>",
        "<p>`<code>&lt;img src=x onerror=1&gt;</code></p>",
        "<p>`<sup>x</sup><kbd>[a](javascript:y)</kbd></p>",
    ] {
        for content in render_all(html, OutputFormat::Markdown, LinkStyle::Inline) {
            assert!(!markdown_leak(&content), "{html} -> {content:?}");
        }
    }
}

/// The search for an open backtick reads a bounded window, which must not start inside a span.
#[test]
fn a_long_paragraph_keeps_its_code_spans() {
    let html = format!("<p>a ` b</p><ul>{}</ul>", "<li>x <code>f()</code> y</li>".repeat(3_000));
    let padded = format!("<p>`{}<code>&lt;img src=x&gt;</code></p>", " word".repeat(2_000));
    for tier_strategy in [TierStrategy::Tier1, TierStrategy::Tier2] {
        let options = ConversionOptions {
            tier_strategy,
            ..ConversionOptions::default()
        };
        let out = convert(&html, Some(options.clone()))
            .unwrap()
            .content
            .unwrap_or_default();
        assert!(!out.contains("\\`"), "{tier_strategy:?}");
        let out = convert(&padded, Some(options)).unwrap().content.unwrap_or_default();
        assert!(out.starts_with("\\` word"), "{tier_strategy:?}: {:?}", &out[..20]);
    }
}

/// One open backtick must not make every later code span read the paragraph again.
#[test]
fn an_open_backtick_keeps_the_walk_linear() {
    let time = |items: usize| {
        let html = format!("<p>a ` b</p><ul>{}</ul>", "<li>x <code>f()</code> y</li>".repeat(items));
        (0..3)
            .map(|_| {
                let start = std::time::Instant::now();
                convert(&html, ConversionOptions::default()).unwrap();
                start.elapsed().as_secs_f64()
            })
            .fold(f64::MAX, f64::min)
    };
    let (small, large) = (time(1_000), time(8_000));
    assert!(large < small * 24.0, "{small:.4}s for 1000 items, {large:.4}s for 8000");
}
