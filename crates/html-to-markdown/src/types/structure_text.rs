//! Plain-text extraction and inline annotation offsets for the standalone structure builder.
//!
//! Kept beside the builder so each file stays under the module-size cap; the two share one
//! linearization of `<math>` so paragraph text and its formula annotation agree.

use super::document::{AnnotationKind, TextAnnotation};

pub(super) fn reversed_child_handles(tag: &crate::dom::HTMLTag) -> Vec<crate::dom::NodeHandle> {
    let children = tag.children();
    let mut handles: Vec<_> = children.top().iter().copied().collect();
    handles.reverse();
    handles
}

/// Extract plain text from a tag's descendants, decoding HTML entities.
pub(super) fn extract_text(
    tag: &crate::dom::HTMLTag,
    parser: &crate::dom::Parser,
    dom_ctx: &crate::converter::DomContext,
) -> String {
    extract_text_walk(tag, parser, dom_ctx, false)
}

/// Extract plain text from a tag's descendants, leaving a nested table's text out.
///
/// ~keep A nested table is a node of its own, so its text belongs to that table's grid and not
/// ~keep to the cell that holds it.
fn extract_text_without_tables(
    tag: &crate::dom::HTMLTag,
    parser: &crate::dom::Parser,
    dom_ctx: &crate::converter::DomContext,
) -> String {
    extract_text_walk(tag, parser, dom_ctx, true)
}

/// The linear form of a `<math>` element, shared by the text walk and the annotation walk so the
/// paragraph text and its formula annotation keep the same byte range. ~keep
fn math_text(
    handle: &crate::dom::NodeHandle,
    parser: &crate::dom::Parser,
    dom_ctx: &crate::converter::DomContext,
) -> String {
    crate::converter::utility::content::get_math_text_content(
        handle,
        parser,
        dom_ctx,
        crate::options::HiddenContent::Drop,
    )
}

fn extract_text_walk(
    tag: &crate::dom::HTMLTag,
    parser: &crate::dom::Parser,
    dom_ctx: &crate::converter::DomContext,
    skip_tables: bool,
) -> String {
    let mut buf = String::new();
    let mut stack = reversed_child_handles(tag);

    while let Some(handle) = stack.pop() {
        let Some(node) = handle.get(parser) else {
            continue;
        };
        match node {
            crate::dom::Node::Raw(bytes) => {
                let raw = bytes.as_utf8_str();
                let decoded = crate::text::decode_html_entities_cow(raw.as_ref());
                buf.push_str(&decoded);
            }
            crate::dom::Node::Tag(child_tag) => {
                let name = child_tag.name().as_utf8_str().to_ascii_lowercase();
                if matches!(name.as_str(), "script" | "style" | "head") {
                    continue;
                }
                if skip_tables && name == "table" {
                    continue;
                }
                // ~keep A `<math>` is a formula, not its raw token text: `<mfrac><mn>1</mn><mn>2</mn></mfrac>`
                // ~keep is `1/2`, the same linear form the converter writes and the standalone
                // ~keep formula node reports.
                if name == "math" {
                    buf.push_str(&math_text(&handle, parser, dom_ctx));
                    continue;
                }
                // ~keep A `<br>` is a newline in the text, as it is in the grid's cell text.
                if name == "br" {
                    buf.push('\n');
                    continue;
                }
                for child_handle in reversed_child_handles(child_tag) {
                    stack.push(child_handle);
                }
            }
            crate::dom::Node::Comment(_) => {}
        }
    }

    buf
}

/// Scan the children of `tag` and collect [`TextAnnotation`]s into `annotations`.
///
/// `text` is the pre-extracted full text of the enclosing block node; annotation
/// byte offsets are computed relative to that string.
/// Record a finished annotation range, dropping an empty range unless it is a formula.
///
/// ~keep A formula with no linear text (an `<mspace>` alone) keeps its range at zero length so its
/// ~keep MathML source is not lost; every other empty element would only add a range that points
/// ~keep at nothing.
fn push_finished_annotation(
    start: usize,
    end: usize,
    kind: Option<AnnotationKind>,
    text: &str,
    annotations: &mut Vec<TextAnnotation>,
) {
    let Some(kind) = kind else {
        return;
    };
    let keeps_empty_range = matches!(kind, AnnotationKind::Formula { .. });
    if (start < end || (keeps_empty_range && start == end)) && end <= text.len() {
        annotations.push(TextAnnotation {
            start: start as u32,
            end: end as u32,
            kind,
        });
    }
}

fn collect_annotations(
    tag: &crate::dom::HTMLTag,
    parser: &crate::dom::Parser,
    dom_ctx: &crate::converter::DomContext,
    text: &str,
    annotations: &mut Vec<TextAnnotation>,
    skip_tables: bool,
) {
    enum Frame {
        Visit(crate::dom::NodeHandle),
        Finish { start: usize, kind: Option<AnnotationKind> },
    }

    let mut offset = 0usize;
    let mut stack: Vec<_> = reversed_child_handles(tag).into_iter().map(Frame::Visit).collect();

    while let Some(frame) = stack.pop() {
        let handle = match frame {
            Frame::Visit(handle) => handle,
            Frame::Finish { start, kind } => {
                push_finished_annotation(start, offset, kind, text, annotations);
                continue;
            }
        };

        let Some(node) = handle.get(parser) else {
            continue;
        };
        match node {
            crate::dom::Node::Raw(bytes) => {
                let raw = bytes.as_utf8_str();
                let decoded = crate::text::decode_html_entities_cow(raw.as_ref());
                offset += decoded.len();
            }
            crate::dom::Node::Tag(child_tag) => {
                let name = child_tag.name().as_utf8_str().to_ascii_lowercase();
                if matches!(name.as_str(), "script" | "style" | "head") {
                    continue;
                }
                if skip_tables && name == "table" {
                    continue;
                }

                // ~keep `extract_text` writes the newline a `<br>` stands for.
                if name == "br" {
                    offset += 1;
                    continue;
                }

                // ~keep A `<math>` is one Formula annotation over its linear text, matching the
                // ~keep text `extract_text_walk` writes; its children are not separate text.
                if name == "math" {
                    let kind = Some(AnnotationKind::Formula {
                        mathml: crate::converter::media::svg::serialize_element(&handle, parser),
                    });
                    stack.push(Frame::Finish { start: offset, kind });
                    offset += math_text(&handle, parser, dom_ctx).len();
                    continue;
                }

                let kind = annotation_kind_for_tag(name.as_str(), child_tag);

                stack.push(Frame::Finish { start: offset, kind });
                for child_handle in reversed_child_handles(child_tag) {
                    stack.push(Frame::Visit(child_handle));
                }
            }
            crate::dom::Node::Comment(_) => {}
        }
    }
}

pub fn annotation_kind_for_tag(name: &str, tag: &crate::dom::HTMLTag) -> Option<AnnotationKind> {
    match name {
        "strong" | "b" => Some(AnnotationKind::Bold),
        "em" | "i" => Some(AnnotationKind::Italic),
        "u" | "ins" => Some(AnnotationKind::Underline),
        "s" | "del" | "strike" => Some(AnnotationKind::Strikethrough),
        "code" | "kbd" | "samp" => Some(AnnotationKind::Code),
        "sub" => Some(AnnotationKind::Subscript),
        "sup" => Some(AnnotationKind::Superscript),
        "mark" => Some(AnnotationKind::Highlight),
        "a" => {
            let url = tag
                .attributes()
                .get("href")
                .flatten()
                .map(|value| value.as_utf8_str().to_string())
                .unwrap_or_default();
            let title = tag
                .attributes()
                .get("title")
                .flatten()
                .map(|value| value.as_utf8_str().to_string());
            Some(AnnotationKind::Link { url, title })
        }
        _ => None,
    }
}

pub(super) fn collect_annotated_text(
    tag: &crate::dom::HTMLTag,
    parser: &crate::dom::Parser,
    dom_ctx: &crate::converter::DomContext,
    skip_tables: bool,
) -> (String, Vec<TextAnnotation>) {
    let raw_text = if skip_tables {
        extract_text_without_tables(tag, parser, dom_ctx)
    } else {
        extract_text(tag, parser, dom_ctx)
    };
    let mut annotations = Vec::new();
    collect_annotations(tag, parser, dom_ctx, &raw_text, &mut annotations, skip_tables);
    trim_annotated_text(&raw_text, annotations)
}

/// Trim the white space from the ends of `text` and move `annotations` to the trimmed text.
///
/// ~keep The end is the start plus the length of the trimmed slice, so it is never before the
/// ~keep start. Two indexes measured from the two ends cross when the text is only white space,
/// ~keep and a slice between them panics (issue #749). Such text gives the empty text here, and
/// ~keep neither structure builder records a heading, paragraph or list item for empty text.
pub(super) fn trim_annotated_text(text: &str, mut annotations: Vec<TextAnnotation>) -> (String, Vec<TextAnnotation>) {
    let without_leading = text.trim_start();
    let trimmed = without_leading.trim_end();
    let text_start = text.len() - without_leading.len();
    let text_end = text_start + trimmed.len();
    annotations.retain_mut(|annotation| {
        let start = (annotation.start as usize).max(text_start);
        let end = (annotation.end as usize).min(text_end);
        // ~keep A formula with no linear text (an `<mspace>` alone) sits at a zero-length range.
        // ~keep Keeping that range is what carries its MathML source; every other empty range
        // ~keep points at nothing and is dropped.
        let keeps_empty_range = start == end && matches!(annotation.kind, AnnotationKind::Formula { .. });
        if start >= end && !keeps_empty_range {
            return false;
        }
        if start > end {
            return false;
        }
        annotation.start = (start - text_start) as u32;
        annotation.end = (end - text_start) as u32;
        true
    });
    (trimmed.to_owned(), annotations)
}
