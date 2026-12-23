//! Issue #1017: escaping the `!` before a link must not move where an enclosing element starts.

#![cfg(feature = "visitor")]

use std::sync::{Arc, Mutex};

use html_to_markdown_rs::visitor::{HtmlVisitor, NodeContext, VisitResult};
use html_to_markdown_rs::{ConversionOptions, ConversionResult, convert};

/// What the end callback of the elements with the name `tag` answers.
#[derive(Debug, Clone, Copy)]
enum Answer {
    Continue,
    Skip,
    Custom,
    Echo,
}

#[derive(Debug)]
struct EndVisitor {
    tag: &'static str,
    answer: Answer,
    seen: Arc<Mutex<Vec<String>>>,
}

impl HtmlVisitor for EndVisitor {
    fn visit_element_end(&mut self, ctx: &NodeContext<'_>, output: &str) -> VisitResult {
        if ctx.tag_name != self.tag {
            return VisitResult::Continue;
        }
        self.seen.lock().unwrap().push(output.to_string());
        match self.answer {
            Answer::Continue => VisitResult::Continue,
            Answer::Skip => VisitResult::Skip,
            Answer::Custom => VisitResult::Custom("R".to_string()),
            Answer::Echo => VisitResult::Custom(output.to_string()),
        }
    }
}

fn run(html: &str, tag: &'static str, answer: Answer, structure: bool) -> (ConversionResult, Vec<String>) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let visitor = EndVisitor {
        tag,
        answer,
        seen: Arc::clone(&seen),
    };
    let options = ConversionOptions {
        visitor: Some(Arc::new(Mutex::new(visitor))),
        include_document_structure: structure,
        ..ConversionOptions::default()
    };
    let result = convert(html, Some(options)).unwrap();
    let seen = seen.lock().unwrap().clone();
    (result, seen)
}

/// The input, and the element whose end callback answers.
const WRAPPED: &[(&str, &str)] = &[
    ("<p>Hi!<span><a href=\"u\">x</a></span></p>", "span"),
    ("<p>Hi!<span><a href=\"u\">x</a></span></p>", "a"),
    ("<p>Hi!<span><font><a href=\"u\">x</a></font></span></p>", "span"),
    ("<p>Hi!<span><font><a href=\"u\">x</a></font></span></p>", "font"),
    ("<p>Hi!<x-y><a href=\"u\">x</a></x-y></p>", "x-y"),
    ("<p>Hi!<abbr><a href=\"u\">x</a></abbr></p>", "abbr"),
    ("<p>Hi!<label><a href=\"u\">x</a></label></p>", "label"),
    ("<p><span>Hi!</span><span><a href=\"u\">x</a></span></p>", "a"),
    (
        "<p>Hi!<span><ruby><rb><a href=\"u\">x</a></rb></ruby></span></p>",
        "span",
    ),
    (
        "<p>Hi!<span><ruby><rb><a href=\"u\">x</a></rb></ruby></span></p>",
        "ruby",
    ),
    ("<p>Hi!<font><span></span><a href=\"u\">x</a></font></p>", "font"),
    ("<div>Hi!<td><a href=\"u\">x</a></td></div>", "td"),
    ("<div>Hi!<th><span><a href=\"u\">x</a></span></th></div>", "th"),
];

#[test]
fn should_keep_the_start_of_every_enclosing_element() {
    let mut failures = Vec::new();
    for &(html, tag) in WRAPPED {
        for (answer, expected) in [
            (Answer::Continue, "Hi\\![x](u)\n"),
            (Answer::Skip, "Hi!\n"),
            (Answer::Custom, "Hi!R\n"),
            (Answer::Echo, "Hi\\![x](u)\n"),
        ] {
            let (result, seen) = run(html, tag, answer, false);
            let content = result.content.unwrap_or_default();
            // The second `span` of the split case is the one that holds the link.
            let last = seen.last().map(String::as_str);
            if content != expected || last != Some("[x](u)") {
                failures.push(format!("{answer:?} <{tag}> {html}: {content:?}, callback got {last:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[cfg(feature = "serde")]
#[test]
fn should_record_the_replacement_of_a_wrapper_in_the_document_structure() {
    let html = "<h2>Hi!<span><a href=\"u\">x</a></span></h2>";
    for (answer, expected) in [
        (Answer::Custom, "Hi!R"),
        (Answer::Skip, "Hi!"),
        (Answer::Echo, "Hi![x](u)"),
    ] {
        let (result, _) = run(html, "span", answer, true);
        let document = serde_json::to_string(&result.document).unwrap();
        assert!(
            document.contains(&format!("\"text\":\"{expected}\"")),
            "{answer:?}: {document}"
        );
    }
}

/// Offsets that a conversion keeps for a buffer follow the escape.
#[test]
fn should_keep_the_line_breaks_of_a_cell_after_an_escape() {
    for br_in_tables in [false, true] {
        let cell = |mark: char| {
            let html =
                format!("<table><tr><td>{mark}<span><a href=\"u\">x</a><pre>a\nb<br>c</pre></span></td></tr></table>");
            let options = ConversionOptions {
                br_in_tables,
                ..ConversionOptions::default()
            };
            let content = convert(&html, Some(options)).unwrap().content.unwrap_or_default();
            content.lines().next().unwrap_or_default().to_string()
        };
        // The delimiter row is as wide as the cell, so only the content row is compared.
        let plain = cell('?').replace('?', "\\!");
        assert_eq!(cell('!'), plain, "br_in_tables: {br_in_tables}");
    }
}
