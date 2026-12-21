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

    let expected = EXPECTED.replace("\r\n", "\n");
    let expected = expected.trim_end();
    assert_eq!(full_json.trim_end(), expected);
    assert_eq!(compact_json.trim_end(), expected);
    assert_eq!(compact_json, full_json);
}

/// The pinned shape fixture covers paragraphs, lists, headings, code, images and tables; a
/// block formula and a code block without a language are serialized by their own arms of the
/// compact writer, so they get the same byte-for-byte comparison against the materialized tree.
/// (`Quote` and `RawBlock` are not emitted by the converter today; they are covered by the
/// serializer unit tests.)
#[test]
fn compact_document_structure_matches_for_block_formula_and_plain_code() {
    let html = concat!(
        "<html><body>",
        "<pre><code>plain code</code></pre>",
        "<math display=\"block\"><mi>x</mi></math>",
        "<p>before <math><mn>1</mn></math> after</p>",
        "</body></html>"
    );
    let full = convert(html, Some(structure_options())).expect("full conversion should succeed");
    let compact = convert_compact(html, Some(structure_options())).expect("compact conversion should succeed");
    let full_document = full.document.expect("full conversion should collect the tree");
    let compact_document = compact.document.expect("compact conversion should collect the tree");
    let full_json = serde_json::to_string(&full_document).expect("the full structure serializes");
    let compact_json = serde_json::to_string(&compact_document).expect("the compact structure serializes");

    let has_formula = full_document
        .nodes
        .iter()
        .any(|node| matches!(node.content, html_to_markdown_rs::NodeContent::Formula { .. }));
    let has_plain_code = full_document.nodes.iter().any(|node| {
        matches!(
            node.content,
            html_to_markdown_rs::NodeContent::Code { ref language, .. } if language.is_none()
        )
    });
    assert!(has_formula && has_plain_code, "the page must exercise both variants");
    assert_eq!(compact_json, full_json);
}
