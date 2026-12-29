//! Page text must not open a block where the converter writes it at the start of a line.
#![allow(clippy::unwrap_used)]

use comrak::nodes::NodeValue;
use html_to_markdown_rs::{
    ConversionOptions, InlineDataMedia, OutputFormat, PreprocessingOptions, PreprocessingPreset, TierStrategy,
    WhitespaceMode, convert,
};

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

/// Elements around a marker: each writes marks, or none because `strip_tags` names it.
const WRAPPERS: [&str; 14] = [
    "b", "strong", "em", "i", "s", "del", "var", "dfn", "code", "kbd", "samp", "q", "a", "span",
];

/// Markers that the marks around them can complete, and one of each kind of block.
const WRAPPED_MARKERS: [&str; 10] = ["-", "--", "---", "- - -", "- x", "# x", "> x", "1. x", "::: x", "| x"];

fn render_stripped(html: &str, format: OutputFormat, stripped: &str) -> String {
    let options = ConversionOptions {
        output_format: format,
        strip_tags: vec![stripped.to_string()],
        ..Default::default()
    };
    convert(html, Some(options)).unwrap().content.unwrap_or_default()
}

#[test]
fn should_add_no_block_where_an_element_stands_around_a_marker() {
    let mut cases = 0;
    let mut failures = Vec::new();
    for (format, blocks) in [
        (OutputFormat::Djot, djot_blocks as fn(&str) -> Vec<&'static str>),
        (OutputFormat::Markdown, markdown_blocks),
    ] {
        for (tag, marker) in WRAPPERS
            .iter()
            .flat_map(|tag| WRAPPED_MARKERS.map(|marker| (tag, marker)))
        {
            let marker = marker.replace('>', "&gt;");
            for (container, shape) in [("<p>{}</p>", "m"), ("<div>{}</div>", "br")] {
                let inner = if shape == "br" {
                    format!("a<br>{marker}")
                } else {
                    marker.clone()
                };
                let neutral = if shape == "br" { "a<br>Z" } else { "Z" };
                let attributes = if *tag == "a" { " href=\"u\"" } else { "" };
                let html = container.replace("{}", &format!("<{tag}{attributes}>{inner}</{tag}>"));
                let plain = container.replace("{}", &format!("<{tag}{attributes}>{neutral}</{tag}>"));
                for stripped in ["", tag] {
                    let output = render_stripped(&html, format, stripped);
                    let expected = render_stripped(&plain, format, stripped);
                    cases += 1;
                    if blocks(&output) != blocks(&expected) {
                        failures.push(format!("{html:?} strip={stripped:?} -> {output:?}"));
                    }
                }
            }
        }
    }
    assert_eq!(cases, 2 * WRAPPERS.len() * WRAPPED_MARKERS.len() * 2 * 2);
    assert!(
        failures.is_empty(),
        "{} of {cases} failed:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn should_add_no_block_where_a_source_line_end_follows_an_object_or_indentation() {
    let objects = [
        "",
        r#"<video src="v"></video>"#,
        r#"<audio src="a"></audio>"#,
        r#"<iframe src="f"></iframe>"#,
        r#"<img src="i" alt="i">"#,
        "<input>",
        "<svg></svg>",
        "<math></math>",
    ];
    let separators = [
        String::new(),
        "\n".to_string(),
        format!("\n{}", " ".repeat(70)),
        " ".repeat(300),
    ];
    let mut cases = 0;
    let mut failures = Vec::new();
    for (format, blocks) in [
        (OutputFormat::Djot, djot_blocks as fn(&str) -> Vec<&'static str>),
        (OutputFormat::Markdown, markdown_blocks),
    ] {
        for (object, separator) in objects
            .iter()
            .flat_map(|object| separators.iter().map(move |gap| (object, gap)))
        {
            for marker in ["# x", "- x", "2. x", "&gt; x", "---"] {
                let html = format!("<div>{object}{separator}<span>{marker}</span></div>");
                let neutral = format!("<div>{object}{separator}<span>Z</span></div>");
                let output = render(&html, format, TierStrategy::Auto, false);
                let expected = render(&neutral, format, TierStrategy::Auto, false);
                cases += 1;
                if blocks(&output) != blocks(&expected) {
                    failures.push(format!("{html:?} -> {output:?}, expected the shape of {expected:?}"));
                }
            }
        }
    }
    assert_eq!(cases, 2 * objects.len() * separators.len() * 5);
    assert!(
        failures.is_empty(),
        "{} of {cases} failed:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn should_escape_dashes_that_djot_strong_marks_complete_to_a_break() {
    for (html, expected) in [
        ("<p><b>-</b></p>", "*\\-*\n"),
        ("<p><strong>- - -</strong></p>", "*\\- \\- \\-*\n"),
    ] {
        assert_eq!(
            render(html, OutputFormat::Djot, TierStrategy::Auto, false),
            expected,
            "{html}"
        );
    }
}

/// Every tag-like string literal of the converter sources, so that no element is hand-picked.
fn converter_element_names() -> std::collections::BTreeSet<String> {
    let mut names = std::collections::BTreeSet::new();
    let mut pending = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/converter")];
    while let Some(path) = pending.pop() {
        if path.is_dir() {
            pending.extend(std::fs::read_dir(&path).unwrap().map(|entry| entry.unwrap().path()));
            continue;
        }
        let source = std::fs::read_to_string(&path).unwrap();
        names.extend(
            source
                .split('"')
                .filter(|literal| {
                    literal.len() <= 16
                        && literal.starts_with(|c: char| c.is_ascii_lowercase())
                        && literal.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
                })
                .map(str::to_string),
        );
    }
    names
}

fn around_elements(element: &str, text: &str) -> [String; 6] {
    let open = if element == "a" { r#"a href="u""# } else { element };
    let wrapped = format!("<{open}>{text}</{element}>");
    [
        format!("<p>{wrapped}</p>"),
        format!("<ul><li>{wrapped}</li></ul>"),
        format!("<div>a\n\n{wrapped}</div>"),
        format!("<div><{open}>a</{element}>\n<span>{text}</span></div>"),
        format!("<div><{open}>a</{element}>\n\n<span>{text}</span></div>"),
        format!("<p>{wrapped}{wrapped}</p>"),
    ]
}

#[test]
fn should_add_no_block_for_marker_text_in_or_beside_any_element() {
    let elements = converter_element_names();
    assert!(elements.contains("var") && elements.contains("meter") && elements.contains("figcaption"));
    let markers = [
        "-", "--", "- - -", "*", "**", "_", "___", "#", "- x", "&gt; x", "1. x", ":::", "| x |",
    ];
    let mut failures = Vec::new();
    for element in &elements {
        for marker in markers {
            for (html, neutral) in around_elements(element, marker)
                .iter()
                .zip(around_elements(element, "Z"))
            {
                for format in [OutputFormat::Djot, OutputFormat::Markdown] {
                    let blocks = if format == OutputFormat::Djot {
                        djot_blocks
                    } else {
                        markdown_blocks
                    };
                    let output = render(html, format, TierStrategy::Auto, false);
                    let expected = blocks(&render(&neutral, format, TierStrategy::Auto, false));
                    if blocks(&output) != expected {
                        failures.push(format!("{format:?} {html:?} -> {output:?}"));
                    }
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} failures, first {:#?}",
        failures.len(),
        &failures[..failures.len().min(40)]
    );
}

#[test]
fn should_add_no_block_where_an_element_splits_a_marker() {
    let elements = converter_element_names();
    for empty_writer in ["meter", "progress", "output", "textarea", "audio", "video", "iframe"] {
        assert!(elements.contains(empty_writer), "{empty_writer}");
    }
    let shapes = [
        ("<p>1<{e}></{e}>. a</p>", "<p>Zz<{e}></{e}>. a</p>"),
        ("<div>1<{e}> </{e}>. a</div>", "<div>Zz<{e}> </{e}>. a</div>"),
        ("<p>::<{e}></{e}>:</p>", "<p>ab<{e}></{e}>:</p>"),
        ("<div>::<{e}></{e}>:</div>", "<div>ab<{e}></{e}>:</div>"),
        ("<p><{e}>1</{e}>. a</p>", "<p><{e}>Zz</{e}>. a</p>"),
        ("<p>-<{e}><b></b></{e}> a</p>", "<p>Zz<{e}><b></b></{e}> a</p>"),
    ];
    let mut failures = Vec::new();
    for element in &elements {
        for (shape, neutral) in shapes {
            let html = shape.replace("{e}", element);
            for format in [OutputFormat::Djot, OutputFormat::Markdown] {
                let blocks = if format == OutputFormat::Djot {
                    djot_blocks
                } else {
                    markdown_blocks
                };
                let output = render(&html, format, TierStrategy::Auto, false);
                let expected = render(&neutral.replace("{e}", element), format, TierStrategy::Auto, false);
                if blocks(&output) != blocks(&expected) {
                    failures.push(format!("{format:?} {html:?} -> {output:?}"));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} failures, first {:#?}",
        failures.len(),
        &failures[..failures.len().min(40)]
    );
}

#[test]
fn should_escape_a_ruby_annotation_only_where_it_starts_a_line_outside_code() {
    let djot = |html: &str| render(html, OutputFormat::Djot, TierStrategy::Auto, false);
    assert_eq!(djot("<p><code><ruby>A<rt>1</rt></ruby></code></p>"), "`A(1)`\n");
    assert_eq!(djot("<p>x<ruby>漢<rt>li</rt></ruby></p>"), "x漢(li)\n");
    assert_eq!(djot("<p>x<ruby><rt>li</rt></ruby></p>"), "x(li)\n");
    assert_eq!(djot("<p><ruby><rt>a</rt></ruby></p>"), "\\(a)\n");
    assert_eq!(djot("<p><rt>a</rt></p>"), "\\(a)\n");
}

#[test]
fn should_add_no_block_where_a_marker_stands_beside_what_an_element_writes() {
    let cases = [
        ("<p>x<output><br></output># a</p>", ""),
        (
            "<div>x<math display=\"block\"><mfrac><mi></mi><mi></mi></mfrac></math># a</div>",
            "",
        ),
        ("<p><ruby><span><rt>a</rt></span></ruby></p>", ""),
        ("<p><ruby><rt>a</rt></ruby></p>", "ruby"),
        ("<p><title>1</title>. a</p>", "title"),
        ("<p><ruby><rp>1</rp></ruby>. a</p>", "ruby"),
        ("<p><a>-</a> a</p>", ""),
        ("<p><a>#</a> a</p>", ""),
        (r#"<p><a name="s">1.</a> a</p>"#, ""),
        ("<p>::<meter><wbr></meter>:</p>", ""),
        ("<p>::<video><source></video>:</p>", ""),
    ];
    for (html, stripped) in cases {
        let output = render_stripped(html, OutputFormat::Djot, stripped);
        let blocks = djot_blocks(&output);
        assert!(
            !["heading", "list", "div"].iter().any(|block| blocks.contains(block)),
            "{html} -> {output:?}"
        );
    }
}

#[test]
fn should_add_no_block_after_a_task_box_or_between_two_texts() {
    for marker in [
        "# a",
        "- a",
        "1. a",
        "> a",
        ":::",
        "1<!--c-->. a",
        "<span>a</span><span>) b</span>",
    ] {
        let html = format!("<ul><li><input type=\"checkbox\">{marker}</li></ul>");
        let output = render(&html, OutputFormat::Djot, TierStrategy::Auto, false);
        let expected = render(
            "<ul><li><input type=\"checkbox\">zz</li></ul>",
            OutputFormat::Djot,
            TierStrategy::Auto,
            false,
        );
        assert_eq!(djot_blocks(&output), djot_blocks(&expected), "{html} -> {output:?}");
    }
    let cases = [
        ("<ul><li>-<!--c-->-</li></ul>", OutputFormat::Djot, "break"),
        ("<p>*<!--c-->*&nbsp;*</p>", OutputFormat::Djot, "break"),
        ("<p>**<!--c-->&#12;*</p>", OutputFormat::Markdown, "break"),
        ("<p>1<math><mo>.</mo></math> a</p>", OutputFormat::Djot, "list"),
    ];
    for (html, format, block) in cases {
        let output = render(html, format, TierStrategy::Auto, false);
        let blocks = if format == OutputFormat::Djot {
            djot_blocks(&output)
        } else {
            markdown_blocks(&output)
        };
        assert!(!blocks.contains(&block), "{html} -> {output:?}");
    }
}

#[test]
fn should_keep_the_white_space_of_a_stripped_element_after_a_marker() {
    let elements = [
        "datalist", "meter", "option", "output", "progress", "rb", "ruby", "select", "textarea",
    ];
    for element in elements {
        let html = format!("<p>#<{element}> </{element}>a</p>");
        let output = render_stripped(&html, OutputFormat::Djot, element);
        assert!(!djot_blocks(&output).contains(&"heading"), "{html} -> {output:?}");
    }
}

#[test]
fn should_escape_markers_beside_an_element_that_preprocessing_or_stripping_changes() {
    let aggressive = ConversionOptions {
        preprocessing: PreprocessingOptions {
            enabled: true,
            preset: PreprocessingPreset::Aggressive,
            ..Default::default()
        },
        ..Default::default()
    };
    let stripped = ConversionOptions {
        strip_tags: vec!["noscript".to_string()],
        ..Default::default()
    };
    let large_graphic = format!("<p>#<svg>{}</svg> a</p>", "<g></g>".repeat(300));
    let alt_only = ConversionOptions {
        inline_data_media: InlineDataMedia::AltTextOnly,
        ..Default::default()
    };
    let cases = [
        (r#"<p>#<span class="banner">x</span> a</p>"#.to_string(), aggressive),
        ("<p><noscript>1</noscript>. a</p>".to_string(), stripped),
        (large_graphic, alt_only),
    ];
    for (html, options) in cases {
        for format in [OutputFormat::Djot, OutputFormat::Markdown] {
            let options = ConversionOptions {
                output_format: format,
                ..options.clone()
            };
            let output = convert(&html, Some(options)).unwrap().content.unwrap_or_default();
            let blocks = if format == OutputFormat::Djot {
                djot_blocks(&output)
            } else {
                markdown_blocks(&output)
            };
            assert_eq!(blocks, ["paragraph"], "{format:?} {html} -> {output:?}");
        }
    }
}

#[test]
fn should_escape_markers_beside_an_element_that_is_both_dropped_and_stripped() {
    let elements = [
        ("noscript", "<noscript>x</noscript>"),
        ("span", r#"<span class="banner">x</span>"#),
        ("em", r#"<em class="sidebar">x</em>"#),
    ];
    let mut failures = Vec::new();
    for (name, element) in elements {
        for marker in ["#", "-", "&gt;", "1."] {
            for format in [OutputFormat::Djot, OutputFormat::Markdown] {
                let html = format!("<p>{marker}{element} a</p>");
                let options = ConversionOptions {
                    output_format: format,
                    strip_tags: vec![name.to_string()],
                    preprocessing: PreprocessingOptions {
                        enabled: true,
                        preset: PreprocessingPreset::Aggressive,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let output = convert(&html, Some(options)).unwrap().content.unwrap_or_default();
                let blocks = if format == OutputFormat::Djot {
                    djot_blocks(&output)
                } else {
                    markdown_blocks(&output)
                };
                if blocks != ["paragraph"] {
                    failures.push(format!("{format:?} {html:?} -> {output:?}"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// Each page converts to one paragraph in Djot and in Markdown.
fn assert_one_paragraph(cases: &[(&str, ConversionOptions)]) {
    let mut failures = Vec::new();
    for (html, options) in cases {
        for format in [OutputFormat::Djot, OutputFormat::Markdown] {
            let options = ConversionOptions {
                output_format: format,
                ..options.clone()
            };
            let output = convert(html, Some(options)).unwrap().content.unwrap_or_default();
            let blocks = if format == OutputFormat::Djot {
                djot_blocks(&output)
            } else {
                markdown_blocks(&output)
            };
            if blocks != ["paragraph"] {
                failures.push(format!("{format:?} {html:?} -> {output:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn should_escape_markers_joined_past_the_context_budget() {
    let stripped = ConversionOptions {
        strip_tags: vec!["br".to_string()],
        ..Default::default()
    };
    let scripts = format!("<p>1{}. a</p>", "<noscript></noscript>".repeat(257));
    let breaks = format!("<p>1{}. a</p>", "<br>".repeat(257));
    let nested = format!("<p>1<span>{}. a</span></p>", "<br>".repeat(256));
    let comments = format!("<p>1<br>{}. a</p>", "<!---->".repeat(257));
    assert_one_paragraph(&[
        (scripts.as_str(), ConversionOptions::default()),
        (breaks.as_str(), stripped.clone()),
        (nested.as_str(), stripped.clone()),
        (comments.as_str(), stripped),
    ]);
}

#[test]
fn should_escape_markers_that_a_removed_element_joins() {
    let aggressive = ConversionOptions {
        preprocessing: PreprocessingOptions {
            enabled: true,
            preset: PreprocessingPreset::Aggressive,
            ..Default::default()
        },
        ..Default::default()
    };
    let strip = |name: &str, options: &ConversionOptions| ConversionOptions {
        strip_tags: vec![name.to_string()],
        ..options.clone()
    };
    let plain = ConversionOptions::default();
    let strict = ConversionOptions {
        whitespace_mode: WhitespaceMode::Strict,
        ..Default::default()
    };
    let excluded = ConversionOptions {
        exclude_selectors: vec![".banner".to_string()],
        ..Default::default()
    };
    let span = "<p>1\n<span class=\"banner\">x</span>. a</p>";
    let after_span = "<p><span>1</span>\n<span class=\"banner\">x</span>. a</p>";
    let after_comment = "<p>1<!---->\n<span class=\"banner\">x</span>. a</p>";
    assert_one_paragraph(&[
        (after_span, aggressive.clone()),
        (after_span, excluded.clone()),
        (after_comment, aggressive.clone()),
        (after_comment, excluded.clone()),
        (span, aggressive.clone()),
        (span, strip("span", &aggressive)),
        (span, excluded),
        ("<p>1 <span class=\"banner\">x</span>. a</p>", aggressive.clone()),
        ("<p>1<br>. a</p>", strip("br", &plain)),
        ("<p>1\n<br>. a</p>", strip("br", &plain)),
        ("<p>1\n<br>. a</p>", strip("br", &strict)),
        ("<div><span>1\n</span><br>. a</div>", strip("br", &plain)),
        ("<p>1\n<br><abbr>. a</abbr></p>", strip("br", &plain)),
        ("<div>1\n<br class=\"sidebar\">. a</div>", aggressive),
    ]);
}

#[test]
fn should_escape_markers_beside_an_object_that_writes_nothing() {
    let drop_data = ConversionOptions {
        inline_data_media: InlineDataMedia::DropElement,
        ..Default::default()
    };
    let skip = ConversionOptions {
        skip_images: true,
        ..Default::default()
    };
    let strip = |name: &str| ConversionOptions {
        strip_tags: vec![name.to_string()],
        ..Default::default()
    };
    let cases = [
        (r#"<img src="">"#, ConversionOptions::default()),
        (r#"<img alt="">"#, ConversionOptions::default()),
        (r#"<img src="" alt="">"#, ConversionOptions::default()),
        (r#"<input type="checkbox">"#, ConversionOptions::default()),
        (r#"<input type="radio">"#, ConversionOptions::default()),
        (r#"<img src="a.png">"#, skip.clone()),
        (r#"<graphic url="a.png"></graphic>"#, skip.clone()),
        ("<svg></svg>", skip),
        (r#"<img src="a.png">"#, strip("img")),
        ("<svg><title>t</title></svg>", strip("svg")),
        (r#"<input type="checkbox">"#, strip("input")),
        (r#"<img src="data:image/png;base64,AAAA">"#, drop_data.clone()),
        ("<svg></svg>", drop_data),
    ];
    let mut failures = Vec::new();
    for (object, options) in cases {
        for (marker, rest) in [("#", " a"), ("-", " a"), ("&gt;", " a"), ("1.", " a")] {
            for format in [OutputFormat::Djot, OutputFormat::Markdown] {
                let html = format!("<p>{marker}{object}{rest}</p>");
                let options = ConversionOptions {
                    output_format: format,
                    ..options.clone()
                };
                let output = convert(&html, Some(options)).unwrap().content.unwrap_or_default();
                let blocks = if format == OutputFormat::Djot {
                    djot_blocks(&output)
                } else {
                    markdown_blocks(&output)
                };
                if blocks != ["paragraph"] {
                    failures.push(format!("{format:?} {html:?} -> {output:?}"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn should_escape_markers_that_stand_below_a_blank_source_line() {
    let below = |marker: &str| {
        let html = format!("<div>a\n\n<span>{marker}</span></div>");
        render(&html, OutputFormat::Djot, TierStrategy::Auto, false)
    };
    assert_eq!(below("# x"), "a\n\n\\# x\n");
    assert_eq!(below("- x"), "a\n\n\\- x\n");
    assert_eq!(below("&gt; x"), "a\n\n\\> x\n");
}
