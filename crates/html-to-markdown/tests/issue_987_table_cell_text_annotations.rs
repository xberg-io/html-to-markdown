//! Issue #987: a `GridCell` carries plain text and inline annotations, and its `content`
//! follows `output_format` instead of always being Markdown.

#![allow(missing_docs)]

use html_to_markdown_rs::types::{AnnotationKind, GridCell, TextAnnotation};
use html_to_markdown_rs::{ConversionOptions, ConversionResult, OutputFormat, convert};

const INLINE_CELL_HTML: &str = concat!(
    "<table><tr><th>V</th></tr><tr><td>",
    "<s>old</s> <code>c</code> <a href=\"/x\">L</a> <u>u</u> <b>b</b> H<sub>2</sub>O",
    "</td></tr></table>"
);

fn convert_tables(html: &str, options: ConversionOptions) -> ConversionResult {
    let result = convert(html, Some(options)).expect("conversion should succeed");
    assert_eq!(result.tables.len(), 1, "the input holds exactly one table");
    result
}

fn data_cell(result: &ConversionResult) -> &GridCell {
    result.tables[0]
        .grid
        .cells
        .iter()
        .find(|cell| cell.row == 1 && cell.col == 0)
        .expect("the data cell should be in the grid")
}

fn options(output_format: OutputFormat) -> ConversionOptions {
    ConversionOptions {
        include_document_structure: true,
        output_format,
        ..ConversionOptions::default()
    }
}

#[test]
fn should_render_cell_content_as_markdown_in_markdown_output() {
    let result = convert_tables(INLINE_CELL_HTML, options(OutputFormat::Markdown));

    assert_eq!(
        data_cell(&result).content,
        "~~old~~ `c` [L](/x) u **b** H2O",
        "Markdown output keeps the Markdown rendering of the cell"
    );
}

#[test]
fn should_render_plain_cell_content_when_the_output_is_plain() {
    let result = convert_tables(INLINE_CELL_HTML, options(OutputFormat::Plain));

    assert_eq!(
        data_cell(&result).content,
        "old c L u b H2O",
        "plain output must not contain Markdown syntax in a cell's content"
    );
    assert!(
        result
            .content
            .as_deref()
            .unwrap_or_default()
            .contains("old c L u b H2O"),
        "the document itself renders plain, so the grid must agree: {:?}",
        result.content
    );
}

#[test]
fn should_expose_plain_text_beside_the_markdown_content() {
    let result = convert_tables(INLINE_CELL_HTML, options(OutputFormat::Markdown));
    let cell = data_cell(&result);

    assert_eq!(
        cell.content, "~~old~~ `c` [L](/x) u **b** H2O",
        "content stays the Markdown rendering"
    );
    assert_eq!(
        cell.text, "old c L u b H2O",
        "text carries the cell's plain text with the inline markup removed"
    );
}

#[test]
fn should_record_an_annotation_for_each_inline_mark_in_a_cell() {
    let result = convert_tables(INLINE_CELL_HTML, options(OutputFormat::Markdown));
    let cell = data_cell(&result);

    let expected = vec![
        TextAnnotation {
            start: 0,
            end: 3,
            kind: AnnotationKind::Strikethrough,
        },
        TextAnnotation {
            start: 4,
            end: 5,
            kind: AnnotationKind::Code,
        },
        TextAnnotation {
            start: 6,
            end: 7,
            kind: AnnotationKind::Link {
                url: "/x".to_string(),
                title: None,
            },
        },
        TextAnnotation {
            start: 8,
            end: 9,
            kind: AnnotationKind::Underline,
        },
        TextAnnotation {
            start: 10,
            end: 11,
            kind: AnnotationKind::Bold,
        },
        TextAnnotation {
            start: 13,
            end: 14,
            kind: AnnotationKind::Subscript,
        },
    ];
    assert_eq!(
        cell.annotations, expected,
        "annotations carry byte offsets into `text`, in source order"
    );
}

#[test]
fn should_keep_a_line_break_in_cell_text() {
    let html = "<table><tr><td>one<br>two</td></tr></table>";
    let result = convert_tables(html, options(OutputFormat::Markdown));
    let cell = result.tables[0]
        .grid
        .cells
        .first()
        .expect("the only cell should be in the grid");

    assert_eq!(
        cell.text, "one\ntwo",
        "a <br> inside a cell is a newline in the plain text"
    );
}

#[test]
fn should_keep_the_structure_path_and_the_grid_in_agreement_for_plain_output() {
    let result = convert_tables(INLINE_CELL_HTML, options(OutputFormat::Plain));
    let cell = data_cell(&result);

    assert_eq!(
        cell.content, cell.text,
        "plain output makes the rendered content and the plain text the same string"
    );
}

#[test]
fn should_keep_a_line_break_from_the_standalone_builder() {
    let html = "<table><tr><td>one<br><b>two</b></td></tr></table>";
    let dom =
        html_to_markdown_rs::dom::parse(html, html_to_markdown_rs::dom::ParserOptions).expect("HTML should parse");
    let document = html_to_markdown_rs::types::build_document_structure(&dom);
    let grid = document
        .nodes
        .iter()
        .find_map(|node| match &node.content {
            html_to_markdown_rs::types::NodeContent::Table { grid } => Some(grid),
            _ => None,
        })
        .expect("the document holds a table node");
    let cell = grid.cells.first().expect("the cell should be in the grid");

    assert_eq!(cell.text, "one\ntwo");
    assert_eq!(
        cell.annotations,
        vec![html_to_markdown_rs::types::TextAnnotation {
            start: 4,
            end: 7,
            kind: AnnotationKind::Bold,
        }],
        "the annotation follows the newline the <br> stands for"
    );
}
