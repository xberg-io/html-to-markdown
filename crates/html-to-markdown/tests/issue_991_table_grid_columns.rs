//! Issue #991: a cell goes to the column after the columns an earlier rowspan occupies, and
//! spans are clamped to the table.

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

fn cell<'a>(grid: &'a TableGrid, text: &str) -> &'a GridCell {
    grid.cells
        .iter()
        .find(|cell| cell.content == text)
        .unwrap_or_else(|| panic!("the grid should hold a cell with {text:?}: {:?}", grid.cells))
}

#[test]
fn should_place_a_cell_past_a_rowspan_from_an_earlier_row() {
    let html = "<table><tr><th rowspan=2>A</th><th>B</th></tr><tr><td>c</td></tr></table>";
    let grid = convert_grid(html);

    assert_eq!((cell(&grid, "A").row, cell(&grid, "A").col), (0, 0));
    assert_eq!((cell(&grid, "B").row, cell(&grid, "B").col), (0, 1));
    assert_eq!(
        (cell(&grid, "c").row, cell(&grid, "c").col),
        (1, 1),
        "the third cell starts after the rowspan A still covers column 0"
    );
}

#[test]
fn should_skip_several_columns_covered_by_rowspans() {
    let html = concat!(
        "<table><tr><td rowspan=2>A</td><td rowspan=2>B</td><td>C</td></tr>",
        "<tr><td>d</td></tr></table>"
    );
    let grid = convert_grid(html);

    assert_eq!((cell(&grid, "C").row, cell(&grid, "C").col), (0, 2));
    assert_eq!(
        (cell(&grid, "d").row, cell(&grid, "d").col),
        (1, 2),
        "the row starts after both covered columns"
    );
}

#[test]
fn should_place_a_cell_after_a_colspan_and_a_rowspan() {
    let html = concat!(
        "<table><tr><td rowspan=2>A</td><td colspan=2>B</td></tr>",
        "<tr><td>c</td></tr></table>"
    );
    let grid = convert_grid(html);

    assert_eq!(cell(&grid, "B").col_span, 2);
    assert_eq!(
        (cell(&grid, "c").row, cell(&grid, "c").col),
        (1, 1),
        "the rowspan covers column 0 and the colspan covers columns 1-2 in row 0"
    );
    assert_eq!(
        grid.cols, 3,
        "the colspan widens the table even though row 1 only fills one cell"
    );
}

#[test]
fn should_clamp_a_rowspan_to_the_table() {
    let html = "<table><tr><td rowspan=5>A</td></tr><tr><td>B</td></tr></table>";
    let grid = convert_grid(html);

    assert_eq!(
        cell(&grid, "A").row_span,
        2,
        "a rowspan cannot reach past the table's last row"
    );
}

#[test]
fn should_allow_a_rowspan_up_to_the_length_of_its_row_group() {
    let mut html = String::from("<table><tbody><tr><td rowspan=1001>A</td></tr>");
    for _ in 0..1000 {
        html.push_str("<tr><td></td></tr>");
    }
    html.push_str("</tbody></table>");
    let grid = convert_grid(&html);

    assert_eq!(
        cell(&grid, "A").row_span,
        1001,
        "a rowspan is clamped to its group, not to the column limit"
    );
}

#[test]
fn should_keep_a_table_within_the_column_limit() {
    let mut html = String::from("<table><tr>");
    for _ in 0..2000 {
        html.push_str("<td colspan=1000>x</td>");
    }
    html.push_str("</tr></table>");
    let grid = convert_grid(&html);

    assert_eq!(grid.cols, 1000, "the table stops at the column limit");
    assert_eq!(
        grid.cells.last().map(|cell| cell.col),
        Some(999),
        "a cell past the last column shares it instead of growing the grid"
    );
}

#[test]
fn should_treat_a_zero_colspan_as_one_column() {
    let html = concat!(
        "<table><tr><td colspan=0>A</td><td>B</td></tr>",
        "<tr><td>c</td><td>d</td></tr></table>"
    );
    let grid = convert_grid(html);

    assert_eq!(cell(&grid, "A").col_span, 1, "a colspan of 0 is one column");
    assert_eq!((cell(&grid, "B").row, cell(&grid, "B").col), (0, 1));
}

#[test]
fn should_let_a_zero_rowspan_cover_the_rest_of_its_row_group() {
    let html = concat!(
        "<table><tr><td rowspan=0>A</td><td>B</td></tr>",
        "<tr><td>C</td></tr></table>"
    );
    let grid = convert_grid(html);

    assert_eq!(
        cell(&grid, "A").row_span,
        2,
        "rowspan=0 covers every remaining row of the group"
    );
    assert_eq!((cell(&grid, "C").row, cell(&grid, "C").col), (1, 1));
}

#[test]
fn should_not_let_a_rowspan_cross_a_row_group_boundary() {
    let html = concat!(
        "<table><thead><tr><th rowspan=2>H</th></tr></thead>",
        "<tbody><tr><td>b</td></tr></tbody></table>"
    );
    let grid = convert_grid(html);

    assert_eq!(
        cell(&grid, "H").row_span,
        1,
        "a cell cannot span from <thead> into <tbody>"
    );
    assert_eq!(
        (cell(&grid, "b").row, cell(&grid, "b").col),
        (1, 0),
        "the group after the header starts at column 0"
    );
}

#[test]
fn should_find_a_column_where_the_whole_colspan_is_free() {
    let html = concat!(
        "<table><tr><td>A</td><td rowspan=2>B</td><td>C</td></tr>",
        "<tr><td colspan=2>d</td></tr></table>"
    );
    let grid = convert_grid(html);

    assert_eq!(
        (cell(&grid, "d").row, cell(&grid, "d").col),
        (1, 2),
        "column 0 is free but the colspan needs two free columns, and B covers column 1"
    );
    assert_eq!(cell(&grid, "d").col_span, 2);
}

#[test]
fn should_report_the_same_positions_from_the_standalone_builder() {
    let html = "<table><tr><th rowspan=2>A</th><th>B</th></tr><tr><td>c</td></tr></table>";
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

    assert_eq!(
        (cell(grid, "c").row, cell(grid, "c").col),
        (1, 1),
        "the standalone builder must place cells like the conversion path"
    );
}
