//! Compact document structure size and conversion metadata contract.

use std::mem::size_of;

use html_to_markdown_rs::{CompactNode, ConversionOptions, DocumentNode, convert, convert_compact};

#[test]
fn compact_node_is_at_most_half_the_public_node() {
    let compact = size_of::<CompactNode>();
    let public = size_of::<DocumentNode>();
    assert!(
        compact <= public / 2,
        "CompactNode is {compact} bytes, DocumentNode is {public} bytes"
    );
}

#[test]
fn compact_conversion_keeps_non_document_fields() {
    let html = concat!(
        "<html><head><title>Compact</title></head><body>",
        "<h1>Title</h1><p>Body with <strong>bold</strong>.</p>",
        "<table><tr><th>A</th></tr><tr><td>1</td></tr></table>",
        "</body></html>"
    );
    let options = ConversionOptions {
        include_document_structure: true,
        ..ConversionOptions::default()
    };
    let full = convert(html, Some(options.clone())).expect("full conversion should succeed");
    let compact = convert_compact(html, Some(options)).expect("compact conversion should succeed");

    assert_eq!(compact.content, full.content);
    assert_eq!(
        compact
            .tables
            .iter()
            .map(|table| table.markdown.as_str())
            .collect::<Vec<_>>(),
        full.tables
            .iter()
            .map(|table| table.markdown.as_str())
            .collect::<Vec<_>>()
    );
    assert_eq!(compact.warnings.len(), full.warnings.len());
    #[cfg(feature = "metadata")]
    assert_eq!(compact.metadata.document.title, full.metadata.document.title);
    assert!(compact.document.is_some());
}
