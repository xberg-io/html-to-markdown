//! Issue #993: a `MathML` formula is part of the document structure, in place, instead of being
//! dropped from the text and lost as a standalone element.

#![allow(missing_docs)]

use html_to_markdown_rs::types::{AnnotationKind, DocumentStructure, NodeContent, TextAnnotation};
use html_to_markdown_rs::{ConversionOptions, ConversionResult, convert};

const MATH_HTML: &str = concat!(
    "<p>x <math><mi>a</mi><mo>+</mo><mn>1</mn></math> y</p>",
    "<math><mi>b</mi></math>"
);

fn convert_math() -> ConversionResult {
    let options = ConversionOptions {
        include_document_structure: true,
        ..ConversionOptions::default()
    };
    convert(MATH_HTML, Some(options)).expect("conversion should succeed")
}

const fn document(result: &ConversionResult) -> &DocumentStructure {
    result.document.as_ref().expect("the structure should be populated")
}

#[test]
fn should_keep_the_inline_formula_in_its_paragraph() {
    let result = convert_math();
    let document = document(&result);
    let paragraph = document
        .nodes
        .iter()
        .find_map(|node| match &node.content {
            NodeContent::Paragraph { text } => Some((text.clone(), node.annotations.clone())),
            _ => None,
        })
        .expect("the document holds a paragraph");

    assert_eq!(
        paragraph.0, "x a+1 y",
        "the paragraph text keeps the formula's linear form between its neighbours"
    );
    assert_eq!(
        paragraph.1,
        vec![TextAnnotation {
            start: 2,
            end: 5,
            kind: AnnotationKind::Formula {
                mathml: "<math><mi>a</mi><mo>+</mo><mn>1</mn></math>".to_string(),
            },
        }],
        "the inline formula is an annotation carrying the MathML source"
    );
}

#[test]
fn should_keep_a_formula_in_a_loose_paragraph_in_place() {
    let options = ConversionOptions {
        include_document_structure: true,
        ..ConversionOptions::default()
    };
    let result = convert("<div>A<math><mi>x</mi></math>B</div>", Some(options)).expect("conversion should succeed");
    let document = document(&result);
    let paragraph = document
        .nodes
        .iter()
        .find_map(|node| match &node.content {
            NodeContent::Paragraph { text } => Some((text.clone(), node.annotations.clone())),
            _ => None,
        })
        .expect("the loose text becomes a paragraph");

    assert_eq!(paragraph.0, "AxB", "the formula's text stays between its neighbours");
    assert_eq!(
        paragraph.1,
        vec![TextAnnotation {
            start: 1,
            end: 2,
            kind: AnnotationKind::Formula {
                mathml: "<math><mi>x</mi></math>".to_string(),
            },
        }],
        "the formula annotates its own place in the loose paragraph"
    );
}

#[test]
fn should_emit_a_standalone_formula_as_a_node_in_place() {
    let result = convert_math();
    let document = document(&result);

    let formula_position = document
        .nodes
        .iter()
        .position(|node| matches!(node.content, NodeContent::Formula { .. }))
        .expect("the standalone <math> is a formula node");
    let paragraph_position = document
        .nodes
        .iter()
        .position(|node| matches!(node.content, NodeContent::Paragraph { .. }))
        .expect("the document holds a paragraph");

    assert!(
        formula_position > paragraph_position,
        "the standalone formula follows the paragraph that precedes it in the source"
    );
    let NodeContent::Formula { mathml, text, .. } = &document.nodes[formula_position].content else {
        unreachable!("the position was found by matching a formula node");
    };
    assert_eq!(mathml, "<math><mi>b</mi></math>", "the node carries the MathML source");
    assert_eq!(text, "b", "the node carries the linear text");
}

#[test]
fn should_record_a_formula_in_a_table_cell_once() {
    let html = "<table><tr><td><math><mi>x</mi></math></td></tr></table>";
    let options = ConversionOptions {
        include_document_structure: true,
        ..ConversionOptions::default()
    };
    let result = convert(html, Some(options)).expect("conversion should succeed");
    let document = document(&result);

    assert_eq!(
        document
            .nodes
            .iter()
            .filter(|node| matches!(node.content, NodeContent::Formula { .. }))
            .count(),
        0,
        "a formula inside a table cell belongs to the cell, not to a node beside the table"
    );
    let cell = &result.tables[0].grid.cells[0];
    assert_eq!(cell.text, "x");
    assert_eq!(
        cell.annotations,
        vec![TextAnnotation {
            start: 0,
            end: 1,
            kind: AnnotationKind::Formula {
                mathml: "<math><mi>x</mi></math>".to_string(),
            },
        }]
    );
}

#[test]
fn should_keep_a_textless_inline_formula() {
    let options = ConversionOptions {
        include_document_structure: true,
        ..ConversionOptions::default()
    };
    let result =
        convert("<p><math><mspace width=\"1em\"/></math></p>", Some(options)).expect("conversion should succeed");
    let document = document(&result);
    let paragraph = document
        .nodes
        .iter()
        .find_map(|node| match &node.content {
            NodeContent::Paragraph { text } => Some((text.clone(), node.annotations.clone())),
            _ => None,
        })
        .expect("the paragraph that holds the formula is kept");

    assert_eq!(paragraph.0, "", "the formula has no linear text");
    assert_eq!(
        paragraph.1,
        vec![TextAnnotation {
            start: 0,
            end: 0,
            kind: AnnotationKind::Formula {
                mathml: "<math><mspace width=\"1em\" /></math>".to_string(),
            },
        }],
        "the textless formula keeps its MathML source as an empty-range annotation"
    );
}

#[test]
fn should_keep_a_textless_formula_in_the_standalone_builder() {
    let html = "<p><math><mspace width=\"1em\"/></math></p>";
    let dom =
        html_to_markdown_rs::dom::parse(html, html_to_markdown_rs::dom::ParserOptions).expect("HTML should parse");
    let document = html_to_markdown_rs::types::build_document_structure(&dom);

    let paragraph = document
        .nodes
        .iter()
        .find_map(|node| match &node.content {
            NodeContent::Paragraph { text } => Some((text.clone(), node.annotations.clone())),
            _ => None,
        })
        .expect("the standalone builder keeps the paragraph that holds the formula");

    assert_eq!(paragraph.0, "", "the formula has no linear text");
    assert_eq!(
        paragraph.1,
        vec![TextAnnotation {
            start: 0,
            end: 0,
            kind: AnnotationKind::Formula {
                mathml: "<math><mspace width=\"1em\" /></math>".to_string(),
            },
        }],
        "the standalone builder keeps the textless formula's MathML source too"
    );
}

#[test]
fn should_emit_a_textless_standalone_formula_as_a_node() {
    let html = "<math><mspace width=\"1em\"/></math>";
    let options = ConversionOptions {
        include_document_structure: true,
        ..ConversionOptions::default()
    };
    let result = convert(html, Some(options)).expect("conversion should succeed");
    let document = document(&result);

    let formula = document
        .nodes
        .iter()
        .find_map(|node| match &node.content {
            NodeContent::Formula { mathml, text, .. } => Some((mathml.clone(), text.clone())),
            _ => None,
        })
        .expect("the standalone textless <math> is a formula node");

    assert_eq!(
        formula.0, "<math><mspace width=\"1em\" /></math>",
        "the node carries the MathML source"
    );
    assert_eq!(formula.1, "", "the node carries no linear text");
}

#[test]
fn should_linearize_a_fraction_in_the_standalone_builder() {
    let html = "<math><mfrac><mn>1</mn><mn>2</mn></mfrac></math>";
    let dom =
        html_to_markdown_rs::dom::parse(html, html_to_markdown_rs::dom::ParserOptions).expect("HTML should parse");
    let document = html_to_markdown_rs::types::build_document_structure(&dom);

    let formula = document
        .nodes
        .iter()
        .find_map(|node| match &node.content {
            NodeContent::Formula { text, .. } => Some(text.clone()),
            _ => None,
        })
        .expect("the document holds a formula node");

    assert_eq!(
        formula, "1/2",
        "the standalone builder linearizes a formula the way the converter does"
    );
}
