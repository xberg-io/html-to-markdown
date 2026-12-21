//! Issue #994: a table's `<caption>` travels on the table node, in the order the Markdown writes
//! it, instead of arriving as a paragraph after the table.

#![allow(missing_docs)]

use html_to_markdown_rs::types::{AnnotationKind, DocumentStructure, NodeContent, TableGrid, TextAnnotation};
use html_to_markdown_rs::{ConversionOptions, ConversionResult, convert};

const CAPTION_HTML: &str = "<table><caption>Cap <b>x</b></caption><tr><td>1</td></tr></table>";

fn convert_caption() -> ConversionResult {
    let options = ConversionOptions {
        include_document_structure: true,
        ..ConversionOptions::default()
    };
    convert(CAPTION_HTML, Some(options)).expect("conversion should succeed")
}

const fn document(result: &ConversionResult) -> &DocumentStructure {
    result.document.as_ref().expect("the structure should be populated")
}

fn table_grid(document: &DocumentStructure) -> &TableGrid {
    document
        .nodes
        .iter()
        .find_map(|node| match &node.content {
            NodeContent::Table { grid } => Some(grid),
            _ => None,
        })
        .expect("the document holds a table node")
}

#[test]
fn should_carry_the_caption_on_the_table_grid() {
    let result = convert_caption();
    let grid = table_grid(document(&result));

    assert_eq!(
        grid.caption.as_deref(),
        Some("Cap x"),
        "the table node carries its caption text"
    );
    assert_eq!(
        grid.caption_annotations,
        vec![TextAnnotation {
            start: 4,
            end: 5,
            kind: AnnotationKind::Bold,
        }],
        "caption annotations use byte offsets into the caption text"
    );
}

#[test]
fn should_not_leave_a_caption_paragraph_after_the_table() {
    let result = convert_caption();
    let document = document(&result);

    assert_eq!(
        document.nodes.len(),
        1,
        "the caption belongs to the table node, so it is not a node of its own: {:?}",
        document.nodes
    );
    assert!(matches!(document.nodes[0].content, NodeContent::Table { .. }));
}

#[test]
fn should_keep_the_caption_before_the_table_in_the_markdown() {
    let result = convert_caption();

    assert!(
        result.content.as_deref().unwrap_or_default().starts_with("*Cap **x***"),
        "Markdown writes the caption before the table: {:?}",
        result.content
    );
}

#[test]
fn should_expose_the_caption_beside_the_markdown_table_data() {
    let result = convert_caption();

    assert_eq!(result.tables.len(), 1);
    assert_eq!(
        result.tables[0].grid.caption.as_deref(),
        Some("Cap x"),
        "tables[] carries the caption with the table it belongs to"
    );
}

#[test]
fn should_report_the_table_without_a_caption_on_a_plain_conversion() {
    let result = convert("<table><tr><td>1</td></tr></table>", None).expect("conversion should succeed");

    assert_eq!(result.tables.len(), 1, "tables are extracted on every conversion");
    assert_eq!(
        result.tables[0].grid.caption, None,
        "a table with no caption reports none"
    );
    assert!(result.document.is_none(), "the document tree stays opt-in");
}

#[test]
fn should_report_a_caption_on_a_table_with_no_rows() {
    let result = convert(
        "<table><caption>Summary</caption></table>",
        Some(ConversionOptions {
            include_document_structure: true,
            ..ConversionOptions::default()
        }),
    )
    .expect("conversion should succeed");
    let document = document(&result);

    assert_eq!(document.nodes.len(), 1, "the caption is not a node of its own");
    assert_eq!(table_grid(document).caption.as_deref(), Some("Summary"));
    assert_eq!(result.tables.len(), 1);
    assert_eq!(result.tables[0].grid.rows, 0);
    assert!(
        result.content.as_deref().unwrap_or_default().contains("Summary"),
        "the Markdown keeps the caption: {:?}",
        result.content
    );
}

#[cfg(feature = "visitor")]
#[test]
fn should_not_add_visitor_callbacks_when_building_the_grid() {
    use html_to_markdown_rs::visitor::{HtmlVisitor, VisitResult};
    use std::sync::{Arc, Mutex};

    #[derive(Debug)]
    struct CountingLinks(Arc<Mutex<usize>>);
    impl HtmlVisitor for CountingLinks {
        fn visit_link(
            &mut self,
            _ctx: &html_to_markdown_rs::NodeContext<'_>,
            _href: &str,
            _text: &str,
            _title: Option<&str>,
        ) -> VisitResult {
            *self.0.lock().expect("counter") += 1;
            VisitResult::Continue
        }
    }

    let calls = |include_document_structure: bool| {
        let counter = Arc::new(Mutex::new(0));
        let options = ConversionOptions {
            include_document_structure,
            visitor: Some(Arc::new(Mutex::new(CountingLinks(Arc::clone(&counter))))),
            ..ConversionOptions::default()
        };
        convert(
            r#"<table><caption><a href="/cap">Cap</a></caption></table>"#,
            Some(options),
        )
        .expect("conversion should succeed");
        *counter.lock().expect("counter")
    };

    assert_eq!(
        calls(true),
        calls(false),
        "the caption replay must not add visitor callbacks the render pass did not make"
    );
}

#[test]
fn should_record_a_caption_formula_in_the_caption_only() {
    let result = convert(
        "<table><caption><math><mi>x</mi></math></caption><tr><td>A</td></tr></table>",
        Some(ConversionOptions {
            include_document_structure: true,
            ..ConversionOptions::default()
        }),
    )
    .expect("conversion should succeed");
    let document = document(&result);

    assert!(
        !document
            .nodes
            .iter()
            .any(|node| matches!(node.content, NodeContent::Formula { .. })),
        "the caption's formula is not a node of its own: {:?}",
        document.nodes
    );
    let grid = table_grid(document);
    assert_eq!(grid.caption.as_deref(), Some("x"));
    assert_eq!(
        grid.caption_annotations,
        vec![TextAnnotation {
            start: 0,
            end: 1,
            kind: AnnotationKind::Formula {
                mathml: "<math><mi>x</mi></math>".to_string(),
            },
        }],
        "the formula annotates the caption text"
    );
}
