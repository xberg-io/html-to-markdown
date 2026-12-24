//! Issue #1017: a literal `!` before a generated link must not turn the link into an image.

use html_to_markdown_rs::{
    ConversionOptions, HighlightStyle, LinkStyle, NewlineStyle, OutputFormat, TierStrategy, WhitespaceMode, convert,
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
    let mut sets = vec![("auto", auto), ("tier2", tier2), ("fast", fast)];
    #[cfg(feature = "testkit")]
    {
        let mut forced = sets[2].1.clone();
        forced.tier_strategy = TierStrategy::Tier1;
        sets.push(("tier1", forced));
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
            ("<p>Hi!<span>[sic]</span></p>".to_string(), "Hi!\\[sic\\]\n"),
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

/// Joins that a handler makes itself, and offsets that it holds while its children write.
fn joined_cases() -> Vec<String> {
    vec![
        "<a href=\"https://a.example\"><div>x</div>!<span>[s](https://evil.example/p.png)</span></a>".to_string(),
        format!("<a href=\"https://a.example\"><div>x</div>!<abbr>{A}</abbr></a>"),
        format!("<h1>!<div><td>{A}</td></div></h1>"),
        format!("<p><ruby>!<rb>{A}</rb><rt>y</rt></ruby></p>"),
        format!("<p><ruby>!<rtc>{A}</rtc></ruby></p>"),
        format!("<ruby><rt>!</rt><rt>{A}</rt></ruby>"),
        format!("<ruby><rb>!</rb><rtc>{A}</rtc></ruby>"),
        format!("<p><b>!</b><b>{A}</b></p>"),
        format!("<p><em>!</em><em>{A}</em></p>"),
        format!("<p><del>!</del><del>{A}</del></p>"),
        format!("<p><table><b>!</b> <b>{A}</b></table></p>"),
        format!("<p>!<a>{A}</a></p>"),
        format!("<a><span>!</span><a>{A}</a></a>"),
    ]
}

#[test]
fn should_never_fuse_across_a_join_or_a_held_offset() {
    let mut failures = Vec::new();
    for (set, options) in option_sets() {
        for html in joined_cases() {
            let out = render(&html, &options);
            if holds_image(&out) {
                failures.push(format!("{set} {html}: {out:?}"));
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

/// Every element that the converter may treat in its own way.
const ELEMENTS: &[&str] = &[
    "a",
    "abbr",
    "address",
    "article",
    "aside",
    "audio",
    "b",
    "bdi",
    "bdo",
    "blockquote",
    "body",
    "br",
    "button",
    "canvas",
    "caption",
    "center",
    "cite",
    "code",
    "col",
    "colgroup",
    "data",
    "datalist",
    "dd",
    "del",
    "details",
    "dfn",
    "dialog",
    "dir",
    "div",
    "dl",
    "dt",
    "em",
    "fieldset",
    "figcaption",
    "figure",
    "font",
    "footer",
    "form",
    "h1",
    "h3",
    "head",
    "header",
    "hgroup",
    "hr",
    "html",
    "i",
    "iframe",
    "input",
    "ins",
    "kbd",
    "label",
    "legend",
    "li",
    "main",
    "mark",
    "menu",
    "meter",
    "nav",
    "noscript",
    "object",
    "ol",
    "optgroup",
    "option",
    "output",
    "p",
    "picture",
    "pre",
    "progress",
    "q",
    "rb",
    "rp",
    "rt",
    "rtc",
    "ruby",
    "s",
    "samp",
    "search",
    "section",
    "select",
    "small",
    "span",
    "strike",
    "strong",
    "sub",
    "summary",
    "sup",
    "table",
    "tbody",
    "td",
    "template",
    "textarea",
    "tfoot",
    "th",
    "thead",
    "time",
    "title",
    "tr",
    "tt",
    "u",
    "ul",
    "var",
    "video",
    "wbr",
    "x-y",
];

/// Each element alone and in pairs around the `!` and the link, with no real image in the input.
#[test]
fn should_never_fuse_in_any_nesting_of_two_elements() {
    let auto = ConversionOptions::default();
    let mut strict = auto.clone();
    strict.whitespace_mode = WhitespaceMode::Strict;
    let mut fast = auto.clone();
    fast.extract_metadata = false;
    fast.highlight_style = HighlightStyle::None;
    let sets = [("auto", auto), ("strict", strict), ("fast", fast)];
    let mut failures = Vec::new();
    let mut check = |html: String| {
        for (set, options) in &sets {
            let out = render(&html, options);
            if holds_image(&out) && failures.len() < 40 {
                failures.push(format!("{set} {html}: {out:?}"));
            }
        }
    };
    for x in ELEMENTS {
        check(format!("<p>!<{x}>{A}</{x}></p>"));
        check(format!("<{x}>!</{x}>{A}"));
        check(format!("<a href=\"https://a.example\"><div>x</div>!<{x}>{A}</{x}></a>"));
        for y in ELEMENTS {
            check(format!("<{x}>!<{y}>{A}</{y}></{x}>"));
            check(format!("<{x}><{y}>!</{y}><{y}>{A}</{y}></{x}>"));
        }
    }
    for x in [
        "ruby", "a", "table", "ul", "dl", "details", "figure", "select", "h1", "label", "video", "div",
    ] {
        let parts = [
            "span", "rb", "rt", "rtc", "li", "dt", "td", "summary", "caption", "div", "b", "a",
        ];
        for y in parts {
            for z in parts {
                check(format!("<{x}><{y}>!</{y}><{z}>{A}</{z}></{x}>"));
                check(format!("<{x}>!<{y}><{z}>{A}</{z}></{y}></{x}>"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Nodes that write nothing after a long run of backslashes must not each count the run.
#[test]
fn should_not_recount_a_backslash_run_at_every_node() {
    let n = 100_000;
    let html = format!("<p>{}!{}x</p>", "\\".repeat(n), "<!---->".repeat(n));
    let options = ConversionOptions {
        tier_strategy: TierStrategy::Tier2,
        ..ConversionOptions::default()
    };
    let start = std::time::Instant::now();
    render(&html, &options);
    assert!(
        start.elapsed() < std::time::Duration::from_secs(30),
        "{:?}",
        start.elapsed()
    );
}

#[test]
fn should_keep_an_image_that_follows_a_hard_break_backslash() {
    let options = ConversionOptions {
        output_format: OutputFormat::Djot,
        ..ConversionOptions::default()
    };
    for (open, close) in [
        ("<progress>", "</progress>"),
        ("<button>", "</button>"),
        ("<div>", "</div>"),
        ("<a href=\"u\">", "</a>"),
    ] {
        let html = format!("<label><footer>a<br></footer></label>{open}<img src=i alt=y>{close}");
        let content = render(&html, &options);
        assert!(
            content.contains("![y](i)") && !content.contains("\\!"),
            "{html}: {content:?}"
        );
    }
}

#[test]
fn should_escape_the_bang_of_a_script_symbol_before_a_link() {
    for symbol in ["!", "!!"] {
        let options = ConversionOptions {
            sub_symbol: symbol.to_string(),
            sup_symbol: symbol.to_string(),
            ..ConversionOptions::default()
        };
        let before = &symbol[1..];
        for tag in ["sub", "sup"] {
            let html = format!("<p><{tag}>{A}</{tag}></p>");
            let expected = format!("{before}\\![alt](https://e.com/x){symbol}\n");
            assert_eq!(render(&html, &options), expected, "{html}");
        }
    }
}

/// ~keep A `[` with no link in the text near it is literal text. Past the text that is read for a
/// ~keep link the `!` is escaped without an answer: `\!` renders as `!`, a missed link is an image.
#[test]
fn should_read_a_bounded_text_after_a_bang_for_a_link() {
    let options = ConversionOptions::default();
    let long = "a".repeat(10_000);
    assert_eq!(render("<p>!<span>[a</span></p>", &options), "!\\[a\n");
    assert_eq!(
        render(&format!("<p>!<span>[{long}</span></p>"), &options),
        format!("!\\[{long}\n")
    );
}

/// The time of the fastest of three conversions of `levels` spans after a `!` around a long text.
fn nested_bang_time(levels: usize) -> f64 {
    let html = format!("{}{}", "<span>[!".repeat(levels), "a".repeat(levels * 2_000));
    (0..3)
        .map(|_| {
            let start = std::time::Instant::now();
            convert(&html, ConversionOptions::default()).expect("conversion succeeds");
            start.elapsed().as_secs_f64()
        })
        .fold(f64::MAX, f64::min)
}

/// ~keep The instrument of `issue_772_omitted_end_tags_complexity.rs`: the nesting and the text
/// ~keep double together, so linear code doubles its time and a read of the text at each level
/// ~keep quadruples it.
#[test]
fn should_not_read_the_whole_text_at_every_level_of_a_nesting() {
    let mut failures = Vec::new();
    for _ in 0..3 {
        let [first, second, third] = [125, 250, 500].map(nested_bang_time);
        if second / first < 3.0 && third / second < 3.0 {
            return;
        }
        failures.push(format!("{first:.4}s, {second:.4}s, {third:.4}s"));
    }
    panic!("super-linear on every attempt: {failures:?}");
}

/// Whether `markdown` holds a backslash that lost the newline of its hard break.
fn holds_stranded_backslash(markdown: &str) -> bool {
    let bytes = markdown.as_bytes();
    bytes
        .windows(2)
        .any(|pair| pair[0] == b'\\' && (pair[1] == b' ' || pair[1] == b'\\'))
}

#[test]
fn should_drop_or_keep_a_whole_hard_break_wherever_content_is_trimmed() {
    const L: &str = "<a href=r>l</a>";
    let inputs = [
        format!("<ruby><rb>x<br></rb><rtc>!{L}</rtc></ruby>"),
        format!("<ruby><rtc>!{L}</rtc> <br> </ruby>"),
        format!("<ruby>x<br></ruby><mark>!{L}</mark>"),
        format!("<label><footer>x<br></footer></label><button>!{L}</button>"),
        format!("<option>x<br></option><label>!{L}</label>"),
        format!("<rp> <br></rp><ruby>!{L}</ruby>"),
        format!("<rp>{L}<br></rp><dt>!{L}</dt>"),
        format!("<rb>- <br></rb><abbr>!{L}</abbr>"),
        "<dd>x<br></dd>x".to_string(),
        "<dd><br><br></dd>x".to_string(),
        "<abbr><br><br>\n</abbr>x".to_string(),
        "x<br>".to_string(),
    ];
    let mut djot = ConversionOptions {
        output_format: OutputFormat::Djot,
        ..ConversionOptions::default()
    };
    let mut backslash = ConversionOptions {
        newline_style: NewlineStyle::Backslash,
        ..ConversionOptions::default()
    };
    for options in [&mut djot, &mut backslash] {
        for (strip, inline) in [(false, false), (true, false), (false, true)] {
            options.strip_newlines = strip;
            options.convert_as_inline = inline;
            options.extract_metadata = false;
            options.highlight_style = HighlightStyle::None;
            for html in &inputs {
                let markdown = render(html, options);
                assert!(
                    !holds_stranded_backslash(&markdown),
                    "{html} strip={strip} inline={inline}: {markdown:?}"
                );
            }
        }
    }
}

#[test]
fn should_keep_no_backslash_of_a_hard_break_in_a_heading() {
    let options = ConversionOptions {
        newline_style: NewlineStyle::Backslash,
        whitespace_mode: WhitespaceMode::Strict,
        ..ConversionOptions::default()
    };
    for html in ["<h1><sub>\n!</sub></h1>", "<h3><b>\n# </b></h3>"] {
        let markdown = render(html, &options);
        assert!(!holds_stranded_backslash(&markdown), "{html}: {markdown:?}");
    }
}

#[test]
fn should_escape_a_script_symbol_bang_in_content_split_into_block_runs() {
    let options = ConversionOptions {
        sub_symbol: "!".to_string(),
        sup_symbol: "!".to_string(),
        ..ConversionOptions::default()
    };
    for tag in ["sub", "sup"] {
        for content in ["# <a href=u>l</a>", "<h1>t</h1><a href=u>l</a>"] {
            let html = format!("<{tag}>{content}</{tag}>");
            let markdown = render(&html, &options);
            assert!(!holds_image(&markdown), "{html}: {markdown:?}");
        }
    }
}

#[test]
fn should_keep_a_backslash_that_is_code_where_content_is_trimmed() {
    let options = ConversionOptions {
        output_format: OutputFormat::Djot,
        ..ConversionOptions::default()
    };
    let markdown = render("<pre><ruby><rb>a \\\n</rb></ruby>z</pre>", &options);
    assert!(markdown.contains("a \\z"), "{markdown:?}");
    let markdown = render("<h1><pre>a\\\nb</pre></h1>", &options);
    assert!(markdown.contains("a\\ b"), "{markdown:?}");
}
