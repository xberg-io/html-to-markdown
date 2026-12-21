//! Issue #1016: `result.tables` is populated on every conversion, without
//! `include_document_structure`, and carries header and script annotations.

#![allow(missing_docs)]

use html_to_markdown_rs::options::{CodeBlockStyle, HighlightStyle};
use html_to_markdown_rs::types::{AnnotationKind, GridCell, TableGrid};
use html_to_markdown_rs::{ConversionOptions, OutputFormat, TierStrategy, convert, convert_compact};

fn cell(grid: &TableGrid, row: u32, col: u32) -> &GridCell {
    grid.cells
        .iter()
        .find(|cell| cell.row == row && cell.col == col)
        .expect("the cell should be in the grid")
}

const fn header_table() -> &'static str {
    "<table><thead><tr><td>H<sub>2</sub></td><td>B<sup>2</sup></td></tr></thead>\
     <tbody><tr><td>1</td><td>2</td></tr></tbody></table>"
}

#[test]
fn should_report_headers_and_annotations_without_document_structure() {
    let result = convert(header_table(), None).expect("conversion should succeed");

    assert!(result.document.is_none(), "the document tree stays opt-in");
    assert_eq!(result.tables.len(), 1, "the table is extracted on a plain conversion");
    let grid = &result.tables[0].grid;

    assert!(cell(grid, 0, 0).is_header, "a <td> inside <thead> is a header cell");
    assert!(cell(grid, 0, 1).is_header, "a <td> inside <thead> is a header cell");
    assert!(!cell(grid, 1, 0).is_header, "a body <td> is not a header cell");
    assert!(
        !cell(grid, 0, 0).inferred_header,
        "an explicit <thead> is not an inference"
    );
    assert!(!cell(grid, 1, 0).inferred_header);

    let header = cell(grid, 0, 0);
    assert_eq!(header.text, "H2");
    assert!(
        header
            .annotations
            .iter()
            .any(|annotation| annotation.kind == AnnotationKind::Subscript),
        "the subscript annotation is reported on the cell"
    );
    let header = cell(grid, 0, 1);
    assert_eq!(header.text, "B2");
    assert!(
        header
            .annotations
            .iter()
            .any(|annotation| annotation.kind == AnnotationKind::Superscript),
        "the superscript annotation is reported on the cell"
    );
}

#[test]
fn should_mark_an_inferred_header_row_on_a_plain_conversion() {
    let html = "<table><tr><td>a</td><td>b</td></tr><tr><td>1</td><td>2</td></tr></table>";
    let result = convert(html, None).expect("conversion should succeed");

    let grid = &result.tables[0].grid;
    assert!(
        !cell(grid, 0, 0).is_header,
        "a <td> outside <thead> is not a header cell"
    );
    assert!(
        cell(grid, 0, 0).inferred_header,
        "the first row is the inferred header row"
    );
    assert!(!cell(grid, 1, 0).inferred_header);
}

#[test]
fn should_extract_tables_in_every_output_format() {
    for output_format in [OutputFormat::Markdown, OutputFormat::Djot, OutputFormat::Plain] {
        let result = convert(
            header_table(),
            ConversionOptions {
                output_format,
                ..ConversionOptions::default()
            },
        )
        .expect("conversion should succeed");

        assert_eq!(result.tables.len(), 1, "{output_format:?}");
        let grid = &result.tables[0].grid;
        assert!(cell(grid, 0, 0).is_header, "{output_format:?}");
        assert_eq!(cell(grid, 0, 0).text, "H2", "{output_format:?}");
    }
}

#[test]
fn should_route_tables_to_tier2_under_auto() {
    let options = ConversionOptions {
        extract_metadata: false,
        code_block_style: CodeBlockStyle::Indented,
        highlight_style: HighlightStyle::None,
        tier_strategy: TierStrategy::Auto,
        ..ConversionOptions::default()
    };
    let result = convert(header_table(), Some(options)).expect("conversion should succeed");

    assert_eq!(result.tables.len(), 1, "auto routing extracts tables");
}

#[test]
fn should_extract_tables_from_compact_conversion_without_document_structure() {
    let result = convert_compact(header_table(), None).expect("conversion should succeed");

    assert!(result.document.is_none(), "the compact tree stays opt-in");
    assert_eq!(result.tables.len(), 1);
    assert!(cell(&result.tables[0].grid, 0, 0).is_header);
}

#[test]
fn should_keep_nested_tables_in_document_order_without_document_structure() {
    let html = "<table><tr><td>outer<table><tr><td>inner</td></tr></table></td><td>z</td></tr></table>";
    let result = convert(html, None).expect("conversion should succeed");

    assert_eq!(result.tables.len(), 2, "both tables are reported once");
    assert!(result.tables[0].grid.cells.iter().any(|cell| cell.text == "outer"));
    assert!(result.tables[1].grid.cells.iter().any(|cell| cell.text == "inner"));
    assert_eq!(
        result.tables[0]
            .grid
            .cells
            .iter()
            .find(|cell| cell.text == "z")
            .map(|cell| cell.col),
        Some(1),
        "the outer table keeps its second column"
    );
}
