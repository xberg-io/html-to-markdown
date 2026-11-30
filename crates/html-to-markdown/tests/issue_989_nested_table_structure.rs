//! Issue #989: a nested table is one node, parented to the table that encloses it and in
//! document order, and its text is not repeated in the outer cell.

#![allow(missing_docs)]

use html_to_markdown_rs::types::{DocumentNode, DocumentStructure, NodeContent};
use html_to_markdown_rs::{ConversionOptions, ConversionResult, convert};

const NESTED_TABLE_HTML: &str = concat!(
    "<table><tr><td>outer",
    "<table><tr><td>A</td><td>B</td></tr><tr><td>C</td><td>D</td></tr></table>",
    "</td></tr></table>"
);

fn convert_nested() -> ConversionResult {
    let options = ConversionOptions {
        include_document_structure: true,
        ..ConversionOptions::default()
    };
    convert(NESTED_TABLE_HTML, Some(options)).expect("conversion should succeed")
}

const fn document(result: &ConversionResult) -> &DocumentStructure {
    result.document.as_ref().expect("the structure should be populated")
}

fn table_indices(document: &DocumentStructure) -> Vec<usize> {
    document
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| matches!(node.content, NodeContent::Table { .. }))
        .map(|(index, _)| index)
        .collect()
}

fn grid_of(node: &DocumentNode) -> &html_to_markdown_rs::types::TableGrid {
    match &node.content {
        NodeContent::Table { grid } => grid,
        other => panic!("expected a table node, got {other:?}"),
    }
}

#[test]
fn should_list_the_outer_table_before_the_nested_one() {
    let result = convert_nested();
    let document = document(&result);
    let tables = table_indices(document);

    assert_eq!(tables.len(), 2, "the document holds the outer table and the nested one");
    assert_eq!(
        tables[0], 0,
        "the outer table comes first in document order, got nodes: {:?}",
        document.nodes
    );
    assert_eq!(
        result.tables.len(),
        2,
        "tables[] keeps one entry per table, outer first: {:?}",
        result.tables
    );
}

#[test]
fn should_parent_the_nested_table_to_the_outer_table() {
    let result = convert_nested();
    let document = document(&result);
    let tables = table_indices(document);
    let outer = &document.nodes[tables[0]];
    let nested = &document.nodes[tables[1]];

    assert_eq!(
        nested.parent,
        Some(u32::try_from(tables[0]).expect("the node index fits in u32")),
        "the nested table is a child of the table whose cell holds it"
    );
    assert_eq!(
        outer.children,
        vec![u32::try_from(tables[1]).expect("the node index fits in u32")],
        "the outer table lists the nested table as its child"
    );
}

#[test]
fn should_not_repeat_the_nested_text_in_the_outer_cell() {
    let result = convert_nested();
    let document = document(&result);
    let tables = table_indices(document);
    let outer = grid_of(&document.nodes[tables[0]]);
    let nested = grid_of(&document.nodes[tables[1]]);

    let outer_texts: Vec<&str> = outer.cells.iter().map(|cell| cell.text.as_str()).collect();
    assert_eq!(
        outer_texts,
        vec!["outer"],
        "the outer cell's text is its own text, not the nested table's"
    );
    let nested_texts: Vec<&str> = nested.cells.iter().map(|cell| cell.text.as_str()).collect();
    assert_eq!(
        nested_texts,
        vec!["A", "B", "C", "D"],
        "the nested table's text appears in the nested table only"
    );
}

#[test]
fn should_keep_the_nested_content_in_the_markdown_but_not_in_the_text() {
    let result = convert_nested();
    let document = document(&result);
    let outer = grid_of(&document.nodes[table_indices(document)[0]]);
    let cell = &outer.cells[0];

    assert!(
        cell.content.contains("A B C D"),
        "the Markdown render of a cell cannot nest a table, so the nested text stays in it: {:?}",
        cell.content
    );
    assert_eq!(
        cell.text, "outer",
        "the plain text belongs to the cell; the nested table keeps its own"
    );
}

#[test]
fn should_emit_each_table_of_a_chain_exactly_once() {
    let html = concat!(
        "<table><tr><td>L1",
        "<table><tr><td>L2",
        "<table><tr><td>L3</td></tr></table>",
        "</td></tr></table>",
        "</td></tr></table>"
    );
    let options = ConversionOptions {
        include_document_structure: true,
        ..ConversionOptions::default()
    };
    let result = convert(html, Some(options)).expect("conversion should succeed");
    let document = document(&result);
    let tables = table_indices(document);

    assert_eq!(tables.len(), 3, "each table is reported once: {:?}", document.nodes);
    assert_eq!(result.tables.len(), 3);
    assert_eq!(
        document.nodes[tables[1]].parent,
        Some(u32::try_from(tables[0]).expect("the node index fits in u32"))
    );
    assert_eq!(
        document.nodes[tables[2]].parent,
        Some(u32::try_from(tables[1]).expect("the node index fits in u32"))
    );

    let texts: Vec<&str> = result
        .tables
        .iter()
        .map(|table| table.grid.cells[0].text.as_str())
        .collect();
    assert_eq!(
        texts,
        vec!["L1", "L2", "L3"],
        "a table's cell text holds its own text and stops at the next table"
    );
}

#[test]
fn should_report_the_nested_table_from_the_standalone_builder() {
    let dom = html_to_markdown_rs::dom::parse(NESTED_TABLE_HTML, html_to_markdown_rs::dom::ParserOptions)
        .expect("HTML should parse");
    let document = html_to_markdown_rs::types::build_document_structure(&dom);
    let tables = table_indices(&document);

    assert_eq!(
        tables.len(),
        2,
        "the builder reports the outer table and the nested one: {:?}",
        document.nodes
    );
    assert_eq!(
        document.nodes[tables[1]].parent,
        Some(u32::try_from(tables[0]).expect("the node index fits in u32")),
        "the nested table is a child of the table whose cell holds it"
    );
    assert_eq!(
        document.nodes[tables[0]].children,
        vec![u32::try_from(tables[1]).expect("the node index fits in u32")],
        "the outer table lists the nested table as its child"
    );

    let outer = grid_of(&document.nodes[tables[0]]);
    assert_eq!(
        outer.cells[0].text, "outer",
        "the outer cell's text stops at the nested table"
    );
    assert!(
        outer.cells[0].content.contains('A'),
        "the outer cell's content keeps what it wrote: {:?}",
        outer.cells[0].content
    );
    let nested = grid_of(&document.nodes[tables[1]]);
    let texts: Vec<&str> = nested.cells.iter().map(|cell| cell.text.as_str()).collect();
    assert_eq!(texts, vec!["A", "B", "C", "D"]);
}
