//! The memory of a conversion does not grow with the nesting depth times the content.
//!
//! Every element that the converter knows is nested in itself around a run of text, and the peak of
//! the heap must stay a small multiple of the input. The names come from the sources of the
//! converter, so an element that it learns is covered without an edit here.
//!
//! This binary holds one test: the allocator counts the whole process.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use html_to_markdown_rs::visitor::HtmlVisitor;
use html_to_markdown_rs::{ConversionOptions, OutputFormat, convert};
use peak_alloc::PeakAlloc;

#[global_allocator]
static ALLOCATOR: PeakAlloc = PeakAlloc;

const DEPTH: usize = 100;
const WORDS: usize = 2_000;
/// The largest peak, as a multiple of the length of the input.
const MAX_AMPLIFICATION: usize = 175;
const PARAGRAPHS: usize = 200;

/// The sources that name the elements the converter handles.
const DISPATCH_SOURCES: [&str; 2] = [
    include_str!("../src/converter/main_dispatch.rs"),
    include_str!("../src/converter/tier1/tags.rs"),
];

/// Elements that no source above names.
const OTHER_ELEMENTS: &str = "acronym applet big dir frame frameset listing marquee math mrow mi nobr object \
    plaintext semantics annotation g text foreignObject x-unknown";

/// What each element is nested with. An end tag closes many elements before a second one opens,
/// so the element is also separated from itself by a block, an object and a table.
const SEPARATORS: [&str; 4] = ["", ">div", ">object", ">table>tr>td"];

const GROUPS: &[&str] = &[
    "table>td",
    "table>tr>td",
    "table>tr>th",
    "table>thead>tr>th",
    "table>caption",
    "table>caption>table>tr>td",
    "table>tr>td>a",
    "table>tr>td>blockquote",
    "table>tr>td>ul>li",
    "table>tr>td>p",
    "table>tr>td>h1",
    "table>tr>td>pre",
    "table>tr>td>figure>figcaption",
    "blockquote>table>tr>td",
    "blockquote>p",
    "ul>li",
    "ul>li>table>tr>td",
    "ol>li",
    "menu>li",
    "dl>dt",
    "dl>dd",
    "ruby>rt",
    "ruby>rtc",
    "select>option",
    "select>optgroup>option",
    "datalist>option",
    "details>summary",
    "figure>figcaption",
    "fieldset>legend",
    "video>source",
    "math>semantics>annotation",
    "svg>foreignObject>div",
    "a>div",
    "a>object",
];

#[derive(Debug)]
struct Observer;

impl HtmlVisitor for Observer {}

/// The names that the dispatch sources quote, which holds every element they match on.
fn elements() -> BTreeSet<&'static str> {
    let quoted = DISPATCH_SOURCES
        .iter()
        .flat_map(|source| source.split('"').skip(1).step_by(2));
    quoted
        .chain(OTHER_ELEMENTS.split_whitespace())
        .filter(|name| {
            name.starts_with(|first: char| first.is_ascii_lowercase())
                && name.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
        })
        .collect()
}

fn document(group: &str, depth: usize, body: &str) -> String {
    let tags: Vec<&str> = group.split('>').collect();
    let attributes = |tag: &str| match tag {
        "a" => r#" href="https://example.com/page""#,
        "img" => r#" src="image.png" alt="image""#,
        "abbr" => r#" title="title""#,
        "blockquote" | "q" => r#" cite="https://example.com/source""#,
        _ => "",
    };
    let open: String = tags.iter().flat_map(|tag| ["<", tag, attributes(tag), ">"]).collect();
    let close: String = tags.iter().rev().flat_map(|tag| ["</", tag, ">"]).collect();
    format!("{}{body}{}", open.repeat(depth), close.repeat(depth))
}

fn modes() -> Vec<(&'static str, ConversionOptions)> {
    let default = ConversionOptions::default;
    vec![
        ("default", default()),
        (
            "plain",
            ConversionOptions {
                output_format: OutputFormat::Plain,
                ..default()
            },
        ),
        (
            "djot",
            ConversionOptions {
                output_format: OutputFormat::Djot,
                ..default()
            },
        ),
        (
            "structure",
            ConversionOptions {
                include_document_structure: true,
                ..default()
            },
        ),
        (
            "all",
            ConversionOptions {
                include_document_structure: true,
                extract_images: true,
                capture_svg: true,
                wrap: true,
                include_blockquote_citations: true,
                preserve_links_in_pre: true,
                base_url: Some("https://example.com/".to_owned()),
                visitor: Some(Arc::new(Mutex::new(Observer))),
                ..default()
            },
        ),
    ]
}

/// The cases whose output for many paragraphs still grows when the depth doubles. An element that
/// adds a marker to each paragraph, with no limit, writes nearly twice as much.
fn cases_with_output_growing_with_depth(groups: &[String]) -> Vec<String> {
    let body = "<p>word</p>".repeat(PARAGRAPHS);
    let output_length = |group: &str, depth: usize| {
        let result = convert(&document(group, depth, &body), None).expect("conversion succeeds");
        result.content.map_or(0, |content| content.len())
    };
    groups
        .iter()
        .filter_map(|group| {
            let shallow = output_length(group, DEPTH);
            let deep = output_length(group, 2 * DEPTH);
            // ~keep A few elements, such as `<q>`, write a mark of their own at every level.
            (deep > shallow * 3 / 2 + body.len()).then(|| format!("{group}: {shallow} to {deep} bytes of output"))
        })
        .collect()
}

#[test]
fn should_keep_the_heap_and_the_output_bounded_for_every_nested_element() {
    let elements = elements();
    for known in ["a", "blockquote", "h1", "li", "p", "pre", "table", "td"] {
        assert!(elements.contains(known), "the sources name <{known}>");
    }
    let nested_in_itself = elements
        .iter()
        .flat_map(|element| SEPARATORS.iter().map(move |separator| format!("{element}{separator}")));
    let groups: Vec<String> = nested_in_itself.chain(GROUPS.iter().map(ToString::to_string)).collect();
    assert!(groups.len() > 500, "{} cases", groups.len());

    let words = "word ".repeat(WORDS);
    let mut over = cases_with_output_growing_with_depth(&groups);
    for group in &groups {
        let html = document(group, DEPTH, &words);
        for (mode, options) in modes() {
            let before = ALLOCATOR.current_usage();
            ALLOCATOR.reset_peak_usage();
            let result = convert(&html, Some(options));
            let peak = ALLOCATOR.peak_usage().saturating_sub(before);
            drop(result);
            if peak > MAX_AMPLIFICATION * html.len() {
                over.push(format!("{group} ({mode}): {} times the input", peak / html.len()));
            }
        }
    }

    assert!(
        over.is_empty(),
        "{} cases over the limit:\n{}",
        over.len(),
        over.join("\n")
    );
}
