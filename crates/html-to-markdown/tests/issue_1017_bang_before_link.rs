//! Issue #1017: a literal `!` before a generated link must not turn the link into an image.

use html_to_markdown_rs::{
    ConversionOptions, HighlightStyle, LinkStyle, OutputFormat, TierStrategy, WhitespaceMode, convert,
};

fn render(html: &str, options: &ConversionOptions) -> String {
    convert(html, Some(options.clone()))
        .unwrap()
        .content
        .unwrap_or_default()
}

const A: &str = "<a href=\"https://e.com/x\">alt</a>";

#[allow(clippy::too_many_lines)] // ~keep one table of inputs
fn cases() -> Vec<(&'static str, String)> {
    vec![
        ("paragraph", format!("<p>!{A}</p>")),
        ("bare", format!("!{A}")),
        ("span before", format!("<p><span>!</span>{A}</p>")),
        ("nested span before", format!("<p><span><span>!</span></span>{A}</p>")),
        ("span around link", format!("<p>!<span>{A}</span></p>")),
        ("font around link", format!("<p>!<font><span>{A}</span></font></p>")),
        ("comment between", format!("<p>!<!-- c -->{A}</p>")),
        ("empty span between", format!("<p>!<span></span>{A}</p>")),
        (
            "formatting in link",
            "<p>!<a href=\"https://e.com/x\"><b>alt</b></a></p>".to_string(),
        ),
        (
            "image in link",
            "<p>!<a href=\"https://e.com/x\"><img src=\"i.png\" alt=\"i\"></a></p>".to_string(),
        ),
        ("empty label", "<p>!<a href=\"https://e.com/x\"></a></p>".to_string()),
        (
            "title",
            "<p>!<a href=\"https://e.com/x\" title=\"t\">alt</a></p>".to_string(),
        ),
        (
            "block in link",
            "<p>!<a href=\"https://e.com/x\"><div>alt</div></a></p>".to_string(),
        ),
        (
            "heading in link",
            "<table><tr><td>!<a href=\"https://e.com/x\"><h2>alt</h2></a></td></tr></table>".to_string(),
        ),
        ("table cell", format!("<table><tr><td>!{A}</td></tr></table>")),
        (
            "table header span",
            format!("<table><tr><th><span>!</span>{A}</th></tr></table>"),
        ),
        ("layout table", format!("<table><tr><td><p>x</p>!{A}</td></tr></table>")),
        ("heading", format!("<h1>!{A}</h1>")),
        ("list item", format!("<ul><li>!{A}</li></ul>")),
        ("ordered item", format!("<ol><li><p>!{A}</p></li></ol>")),
        ("blockquote", format!("<blockquote>!{A}</blockquote>")),
        ("definition", format!("<dl><dt>!{A}</dt><dd>!{A}</dd></dl>")),
        ("emphasis", format!("<p><em>!{A}</em></p>")),
        ("strong heading", format!("<h2><b>!{A}</b></h2>")),
        ("summary", format!("<details><summary>!{A}</summary>b</details>")),
        ("figcaption", format!("<figure><figcaption>!{A}</figcaption></figure>")),
        ("unknown element", format!("<p>!<x-y>{A}</x-y></p>")),
        ("sup", format!("<p>!<sup>{A}</sup></p>")),
        ("mark", format!("<p>!<mark>{A}</mark></p>")),
        ("ins", format!("<p>!<u>{A}</u></p>")),
        ("abbr", format!("<p>!<abbr>{A}</abbr></p>")),
        ("label", format!("<p>!<label>{A}</label></p>")),
        ("space in span", format!("<p>!<span> </span>{A}</p>")),
        ("newline then div", format!("<div>!\n<div>{A}</div></div>")),
        ("ruby", format!("<p><ruby>!<rt>{A}</rt></ruby></p>")),
        ("ruby base", format!("<p>!<ruby>{A}</ruby></p>")),
        ("quote", format!("<p>!<q>{A}</q></p>")),
        ("time", format!("<p>!<time>{A}</time></p>")),
        (
            "cite in cell",
            format!("<table><tr><td><span>!</span><span>{A}</span></td></tr></table>"),
        ),
        ("nav", format!("<div>!<nav>{A}</nav></div>")),
        ("form", format!("<div>!<form>{A}</form></div>")),
        ("button", format!("<p>!<button>{A}</button></p>")),
        (
            "list in cell",
            format!("<table><tr><td><ul><li>!{A}</li></ul></td></tr></table>"),
        ),
        ("strong in strong", format!("<p><b>x <b>!</b>{A}</b></p>")),
        (
            "autolinks off",
            "<p>!<a href=\"https://e.com/x\">https://e.com/x</a></p>".to_string(),
        ),
        (
            "layout cells",
            format!("<table><tr><td>!</td><td>{A}</td></tr><tr><td><p>a</p><p>b</p></td></tr></table>"),
        ),
        ("ruby rb", format!("<p><ruby><rb>!</rb><rb>{A}</rb></ruby></p>")),
        ("dropped anchor before", format!("<p><a>!</a>{A}</p>")),
        ("empty href before", format!("<p><a href=\"\">!</a>{A}</p>")),
        (
            "alt is a link",
            "<h1>!<img src=\"i.png\" alt=\"[a](https://e.com/x)\"></h1>".to_string(),
        ),
        (
            "literal brackets in span",
            "<p>!<span>[a](https://e.com/x)</span></p>".to_string(),
        ),
        (
            "literal brackets after comment",
            "<p>!<!-- c -->[a](https://e.com/x)</p>".to_string(),
        ),
        (
            "sup with link and tail",
            format!("<p><span><span>!</span><span>{A} tail</span></span></p>"),
        ),
        ("two bangs", format!("<p>!!{A}</p>")),
        ("entity", format!("<p>&#33;{A}</p>")),
        ("backslash bang", format!("<p>\\!{A}</p>")),
        ("two backslashes", format!("<p>\\\\!{A}</p>")),
        (
            "iframe",
            "<p>!<iframe src=\"https://e.com/x\"></iframe></p>".to_string(),
        ),
        ("video", "<p>!<video src=\"https://e.com/x\"></video></p>".to_string()),
        ("audio", "<p>!<audio src=\"https://e.com/x\"></audio></p>".to_string()),
        ("embed", "<p>!<embed src=\"https://e.com/x\"></p>".to_string()),
        (
            "object",
            "<p>!<object data=\"https://e.com/x\"></object></p>".to_string(),
        ),
    ]
}

/// Whether `markdown` holds an image: a `![` whose `!` is not escaped.
fn holds_image(markdown: &str) -> bool {
    markdown.match_indices("![").any(|(at, _)| {
        let slashes = markdown[..at].bytes().rev().take_while(|&b| b == b'\\').count();
        slashes % 2 == 0
    })
}

/// Metadata extraction keeps a document off Tier-1, so the fast path needs it off.
fn base_options() -> Vec<(&'static str, ConversionOptions)> {
    let auto = ConversionOptions::default();
    let mut tier2 = auto.clone();
    tier2.tier_strategy = TierStrategy::Tier2;
    let mut fast = auto.clone();
    fast.extract_metadata = false;
    fast.highlight_style = HighlightStyle::None;
    #[allow(unused_mut)]
    let mut sets = vec![("auto", auto), ("tier2", tier2), ("fast", fast.clone())];
    #[cfg(feature = "testkit")]
    {
        fast.tier_strategy = TierStrategy::Tier1;
        sets.push(("tier1", fast));
    }
    sets
}

fn option_sets() -> Vec<(&'static str, ConversionOptions)> {
    let mut sets = Vec::new();
    // The forced fast path ignores the options below, so only the other bases take them.
    for (name, options) in base_options() {
        if name == "tier1" {
            sets.push((name, options));
            continue;
        }
        sets.push((name, options.clone()));
        let mut reference = options.clone();
        reference.link_style = LinkStyle::Reference;
        sets.push(("reference", reference));
        let mut djot = options.clone();
        djot.output_format = OutputFormat::Djot;
        sets.push(("djot", djot));
        let mut wrap = options.clone();
        wrap.wrap = true;
        wrap.wrap_width = 20;
        sets.push(("wrap", wrap));
        let mut escaped = options.clone();
        escaped.escape_misc = true;
        escaped.escape_asterisks = true;
        escaped.escape_underscores = true;
        sets.push(("escaped", escaped));
        let mut strict = options.clone();
        strict.whitespace_mode = WhitespaceMode::Strict;
        sets.push(("strict", strict));
        let mut inline = options.clone();
        inline.convert_as_inline = true;
        sets.push(("inline", inline));
        let mut stripped = options.clone();
        stripped.strip_newlines = true;
        sets.push(("strip newlines", stripped));
        let mut ascii = options;
        ascii.escape_ascii = true;
        sets.push(("ascii", ascii));
    }
    sets
}

#[test]
fn should_never_fuse_a_literal_bang_with_a_link() {
    let mut failures = Vec::new();
    for (set, options) in option_sets() {
        for (name, html) in cases() {
            let mut out = render(&html, &options);
            // The one real image of these cases is the content of its link.
            if name == "image in link" {
                out = out.replace("![i](i.png)", "IMG").replace("![i][1]", "IMG");
            }
            if holds_image(&out) {
                failures.push(format!("{set}/{name}: {out:?}"));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn should_escape_only_the_bang_that_touches_the_link() {
    for (name, options) in base_options() {
        for (html, expected) in [
            (format!("<p>!{A}</p>"), "\\![alt](https://e.com/x)\n"),
            (format!("<p>!!{A}</p>"), "!\\![alt](https://e.com/x)\n"),
            (format!("<p><span>!</span>{A}</p>"), "\\![alt](https://e.com/x)\n"),
            // Each source backslash is written as two.
            (format!("<p>\\\\!{A}</p>"), "\\\\\\\\\\![alt](https://e.com/x)\n"),
            (format!("<p>Hi! {A}</p>"), "Hi! [alt](https://e.com/x)\n"),
            (format!("<p>Hi!\n{A}</p>"), "Hi! [alt](https://e.com/x)\n"),
            (
                "<p>Hi!<a href=\"https://e.com/x\"> alt</a></p>".to_string(),
                "Hi! [alt](https://e.com/x)\n",
            ),
            (format!("<p>Hi!</p><p>{A}</p>"), "Hi!\n\n[alt](https://e.com/x)\n"),
            ("<p>Hi!<span>[sic]</span></p>".to_string(), "Hi![sic]\n"),
            ("<p>Hi!<a>alt</a></p>".to_string(), "Hi!alt\n"),
            ("<p>Hi!</p>".to_string(), "Hi!\n"),
            ("<p><img src=\"i.png\" alt=\"i\"></p>".to_string(), "![i](i.png)\n"),
            ("<p>!<img src=\"i.png\" alt=\"i\"></p>".to_string(), "!![i](i.png)\n"),
            (
                "<p><code>!<a href=\"https://e.com/x\">alt</a></code></p>".to_string(),
                "`!`[`alt`](https://e.com/x)\n",
            ),
            (
                "<p>!<a href=\"https://e.com/x\">https://e.com/x</a></p>".to_string(),
                "!<https://e.com/x>\n",
            ),
        ] {
            assert_eq!(render(&html, &options), expected, "{name} {html}");
        }
    }
}
