//! GHSA-cj6q-7rch-8p8w: page text that spells a link or an image stays text without `escape_misc`.
#![allow(clippy::unwrap_used)]

use comrak::nodes::NodeValue;
use html_to_markdown_rs::{ConversionOptions, OutputFormat, TierStrategy, convert};

fn routes() -> Vec<TierStrategy> {
    vec![
        TierStrategy::Auto,
        TierStrategy::Tier2,
        #[cfg(feature = "testkit")]
        TierStrategy::Tier1,
    ]
}

fn markdown(html: &str, route: TierStrategy, format: OutputFormat, misc: bool) -> Option<String> {
    let options = ConversionOptions {
        tier_strategy: route,
        output_format: format,
        escape_misc: misc,
        ..Default::default()
    };
    // ~keep The fast converter refuses a page that needs the other one.
    convert(html, options)
        .ok()
        .map(|result| result.content.unwrap_or_default())
}

fn assert_converts(html: &str, format: OutputFormat, expected: &str) {
    for route in routes() {
        if let Some(content) = markdown(html, route, format, false) {
            assert_eq!(content, expected, "{route:?}: {html}");
        }
    }
}

/// The destinations of the links and images a `CommonMark` reader finds.
fn destinations(markdown: &str) -> Vec<String> {
    let arena = comrak::Arena::new();
    let root = comrak::parse_document(&arena, markdown, &comrak::Options::default());
    root.descendants()
        .filter_map(|node| match &node.data.borrow().value {
            NodeValue::Link(link) | NodeValue::Image(link) => Some(link.url.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn page_text_spells_no_link_or_image() {
    let cases = [
        "<p>[click me](javascript:alert(1))</p>",
        "<p>![](//evil/p)</p>",
        "<p>&lt;javascript:alert(1)&gt;</p>",
        "<p>&lt;a@evil.example&gt;</p>",
        "<p>[a][b]</p><p>[b]: //evil</p>",
        "<p>[c]</p><p>[c]: javascript:alert(1)</p>",
        "<ul><li>[c]</li><li>[c]: //evil</li></ul>",
        "<blockquote><p>[c]<br>[c]: //evil</p></blockquote>",
        "<p><span>[x]</span><span>(//evil)</span></p>",
        "<p><span>[x</span>]<b></b>(//evil)</p>",
        "<p><span>!</span><span>[x](//evil)</span></p>",
        "<p><span>&lt;</span>javascript:alert(1)<i></i>&gt;</p>",
        "<p><span>[c]</span></p><p><span>[c]</span><span>: //evil</span></p>",
        "<div>[x]<span>(//evil)</span></div>",
        "<table><tr><td>[x]<span>(//evil)</span></td></tr></table>",
        "<h2>[x]<span></span>(//evil)</h2>",
        "[x](//evil)",
        "<math><mtext>[x](//evil)</mtext></math>",
        "<p><svg><text>[x](//evil)</text></svg></p>",
        "<table><tr><th>[x](//evil)</th></tr></table>",
        "<p><em>&lt;javascript:alert(1)<b>&gt;</b></em></p>",
        "<p>&lt;javascript<b>:x&gt;</b></p>",
    ];
    let mut failures = Vec::new();
    for html in cases {
        for route in routes() {
            let Some(content) = markdown(html, route, OutputFormat::Markdown, false) else {
                continue;
            };
            let found = destinations(&content)
                .iter()
                .any(|url| !url.starts_with("data:image/svg+xml;"));
            if found {
                failures.push(format!("{route:?}: {html} -> {content:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn page_text_spells_no_raw_djot() {
    for (html, expected) in [
        ("<p>`&lt;img src=x&gt;`{=html}</p>", "\\`\\<img src=x>\\`\\{=html\\}\n"),
        (
            "<p><code>&lt;b&gt;</code>{<span>=html}</span></p>",
            "`<b>`{}\\{=html\\}\n",
        ),
        ("<p>``` =html</p>", "\\`\\`\\` =html\n"),
    ] {
        assert_converts(html, OutputFormat::Djot, expected);
    }
}

#[test]
fn only_the_shape_is_escaped() {
    for (html, expected) in [
        ("<p>[click](x)</p>", "\\[click\\](x)\n"),
        ("<p>a ![b] c</p>", "a !\\[b\\] c\n"),
        ("<p>[1][2]</p>", "\\[1\\]\\[2\\]\n"),
        ("<p>[c]: d</p>", "\\[c\\]: d\n"),
        ("<p>&lt;http://e&gt;</p>", "\\<http://e>\n"),
    ] {
        assert_converts(html, OutputFormat::Markdown, expected);
    }
}

#[test]
fn prose_code_and_written_links_stay_as_they_are() {
    for (html, expected) in [
        (
            "<p>a [1] (b) see [2]: it&#39;s x &lt; y &gt; z, a&lt;b, Wow! [3] {=</p>",
            "a \\[1\\] (b) see \\[2\\]: it's x \\< y > z, a\\<b, Wow! \\[3\\] {=\n",
        ),
        (
            "<p><code>[a](b) ![c] &lt;http://e&gt;</code></p>",
            "`[a](b) ![c] <http://e>`\n",
        ),
        ("<pre><code>[c]: d\n[a](b)</code></pre>", "```\n[c]: d\n[a](b)\n```\n"),
        (
            "<p><a href=\"/x\">t</a> <img src=\"/i\" alt=\"a\"></p>",
            "[t](/x) ![a](/i)\n",
        ),
        ("<p>Wow!<a href=\"/x\">t</a></p>", "Wow\\![t](/x)\n"),
    ] {
        assert_converts(html, OutputFormat::Markdown, expected);
    }
}

#[test]
fn a_tag_split_across_elements_stays_text() {
    for html in [
        "<p><span>&lt;</span>img src=x onerror=alert(1)&gt;</p>",
        "<p><span>&lt;i</span><span></span>mg src=x onerror=alert(1)&gt;</p>",
        "<p>&lt;a<span></span> &gt;</p>",
    ] {
        for route in routes() {
            let Some(content) = markdown(html, route, OutputFormat::Markdown, false) else {
                continue;
            };
            let arena = comrak::Arena::new();
            let root = comrak::parse_document(&arena, &content, &comrak::Options::default());
            assert!(
                !root.descendants().any(|node| matches!(
                    node.data.borrow().value,
                    NodeValue::HtmlInline(_) | NodeValue::HtmlBlock(_)
                )),
                "{route:?}: {content:?}"
            );
        }
    }
}

#[test]
fn escape_misc_adds_no_second_backslash() {
    let html = "<p>[click](x) ![b] [1][2] &lt;http://e&gt;</p><p>[c]: d</p>";
    for route in routes() {
        if let Some(content) = markdown(html, route, OutputFormat::Markdown, true) {
            assert!(!content.contains("\\\\"), "{route:?}: {content:?}");
            assert!(destinations(&content).is_empty(), "{route:?}: {content:?}");
        }
    }
}
