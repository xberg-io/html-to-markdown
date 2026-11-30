//! Issue #992: `underline_symbol` carries `<u>`/`<ins>` through Markdown when the caller opts in,
//! and stays transparent (the default) otherwise.

#![allow(missing_docs)]

use html_to_markdown_rs::types::{AnnotationKind, NodeContent};
use html_to_markdown_rs::{ConversionOptions, convert};

const UNDERLINE_HTML: &str = "<p><u>a</u> <ins>b</ins></p>";

fn convert_with(symbol: &str) -> html_to_markdown_rs::ConversionResult {
    let options = ConversionOptions {
        underline_symbol: symbol.to_string(),
        ..ConversionOptions::default()
    };
    convert(UNDERLINE_HTML, Some(options)).expect("conversion should succeed")
}

fn markdown(result: &html_to_markdown_rs::ConversionResult) -> &str {
    result.content.as_deref().expect("convert populates content")
}

#[test]
fn should_leave_underline_transparent_by_default() {
    assert_eq!(
        markdown(&convert_with("")).trim(),
        "a b",
        "the default keeps the text and drops the underline"
    );
}

#[test]
fn should_wrap_u_and_ins_with_the_configured_symbol() {
    assert_eq!(
        markdown(&convert_with("<u>")).trim(),
        "<u>a</u> <u>b</u>",
        "an HTML symbol opens with itself and closes with its end tag"
    );
}

#[test]
fn should_close_a_raw_html_symbol_with_the_end_tag_of_its_element() {
    assert_eq!(
        markdown(&convert_with(r#"<span class="underline">"#)).trim(),
        r#"<span class="underline">a</span> <span class="underline">b</span>"#,
        "the attributes of the start tag do not leak into the end tag"
    );
}

#[test]
fn should_wrap_with_a_markdown_symbol() {
    assert_eq!(
        markdown(&convert_with("__")).trim(),
        "__a__ __b__",
        "any other symbol closes with the same symbol"
    );
}

#[test]
fn should_annotate_u_and_ins_as_underline_in_the_structure() {
    let options = ConversionOptions {
        include_document_structure: true,
        underline_symbol: "<u>".to_string(),
        ..ConversionOptions::default()
    };
    let result = convert(UNDERLINE_HTML, Some(options)).expect("conversion should succeed");
    let document = result.document.expect("the structure should be populated");
    let paragraph = document
        .nodes
        .iter()
        .find_map(|node| match &node.content {
            NodeContent::Paragraph { text } => Some((text.clone(), node.annotations.clone())),
            _ => None,
        })
        .expect("the document holds a paragraph");

    assert_eq!(paragraph.0, "a b");
    assert_eq!(
        paragraph.1,
        vec![
            html_to_markdown_rs::types::TextAnnotation {
                start: 0,
                end: 1,
                kind: AnnotationKind::Underline,
            },
            html_to_markdown_rs::types::TextAnnotation {
                start: 2,
                end: 3,
                kind: AnnotationKind::Underline,
            },
        ]
    );
}

#[cfg(feature = "visitor")]
#[test]
fn should_ask_the_visitor_about_u_once() {
    use html_to_markdown_rs::visitor::{HtmlVisitor, VisitResult};
    use std::sync::{Arc, Mutex};

    #[derive(Debug)]
    struct CountingVisitor(Arc<Mutex<usize>>);
    impl HtmlVisitor for CountingVisitor {
        fn visit_underline(&mut self, _ctx: &html_to_markdown_rs::NodeContext<'_>, _text: &str) -> VisitResult {
            *self.0.lock().expect("counter") += 1;
            VisitResult::Continue
        }
    }

    let calls = Arc::new(Mutex::new(0));
    let options = ConversionOptions {
        underline_symbol: "<u>".to_string(),
        visitor: Some(Arc::new(Mutex::new(CountingVisitor(Arc::clone(&calls))))),
        ..ConversionOptions::default()
    };
    let result = convert("<p><u>a</u></p>", Some(options)).expect("conversion should succeed");

    assert_eq!(
        *calls.lock().expect("counter"),
        1,
        "<u> must reach the visitor once, not once when it opens and again through <ins>'s closer"
    );
    assert_eq!(result.content.as_deref().unwrap_or_default().trim(), "<u>a</u>");
}
