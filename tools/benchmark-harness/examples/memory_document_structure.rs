//! Peak-memory repro for `include_document_structure` over many paragraphs.
//!
//! Run with:
//!   /usr/bin/time -l cargo run --release --example memory_document_structure \
//!       -p html-to-markdown-bench -- --paragraphs 1000000
//!
//! `/usr/bin/time -l` reports the process's maximum resident set size on macOS, in bytes.
//! The example prints the sizes that make up the result so a change in the structure tree
//! can be attributed: the number of nodes, the bytes the structure itself owns, and the
//! bytes of the Markdown output.
//!
//! `--without-structure` converts the same input with the tree turned off, which is the
//! baseline the tree's cost is measured against.

#![allow(clippy::print_stdout, clippy::dbg_macro)]

use std::time::Instant;

use html_to_markdown_rs::types::{DocumentStructure, NodeContent};
use html_to_markdown_rs::{ConversionOptions, convert};

const PARAGRAPH: &str =
    "Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore.";

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut paragraphs: usize = 1_000_000;
    let mut with_structure = true;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--paragraphs" => {
                index += 1;
                paragraphs = args
                    .get(index)
                    .map_or(1_000_000, |value| value.parse().unwrap_or(1_000_000));
            }
            "--without-structure" => with_structure = false,
            other => anyhow::bail!("unknown argument {other}"),
        }
        index += 1;
    }

    let mut html = String::with_capacity(paragraphs.saturating_mul(PARAGRAPH.len() + 16));
    html.push_str("<!doctype html><html><body>");
    for number in 0..paragraphs {
        html.push_str("<p>");
        html.push_str(PARAGRAPH);
        html.push(' ');
        html.push_str(&number.to_string());
        html.push_str("</p>");
    }
    html.push_str("</body></html>");

    let options = ConversionOptions {
        include_document_structure: with_structure,
        ..ConversionOptions::default()
    };

    let started = Instant::now();
    let result = convert(&html, Some(options))?;
    let elapsed = started.elapsed();

    let content_bytes = result.content.as_ref().map_or(0, String::len);
    let document_bytes = result.document.as_ref().map_or(0, structure_heap_bytes);
    let node_count = result.document.as_ref().map_or(0, |document| document.nodes.len());

    println!("paragraphs: {paragraphs}");
    println!("include_document_structure: {with_structure}");
    println!("input_bytes: {}", html.len());
    println!("output_bytes: {content_bytes}");
    println!("nodes: {node_count}");
    println!("document_heap_bytes: {document_bytes}");
    println!("elapsed_ms: {}", elapsed.as_millis());
    Ok(())
}

/// Bytes the structure owns on the heap: every owned string, every vector's spare capacity and
/// every node's inline size.
fn structure_heap_bytes(document: &DocumentStructure) -> usize {
    let mut bytes = document.nodes.capacity() * std::mem::size_of::<html_to_markdown_rs::types::DocumentNode>();
    for node in &document.nodes {
        bytes += node.id.capacity();
        bytes += node.children.capacity() * std::mem::size_of::<u32>();
        bytes += node.annotations.capacity() * std::mem::size_of::<html_to_markdown_rs::types::TextAnnotation>();
        if let Some(attributes) = &node.attributes {
            for (key, value) in attributes {
                bytes += key.capacity() + value.capacity();
            }
        }
        bytes += content_heap_bytes(&node.content);
    }
    bytes
}

fn content_heap_bytes(content: &NodeContent) -> usize {
    match content {
        NodeContent::Heading { text, .. } | NodeContent::Paragraph { text } | NodeContent::ListItem { text } => {
            text.capacity()
        }
        NodeContent::Code { text, language } => text.capacity() + optional_string_capacity(language),
        NodeContent::List { .. } | NodeContent::Quote | NodeContent::DefinitionList => 0,
        NodeContent::Table { grid } => {
            grid.caption.as_ref().map_or(0, String::capacity)
                + grid.cells.capacity() * std::mem::size_of::<html_to_markdown_rs::types::GridCell>()
                + grid
                    .cells
                    .iter()
                    .map(|cell| {
                        cell.content.capacity()
                            + cell.text.capacity()
                            + cell.annotations.capacity()
                                * std::mem::size_of::<html_to_markdown_rs::types::TextAnnotation>()
                    })
                    .sum::<usize>()
        }
        NodeContent::Image { description, src, .. } => {
            description.as_ref().map_or(0, String::capacity) + src.as_ref().map_or(0, String::capacity)
        }
        NodeContent::DefinitionItem { term, definition } => term.capacity() + definition.capacity(),
        NodeContent::RawBlock { format, content } => format.capacity() + content.capacity(),
        NodeContent::MetadataBlock { entries } => {
            entries
                .iter()
                .map(|entry| entry.key.capacity() + entry.value.capacity())
                .sum::<usize>()
                + entries.capacity() * std::mem::size_of::<html_to_markdown_rs::types::MetadataEntry>()
        }
        NodeContent::Group {
            label, heading_text, ..
        } => optional_string_capacity(label) + optional_string_capacity(heading_text),
        NodeContent::Formula { mathml, text, .. } => mathml.capacity() + text.capacity(),
        _ => 0,
    }
}

fn optional_string_capacity(value: &Option<String>) -> usize {
    value.as_ref().map_or(0, String::capacity)
}
