//! Issue #990: only `<th>` and `<thead>` cells are header cells; the first-row inference the
//! Markdown header row needs is reported separately as `inferred_header`.

#![allow(missing_docs)]

use html_to_markdown_rs::types::{GridCell, TableGrid, build_document_structure};
use html_to_markdown_rs::{ConversionOptions, convert};

fn convert_grid(html: &str) -> TableGrid {
    let options = ConversionOptions {
        include_document_structure: true,
        ..ConversionOptions::default()
    };
    let result = convert(html, Some(options)).expect("conversion should succeed");
    result.tables.into_iter().next().expect("the input holds a table").grid
}

fn cell(grid: &TableGrid, row: u32, col: u32) -> &GridCell {
    grid.cells
        .iter()
        .find(|cell| cell.row == row && cell.col == col)
        .expect("the cell should be in the grid")
}

#[test]
fn should_not_mark_a_first_row_td_as_a_header_cell() {
    let html = "<table><tr><td>a</td><td>b</td></tr><tr><td>1</td><td>2</td></tr></table>";
    let grid = convert_grid(html);

    assert!(
        !cell(&grid, 0, 0).is_header,
        "a <td> outside <thead> is not a header cell"
    );
    assert!(
        !cell(&grid, 0, 1).is_header,
        "a <td> outside <thead> is not a header cell"
    );
    assert!(
        cell(&grid, 0, 0).inferred_header,
        "the Markdown renderer uses the first row of a headerless table as its header row"
    );
    assert!(
        !cell(&grid, 1, 0).inferred_header,
        "only the first row is inferred as the header row"
    );
}

#[test]
fn should_mark_th_cells_as_header_cells() {
    let html = "<table><tr><th>a</th><th>b</th></tr><tr><td>1</td><td>2</td></tr></table>";
    let grid = convert_grid(html);

    assert!(cell(&grid, 0, 0).is_header);
    assert!(cell(&grid, 0, 1).is_header);
    assert!(!cell(&grid, 1, 0).is_header);
    assert!(
        !cell(&grid, 0, 0).inferred_header,
        "an explicit <th> header row is not an inference"
    );
}

#[test]
fn should_mark_a_td_inside_thead_as_a_header_cell() {
    let html = "<table><thead><tr><td>a</td></tr></thead><tbody><tr><td>1</td></tr></tbody></table>";
    let grid = convert_grid(html);

    assert!(
        cell(&grid, 0, 0).is_header,
        "a cell in <thead> is part of the header row even when it is a <td>"
    );
    assert!(!cell(&grid, 1, 0).is_header);
    assert!(
        !cell(&grid, 1, 0).inferred_header,
        "a <thead> already gives the table its header row"
    );
}

#[test]
fn should_render_the_same_header_row_as_before() {
    let html = "<table><tr><td>a</td><td>b</td></tr><tr><td>1</td><td>2</td></tr></table>";
    let result = convert(html, None).expect("conversion should succeed");

    assert_eq!(
        result.content.as_deref().unwrap_or_default().trim(),
        "| a | b |\n| --- | --- |\n| 1 | 2 |",
        "the Markdown header row still comes from the first row"
    );
}

#[test]
fn should_report_the_same_header_flags_from_the_standalone_builder() {
    let html = "<table><tr><td>a</td></tr><tr><td>1</td></tr></table>";
    let dom =
        html_to_markdown_rs::dom::parse(html, html_to_markdown_rs::dom::ParserOptions).expect("HTML should parse");
    let document = build_document_structure(&dom);

    let grid = document
        .nodes
        .iter()
        .find_map(|node| match &node.content {
            html_to_markdown_rs::types::NodeContent::Table { grid } => Some(grid),
            _ => None,
        })
        .expect("the document holds a table node");

    assert!(!cell(grid, 0, 0).is_header, "the builder must not invent a header cell");
    assert!(cell(grid, 0, 0).inferred_header);
}
