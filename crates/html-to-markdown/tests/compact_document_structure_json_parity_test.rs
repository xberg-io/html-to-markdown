//! Pins that `convert_compact` emits the same document JSON as `convert`.
//!
//! The compact tree keeps the walk's arena layout and serializes the public
//! `DocumentStructure` shape directly. This test compares its JSON with the pinned fixture and
//! with the materialized tree, so an id, child order, annotation, grid or attribute change in
//! either path fails.

#![cfg(feature = "serde")]

use html_to_markdown_rs::{ConversionOptions, convert, convert_compact};

const HTML: &str = include_str!("fixtures/regressions/document_structure_json_shape.html");
const EXPECTED: &str = include_str!("fixtures/regressions/document_structure_json_shape.json");

fn structure_options() -> ConversionOptions {
    ConversionOptions {
        include_document_structure: true,
        ..ConversionOptions::default()
    }
}

#[test]
fn compact_document_structure_json_matches_document_structure_and_fixture() {
    let full = convert(HTML, Some(structure_options())).expect("full conversion should succeed");
    let compact = convert_compact(HTML, Some(structure_options())).expect("compact conversion should succeed");
    let full_document = full.document.expect("full conversion should collect the tree");
    let compact_document = compact.document.expect("compact conversion should collect the tree");
    let full_json = serde_json::to_string_pretty(&full_document).expect("the full structure serializes");
    let compact_json = serde_json::to_string_pretty(&compact_document).expect("the compact structure serializes");

    let expected = EXPECTED.trim_end();
    assert_eq!(full_json.trim_end(), expected);
    assert_eq!(compact_json.trim_end(), expected);
    assert_eq!(compact_json, full_json);
}
