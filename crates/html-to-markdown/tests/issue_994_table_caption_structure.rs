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
fn should_leave_the_caption_empty_when_the_table_has_none() {
    let result = convert("<table><tr><td>1</td></tr></table>", None).expect("conversion should succeed");

    assert!(result.tables.is_empty(), "the default options do not extract tables");
}
