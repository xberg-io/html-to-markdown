//! GHSA-cj6q-7rch-8p8w: an attribute value or script data must not reach the Markdown as live
//! markup.
#![allow(clippy::unwrap_used)]

use comrak::nodes::NodeValue;
use html_to_markdown_rs::{ConversionOptions, LinkStyle, OutputFormat, TierStrategy, convert};

const PAYLOAD: &str = "<img src=x onerror=alert(1)>";
const ESCAPED: &str = "&lt;img src=x onerror=alert(1)&gt;";

fn routes() -> Vec<TierStrategy> {
    vec![
        TierStrategy::Auto,
        TierStrategy::Tier2,
        #[cfg(feature = "testkit")]
        TierStrategy::Tier1,
    ]
}

/// The raw HTML that a `CommonMark` reader with tables finds in `markdown`.
fn raw_html(markdown: &str) -> Vec<String> {
    let arena = comrak::Arena::new();
    let mut options = comrak::Options::default();
    options.extension.table = true;
    let root = comrak::parse_document(&arena, markdown, &options);
    root.descendants()
        .filter_map(|node| match &node.data.borrow().value {
            NodeValue::HtmlInline(html) => Some(html.clone()),
            NodeValue::HtmlBlock(block) => Some(block.literal.clone()),
            _ => None,
        })
        // ~keep The converter writes this comment itself to keep two lists or code blocks apart.
        .filter(|html| html.trim() != "<!-- -->")
        .collect()
}

fn outputs(html: &str, options: &ConversionOptions) -> Vec<(String, String)> {
    let mut outputs = Vec::new();
    for route in routes() {
        for format in [OutputFormat::Markdown, OutputFormat::Djot] {
            let mut options = options.clone();
            options.tier_strategy = route;
            options.output_format = format;
            let content = convert(html, options).unwrap().content.unwrap_or_default();
            outputs.push((format!("{route:?} {format:?}"), content));
        }
    }
    outputs
}

fn attribute_cases() -> Vec<String> {
    let p = ESCAPED;
    vec![
        format!(r#"<p><a href="/x" aria-label="{p}"></a></p>"#),
        format!(r#"<p><a href="/x" title="{p}"></a></p>"#),
        format!(r#"<p><a href="/x" aria-label="{p}"><span></span><i class="a"></i></a></p>"#),
        format!(r#"<table><tr><th><a href="/x" aria-label="{p}"></a></th></tr></table>"#),
        format!(r#"<ul><li><a href="/x" aria-label="{p}"></a></li></ul>"#),
        format!(r#"<a href="/x" title="{p}"><div></div></a>"#),
        format!(r#"<a href="/x" title="{p}"><h2></h2></a>"#),
        format!(r#"<p><a href="/x"><div></div><template>{p}</template></a></p>"#),
        format!(r#"<p><a href="/x"><noscript>{p}</noscript></a></p>"#),
        format!(r#"<p><iframe src="/a" title="{p}"></iframe></p>"#),
        format!(r#"<p><audio src="/a" title="{p}"></audio><video src="/b" title="{p}"></video></p>"#),
        format!(r#"<p><a href="/x"><audio src="/a" title="{p}"></audio></a></p>"#),
        format!(r#"<p><abbr title="{p}">A</abbr></p>"#),
        format!(r#"<p><dfn><abbr title="{p}">A</abbr></dfn></p>"#),
        format!(r#"<h1><img src="a.png" alt="{p}"></h1>"#),
        format!(r#"<table><tr><td><img src="a.png" alt="{p}"></td></tr></table>"#),
        format!(r#"<p><img src="a.png" alt="{p}" title="{p}"></p>"#),
        format!(r#"<h1><graphic url="a" alt="{p}"></graphic></h1>"#),
        format!(r#"<p><svg aria-label="{p}"></svg></p>"#),
        format!(r"<p><svg><title>{p}</title></svg></p>"),
        format!(r#"<p><a href="/x"><svg><text>{p}</text></svg></a></p>"#),
        r#"<p><a href="/x" title="a&#10;&#10;<img src=x>">t</a></p>"#.to_owned(),
        r#"<p><img src="/x" alt="a" title="a&#10;&#10;<img src=x>"></p>"#.to_owned(),
        r#"<p><a href="/x" title="a&#13;<div onmouseover=alert(1)>">t</a></p>"#.to_owned(),
        r#"<blockquote cite="img src=x onerror=alert(1)">q</blockquote>"#.to_owned(),
        r#"<blockquote cite="http://a&#10;&#10;<img src=x>">q</blockquote>"#.to_owned(),
        format!(r#"<p><a href="http://a {p}">http://a {p}</a></p>"#),
        r#"<p><a href="http://a<img/src=x>">http://a&lt;img/src=x&gt;</a></p>"#.to_owned(),
        r#"<p><a href="mailto:img src=x onerror=alert(1)">img src=x onerror=alert(1)</a></p>"#.to_owned(),
        r#"<p><a href="&lt;x>&lt;img/src=x>">t</a></p>"#.to_owned(),
        r#"<p><a href="a&#9;&lt;img/src=x>">t</a></p>"#.to_owned(),
        r#"<p><a href="a&#12;&lt;img/src=x>">t</a></p>"#.to_owned(),
        r#"<p><img src="&lt;x>&lt;img/src=x>" alt="a"></p>"#.to_owned(),
        r#"<pre><code class="language-a`b">&lt;img src=x&gt;</code></pre><p>after</p>"#.to_owned(),
    ]
}

#[test]
fn no_attribute_value_becomes_raw_html() {
    let mut failures = Vec::new();
    let reference = ConversionOptions {
        link_style: LinkStyle::Reference,
        ..Default::default()
    };
    let mut reference_cases = attribute_cases();
    reference_cases.push(r#"<p><a href="a&#10;&lt;img/src=x>">t</a></p>"#.to_owned());
    reference_cases.push(format!(r#"<p><a href="a {ESCAPED}">t</a></p>"#));
    for (options, cases) in [
        (ConversionOptions::default(), attribute_cases()),
        (reference, reference_cases),
    ] {
        for html in cases {
            for (route, content) in outputs(&html, &options) {
                let found = raw_html(&content);
                if !found.is_empty() {
                    failures.push(format!("{route}: {html}\n    -> {content:?}"));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} leaks:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn fallback_label_from_an_attribute_is_escaped_like_text() {
    let html = format!(r#"<p><a href="/x" aria-label="{ESCAPED}"></a></p>"#);
    for (route, content) in outputs(&html, &ConversionOptions::default()) {
        assert_eq!(content, format!("[\\{PAYLOAD}](/x)\n"), "{route}");
    }
}

#[test]
fn image_alt_written_as_text_is_escaped() {
    let html = format!(r#"<h1><img src="a.png" alt="{ESCAPED}"></h1>"#);
    for (route, content) in outputs(&html, &ConversionOptions::default()) {
        assert_eq!(content, format!("# \\{PAYLOAD}\n"), "{route}");
    }
}

#[test]
fn a_djot_raw_block_cannot_come_from_a_class_name() {
    let html = r#"<pre><code class="language-=html">&lt;img src=x&gt;</code></pre>"#;
    for (route, content) in outputs(html, &ConversionOptions::default()) {
        assert_eq!(content, "```\n<img src=x>\n```\n", "{route}");
    }
}

#[test]
fn double_escaped_script_data_stays_in_the_script() {
    let cases = [
        "<script>/*<!--<script>*/ var a = 1; /*</script>*/ HIDDEN //--></script><p>Visible text</p>",
        "<SCRIPT><!--<ScRiPt\t></sCrIpT/> HIDDEN --></ScRiPt ><p>Visible text</p>",
        "<div><script><!--<script></script><p>HIDDEN</p>--></script></div><p>Visible text</p>",
        "<p>Visible text</p><script><!--<script></script> HIDDEN",
        "<p>Visible text</p><script><!--<script></script><!-- --> HIDDEN <script></script>",
        r#"<div style="display:none"><script><!--<script></script></div>--></script>HIDDEN</div><p>Visible text</p>"#,
        "<script hidden><!--<script></script> HIDDEN --></script><p>Visible text</p>",
        "<svg></svg><p><a href=\"/x\"></a></p><script><!--<script></script> HIDDEN --></script><p>Visible text</p>",
    ];
    let mut failures = Vec::new();
    for html in cases {
        for preserve in [false, true] {
            for metadata in [false, true] {
                let options = ConversionOptions {
                    extract_metadata: metadata,
                    ..Default::default()
                };
                for route in routes() {
                    for format in [OutputFormat::Markdown, OutputFormat::Djot, OutputFormat::Plain] {
                        let mut options = options.clone();
                        options.tier_strategy = route;
                        options.output_format = format;
                        if preserve {
                            options.preserve_tags = vec!["table".to_owned()];
                        }
                        let content = convert(html, options).unwrap().content.unwrap_or_default();
                        if content.contains("HIDDEN") || !content.contains("Visible text") {
                            failures.push(format!("{route:?} {format:?}: {html} -> {content:?}"));
                        }
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn script_data_that_leaves_the_escaped_states_still_ends_the_script() {
    let cases = [
        "<script><!--></script><p>after</p>",
        "<script><!--<script>--></script><p>after</p>",
        "<script><!-- document.write('<script src=a></script>') --></script><p>after</p>",
        "<script><!-- a --> var s = '<script>';</script><p>after</p>",
        "<script>var s = '<script>';</script><p>after</p>",
        "<script><!--<scripts></script><p>after</p>",
        "<style><!--<style></style><p>after</p>",
        "<textarea hidden><!--<script></textarea><p>after</p>",
    ];
    for html in cases {
        for (route, content) in outputs(html, &ConversionOptions::default()) {
            assert_eq!(content, "after\n", "{route}: {html}");
        }
    }
}

/// Every raw HTML, link and image of `markdown` whose destination is not one of `allowed`.
fn markup_beyond(markdown: &str, allowed: &[&str]) -> Vec<String> {
    let arena = comrak::Arena::new();
    let mut options = comrak::Options::default();
    options.extension.table = true;
    options.extension.front_matter_delimiter = None;
    let root = comrak::parse_document(&arena, markdown, &options);
    let mut found = raw_html(markdown);
    found.extend(root.descendants().filter_map(|node| match &node.data.borrow().value {
        NodeValue::Link(link) | NodeValue::Image(link)
            if !allowed.contains(&link.url.as_str()) && !link.url.starts_with("data:image/svg+xml;") =>
        {
            Some(link.url.clone())
        }
        _ => None,
    }));
    found
}

/// Whether `text` holds one of `markers` with no backslash that escapes it.
fn has_unescaped(text: &str, markers: &[char]) -> bool {
    let mut backslashes = 0;
    for c in text.chars() {
        if markers.contains(&c) && backslashes % 2 == 0 {
            return true;
        }
        backslashes = if c == '\\' { backslashes + 1 } else { 0 };
    }
    false
}

/// Values that pair across attributes, hide behind Unicode spaces or spell Markdown syntax.
const HOSTILE: [&str; 6] = [
    "` &lt;img src=x onerror=alert(1)>",
    "&lt;img&nbsp;src=x onerror=alert(1)>",
    "&lt;img&#x2003;src=x>",
    "`&lt;img src=x>`{=html}",
    "&lt;javascript:alert(1)>",
    "![c](//evil/p) [c](javascript:alert(1))",
];

fn hostile_cases(value: &str) -> Vec<String> {
    let v = value;
    vec![
        format!(r#"<p><a href="/x" title="{v}"></a></p>"#),
        format!(r#"<p><a href="/x" aria-label="{v}"></a></p>"#),
        format!(r#"<p><a href="/x" title="{v}">t</a> and <code>&lt;img&gt;</code></p>"#),
        format!(r#"<p><img src="/x" alt="{v}" title="{v}"></p>"#),
        format!(r#"<p><a href="/x"><img src="/x" alt="{v}"></a></p>"#),
        format!(r#"<h1><img src="/x" alt="{v}"></h1>"#),
        format!(r#"<p><graphic url="/x" alt="{v}" title="{v}"></graphic></p>"#),
        format!(r#"<p><abbr title="{v}">A</abbr></p>"#),
        format!(r#"<p><iframe src="/x" title="{v}"></iframe><video src="/x" title="{v}"></video></p>"#),
        format!(r"<p><a href='/x'><svg><text>{v}</text></svg></a></p>"),
        format!(r#"<p><img src="" alt="a" title="{v}"></p>"#),
        format!(r#"<p><a href="x)" title="{v}">t</a></p>"#),
        format!(r#"<blockquote cite="{v}">q</blockquote>"#),
    ]
}

#[test]
fn no_attribute_value_pairs_hides_or_spells_markup() {
    let mut failures = Vec::new();
    for link_style in [LinkStyle::Inline, LinkStyle::Reference] {
        let options = ConversionOptions {
            link_style,
            ..Default::default()
        };
        for html in HOSTILE.iter().flat_map(|value| hostile_cases(value)) {
            for (route, content) in outputs(&html, &options) {
                let found = if route.ends_with("Djot") {
                    // ~keep Outside the source code element, no backtick may stay bare.
                    let text = content.replace("`<img>`", "");
                    let title_only = text.contains("](/x \"") || text.contains("\"\n");
                    if !title_only && has_unescaped(&text, &['`', '<']) && !text.contains("(<") {
                        vec![content.clone()]
                    } else {
                        Vec::new()
                    }
                } else {
                    let mut found = markup_beyond(&content, &["/x", "x)", ""]);
                    // ~keep A citation is one link to the `cite` address, whatever it spells.
                    if html.starts_with("<blockquote") && raw_html(&content).is_empty() && found.len() == 1 {
                        found.clear();
                    }
                    found
                };
                if !found.is_empty() {
                    failures.push(format!("{link_style:?} {route}: {html}\n    -> {content:?}"));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} leaks:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn metadata_front_matter_holds_no_markup() {
    let html = concat!(
        r#"<html><head><title>&lt;img src=x onerror=alert(1)></title>"#,
        r#"<meta name="description" content="<img src=x onerror=alert(1)>">"#,
        r#"<meta name="<img src=x>" content="` ![c](//evil/p)">"#,
        r#"<base href="http://a/<img src=x>/"><link rel="canonical" href="<javascript:alert(1)>">"#,
        "</head><body><p>b</p></body></html>",
    );
    for (route, content) in outputs(html, &ConversionOptions::default()) {
        assert!(content.starts_with("---\n"), "{route}: {content:?}");
        assert!(
            !has_unescaped(&content, &['<']) && !content.contains("](") && markup_beyond(&content, &[]).is_empty(),
            "{route}: {content:?}"
        );
    }
}

#[test]
fn a_fence_language_opens_no_markup() {
    let html = r#"<p><em><pre><code class="language-</evil>">x</code></pre></em></p>"#;
    for (route, content) in outputs(html, &ConversionOptions::default()) {
        assert!(!content.contains("</evil>"), "{route}: {content:?}");
    }
}
