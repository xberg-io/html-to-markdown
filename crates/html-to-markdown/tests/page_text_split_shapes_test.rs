//! GHSA-cj6q-7rch-8p8w: page text that two elements split must not join into markup.
#![cfg(feature = "testkit")]

use comrak::{Arena, Options, nodes::NodeValue, parse_document};
use html_to_markdown_rs::{ConversionOptions, LinkStyle, NewlineStyle, OutputFormat, TierStrategy, convert};
use std::collections::HashMap;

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

/// One element of each handler: these split every shape at every place. The other elements split
/// where a shape has markup punctuation.
const EVERY_PLACE: &str = "a abbr audio b blockquote br button caption cite code data dd del details \
    dialog div dl dt em figcaption figure form h1 head hr i iframe img input label li mark math menu \
    meter ol option output p pre progress q rp rt ruby samp script select span strong style sub \
    summary sup svg table td template textarea th time tr ul var video custom-element";

/// The documents that split `shape` with the element `tag`.
fn documents(tag: &str, shape: &str) -> Vec<String> {
    let every_place = EVERY_PLACE.split_whitespace().any(|one| one == tag);
    let punctuation = |byte: u8| !byte.is_ascii_alphanumeric() && byte != b' ';
    let bytes = shape.as_bytes();
    let mut documents = Vec::new();
    for at in 1..shape.len() {
        if !every_place && !punctuation(bytes[at - 1]) && !punctuation(bytes[at]) {
            continue;
        }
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

/// Split every shape with each of `tags`, and return the conversions run and the ones that leak.
fn sweep(tags: &[&str]) -> (usize, Vec<String>) {
    let mut runs = 0usize;
    let mut leaks = Vec::new();
    // ~keep Many splits give one output, and reading it back costs more than converting.
    let mut verdicts: HashMap<(bool, String), bool> = HashMap::new();
    for tag in tags {
        for html in SHAPES.iter().flat_map(|shape| documents(tag, shape)) {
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
                    let djot = output_format == OutputFormat::Djot;
                    let content = result.content.unwrap_or_default();
                    runs += 1;
                    let leak = *verdicts.entry((djot, content)).or_insert_with_key(|(_, content)| {
                        if djot {
                            djot_leak(content)
                        } else {
                            markdown_leak(content)
                        }
                    });
                    if leak {
                        leaks.push(format!(
                            "{tag} {output_format:?} {link_style:?} {tier_strategy:?} {html}"
                        ));
                    }
                }
            }
        }
    }
    (runs, leaks)
}

#[test]
fn a_shape_split_across_any_element_stays_text() {
    let tags: Vec<&str> = TAGS.split_whitespace().collect();
    let threads = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let (mut runs, mut leaks) = (0usize, Vec::new());
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|first| {
                let share: Vec<&str> = tags.iter().skip(first).step_by(threads).copied().collect();
                scope.spawn(move || sweep(&share))
            })
            .collect();
        for worker in workers {
            let (count, found) = worker.join().expect("a sweep thread finishes");
            runs += count;
            leaks.extend(found);
        }
    });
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
        assert_eq!(content, "see !\\[1\\]\n");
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
        ("<p>Run <code>a[0](x)</code> now</p>", "Run `a[0](x)` now\n"),
        ("<p><code>![x]</code></p>", "`![x]`\n"),
        (
            "<p><code>a ` &lt;http://e&gt;</code> and <code>{.b}</code></p>",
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

/// Every tier and the default routing, in Markdown, with each newline style.
fn markdown_of(html: &str) -> Vec<String> {
    let default = convert(html, Some(ConversionOptions::default())).unwrap();
    let mut outputs = vec![default.content.unwrap_or_default()];
    for tier_strategy in [TierStrategy::Auto, TierStrategy::Tier1, TierStrategy::Tier2] {
        for newline_style in [NewlineStyle::Spaces, NewlineStyle::Backslash] {
            let options = ConversionOptions {
                tier_strategy,
                newline_style,
                extract_metadata: false,
                ..ConversionOptions::default()
            };
            outputs.push(convert(html, Some(options)).unwrap().content.unwrap_or_default());
        }
    }
    outputs
}

/// A page backtick must not pair with a code span, however far behind it the span is written.
#[test]
fn no_length_of_text_lets_a_backtick_reach_a_code_span() {
    let code = "<code>&lt;img src=x onerror=alert(1)&gt;</code>";
    let words = " word".repeat(14_000);
    for html in [
        format!("<p>`{words}{code}</p>"),
        format!("<p>`{}{code}</p>", "<br>word".repeat(14_000)),
        format!("<p>`<span>{words}</span>{code}</p>"),
        format!("<p><span>`{words}</span>{code}</p>"),
    ] {
        for content in markdown_of(&html) {
            assert!(!markdown_leak(&content), "{:?}", &content[..40]);
            assert!(content.starts_with("\\`"), "{:?}", &content[..40]);
        }
    }
}

/// The second heading is written into the buffer that the first one filled.
#[test]
fn a_reused_buffer_hides_no_backtick() {
    let code = "<code>&lt;img src=x onerror=alert(1)&gt;</code>";
    let (first, second) = (code.repeat(20), code.repeat(19));
    for html in [
        format!("<blockquote><h2>{first}</h2></blockquote><h2>`{second}</h2>"),
        format!("<p>a ` b</p><blockquote><h2>`{first}</h2></blockquote><h2>`{second}</h2>"),
    ] {
        for content in markdown_of(&html) {
            assert!(!markdown_leak(&content), "{content:?}");
        }
    }
}

/// A backtick before a line that only looks like the start of a block stays in its paragraph.
#[test]
fn a_line_that_opens_no_block_hides_no_backtick() {
    let code = "<code>&lt;img src=x onerror=alert(1)&gt;</code>";
    for html in [
        format!("<p>`a<br>####### b {code}</p>"),
        format!("<p>`a\n    - b {code}</p>"),
        format!("<p>`a\n      1. b {code}</p>"),
        format!("<p>`a<br>b` c {code}</p>"),
    ] {
        for newline_handling in [false, true] {
            let options = ConversionOptions {
                whitespace_mode: if newline_handling {
                    html_to_markdown_rs::WhitespaceMode::Strict
                } else {
                    html_to_markdown_rs::WhitespaceMode::Normalized
                },
                ..ConversionOptions::default()
            };
            let content = convert(&html, Some(options)).unwrap().content.unwrap_or_default();
            assert!(!markdown_leak(&content), "{html} -> {content:?}");
        }
    }
}

#[test]
fn no_length_lets_a_split_tag_or_definition_through() {
    let long = "a".repeat(1_000);
    let tag = format!("<p>&lt;<sup>a</sup><sup>{long}</sup><sup> onmouseover=alert(1)&gt;hover</sup></p>");
    let name = format!("<p>&lt;a{long}<sup> onmouseover=alert(1)&gt;hover</sup></p>");
    for html in [tag, name] {
        for content in markdown_of(&html) {
            assert!(!markdown_leak(&content), "{content:?}");
            assert!(content.starts_with("\\<"), "{:?}", &content[..20]);
        }
    }
    let label = "a".repeat(1_100);
    for html in [
        format!("<p>[{label}]: javascript:alert(1)</p>"),
        format!("<p>[{label}<sup>]: javascript:alert(1)</sup></p>"),
        format!("<p>[{label}]<sup>: javascript:alert(1)</sup></p>"),
        format!("<p><sup>[{label}</sup><sup>]: javascript:alert(1)</sup></p>"),
    ] {
        for content in markdown_of(&html) {
            assert!(
                content.contains("]\\:") || content.contains("\\]:"),
                "{:?}",
                &content[1_000..]
            );
        }
    }
}

#[test]
fn a_long_link_after_a_bracket_stays_a_link() {
    let words = "word ".repeat(250);
    for content in markdown_of(&format!("<p>[1]<a href=\"/x\">{words}</a></p>")) {
        assert!(content.starts_with("\\[1\\][word "), "{:?}", &content[..20]);
        assert!(content.trim_end().ends_with("](/x)"), "{content:?}");
    }
}

/// Djot escapes a marker at the start of a continuation line, but not one the converter wrote.
#[test]
fn a_code_span_after_a_line_break_stays_whole() {
    for (html, expected) in [
        ("<p>a<br><code>b</code> c</p>", "`b` c"),
        (
            "<p>a<br><code>&lt;javascript:x&gt;</code>`</p>",
            "`<javascript:x>`{}\\`",
        ),
    ] {
        for content in render_all(html, OutputFormat::Djot, LinkStyle::Inline) {
            assert!(content.contains(expected), "{html} -> {content:?}");
        }
    }
}

#[test]
fn a_djot_destination_keeps_the_brackets_of_a_title() {
    let html = "<p><a href=\"/x\" title=\"a [b]\">y</a></p>";
    for content in render_all(html, OutputFormat::Djot, LinkStyle::Inline) {
        assert_eq!(content, "[y](/x \"a [b]\")\n");
    }
}

/// A long text must not be read again for every element.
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

/// A page run that touches the run of a code span would make one run that neither closes.
#[test]
fn a_page_backtick_run_does_not_lengthen_a_code_span() {
    let html = "<p>``a``<code>x``&lt;img src=x onerror=alert(1)&gt;</code></p>";
    for content in markdown_of(html) {
        assert!(!markdown_leak(&content), "{content:?}");
    }
}

/// jotdown ignores a backslash that follows a code span.
#[test]
fn a_djot_code_span_does_not_swallow_the_escape_of_an_angle_bracket() {
    for tail in [
        "&lt;javascript:x&gt;",
        "<span>&lt;javascript:x&gt;</span>",
        "<sup></sup>&lt;javascript:x&gt;",
        "\\&lt;javascript:x&gt;",
        "`a`&lt;javascript:x&gt;",
        "<span>\\</span>&lt;javascript:x&gt;",
    ] {
        let html = format!("<p><code>c</code>{tail}</p>");
        let options = ConversionOptions {
            output_format: OutputFormat::Djot,
            ..Default::default()
        };
        let content = convert(&html, Some(options)).unwrap().content.unwrap_or_default();
        assert!(!content.contains("c`\\"), "{html}: {content:?}");
        assert!(content.contains("`{}\\"), "{html}: {content:?}");
    }
}
