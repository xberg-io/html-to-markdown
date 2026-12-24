//! Caption element handler for table captions.
//!
//! Handles HTML `<caption>` elements within tables, converting them to
//! Markdown with escaped hyphens to prevent interpretation as table separators.

use crate::converter::block::container::HandlerContext;

/// Handles caption elements within tables.
///
/// Extracts text content from the caption and formats it as italicized text
/// with escaped hyphens to prevent Markdown table separator interpretation.
///
/// # Arguments
/// * `node_handle` - Handle to the caption element
/// * `parser` - HTML parser instance
/// * `output` - Output string to append caption text to
/// * `options` - Conversion options
/// * `ctx` - Conversion context
/// * `depth` - Current recursion depth
/// * `dom_ctx` - DOM context for tag name resolution
pub fn handle_caption(
    node_handle: &crate::dom::NodeHandle,
    parser: &crate::dom::Parser,
    output: &mut String,
    handler: HandlerContext<'_>,
) {
    if let Some(crate::dom::Node::Tag(tag)) = node_handle.get(parser) {
        // ~keep The table's grid capture records the caption's structure, so the render pass must
        // ~keep not collect it again: a formula would become both an annotation and a node.
        let mut render_ctx = handler.ctx.clone();
        render_ctx.structure_collector = None;
        render_ctx.table_collector = None;
        let mut text = String::new();
        let children = tag.children();
        {
            for child_handle in children.top() {
                super::super::super::walk_node(
                    child_handle,
                    parser,
                    &mut text,
                    crate::converter::block::container::HandlerContext::new(
                        handler.options,
                        &render_ctx,
                        handler.depth + 1,
                        handler.dom_ctx,
                    ),
                );
            }
        }
        let text = crate::converter::main_helpers::trim_rendered(&text, handler.options, handler.ctx.in_code);
        // ~keep A mark beside a code block stands on the line of its fence, which then is no fence.
        if handler.dom_ctx.pre_holders.contains(&node_handle.get_inner()) && !text.is_empty() {
            output.push_str(text);
            output.push_str("\n\n");
        } else if !text.is_empty() {
            let escaped_text = text.replace('-', r"\-");
            output.push(handler.options.strong_em_symbol);
            output.push_str(&escaped_text);
            output.push(handler.options.strong_em_symbol);
            output.push_str("\n\n");
        }
    }
}
