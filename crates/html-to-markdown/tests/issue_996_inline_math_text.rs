//! Issue #996: the standalone structure builder linearizes inline math exactly like the converter,
//! so a paragraph's text and its formula annotation are the same on both structure paths.

#![allow(missing_docs)]

use html_to_markdown_rs::dom::{ParserOptions, parse};
use html_to_markdown_rs::types::{AnnotationKind, NodeContent, TextAnnotation};
use html_to_markdown_rs::{ConversionOptions, convert};

const HTML: &str = "<p>a <math><mfrac><mn>1</mn><mn>2</mn></mfrac></math> b</p>";

type Paragraph = (String, Vec<TextAnnotation>);

fn paragraph_of(document: &html_to_markdown_rs::types::DocumentStructure) -> Paragraph {
    document
        .nodes
        .iter()
        .find_map(|node| match &node.content {
            NodeContent::Paragraph { text } => Some((text.clone(), node.annotations.clone())),
            _ => None,
        })
        .expect("the document holds a paragraph")
}

#[test]
fn should_linearize_inline_math_in_the_standalone_builder() {
    let dom = parse(HTML, ParserOptions).expect("HTML should parse");
    let document = html_to_markdown_rs::types::build_document_structure(&dom);

    let (text, annotations) = paragraph_of(&document);
    assert_eq!(
        text, "a 1/2 b",
        "the fraction is linearized inside the paragraph text, not left as its operands"
    );
    assert_eq!(
        annotations,
        vec![TextAnnotation {
            start: 2,
            end: 5,
            kind: AnnotationKind::Formula {
                mathml: "<math><mfrac><mn>1</mn><mn>2</mn></mfrac></math>".to_string(),
            },
        }],
        "the formula annotation spans the linearized text in the paragraph"
    );
}

#[test]
fn should_match_the_converter_for_inline_math() {
    let dom = parse(HTML, ParserOptions).expect("HTML should parse");
    let standalone = paragraph_of(&html_to_markdown_rs::types::build_document_structure(&dom));

    let options = ConversionOptions {
        include_document_structure: true,
        ..ConversionOptions::default()
    };
    let converted = convert(HTML, Some(options)).expect("conversion should succeed");
    let converted_document = converted.document.expect("the structure should be populated");

    assert_eq!(
        standalone,
        paragraph_of(&converted_document),
        "both structure paths describe the same paragraph text and formula annotation"
    );
}
