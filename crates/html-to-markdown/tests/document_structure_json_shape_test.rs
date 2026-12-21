//! Pins the serialized document structure that every binding and xberg read.
//!
//! The tree is a public contract: node ids, nesting, annotations, grids and attributes are
//! serialized as-is, and the language bindings decode exactly this JSON. The collector keeps
//! the tree in a compact form while the walk runs and materializes it in `finish`, so a change
//! there could alter an id, a child order or an annotation without any conversion test noticing.
//! This fixture fails if any of that changes.

#![cfg(feature = "serde")]

use html_to_markdown_rs::{ConversionOptions, convert};

const HTML: &str = include_str!("fixtures/regressions/document_structure_json_shape.html");
const EXPECTED: &str = include_str!("fixtures/regressions/document_structure_json_shape.json");

#[test]
fn document_structure_json_shape_is_stable() {
    let options = ConversionOptions {
        include_document_structure: true,
        ..ConversionOptions::default()
    };
    let result = convert(HTML, Some(options)).expect("conversion should succeed");
    let document = result
        .document
        .expect("include_document_structure should populate the tree");
    let json = serde_json::to_string_pretty(&document).expect("the structure serializes");
    let expected = EXPECTED.replace("\r\n", "\n");

    assert_eq!(json.trim_end(), expected.trim_end());
}
