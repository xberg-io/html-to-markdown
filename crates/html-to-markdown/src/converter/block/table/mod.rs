//! Table element handler for HTML to Markdown conversion.
//!
//! This module provides specialized handling for table elements including:
//! - Table structure detection and scanning (`TableScan`)
//! - Row and cell conversion to Markdown table format
//! - Cell content processing with colspan/rowspan support
//! - Layout table detection (tables used for visual layout)
//! - Integration with the visitor pattern for custom table handling
//!
//! Tables are converted to Markdown pipe-delimited format with header separators.
//! Layout tables (tables without proper semantic headers) may be converted to lists
//! instead of tables for better readability.

pub mod builder;
pub mod caption;
pub mod cell;
pub mod cells;
mod flatten;
pub mod layout;
pub mod scanner;
pub(super) mod utils;
mod walk;

use crate::converter::block::container::HandlerContext;

pub use caption::handle_caption;

/// Dispatches table element handling to the main `convert_table` function.
///
/// # Usage in converter.rs
/// ```text
/// if "table" == tag_name {
///     crate::converter::block::table::handle_table(
///         node_handle,
///         parser,
///         output,
///         options,
///         ctx,
///         dom_ctx,
///         depth,
///     );
///     return;
/// }
/// ```
pub fn dispatch_table_handler(
    tag_name: &str,
    node_handle: &crate::dom::NodeHandle,
    parser: &crate::dom::Parser,
    output: &mut String,
    handler: HandlerContext<'_>,
) -> bool {
    match tag_name {
        "table" => {
            builder::handle_table(node_handle, parser, output, handler);
            true
        }
        _ => false,
    }
}

/// Handles table output with context-aware formatting.
///
/// This function wraps `handle_table` with list indentation and whitespace management logic.
/// It handles two distinct contexts:
///
/// 1. **List Context** (`ctx.in_list_item = true`):
///    - Indents table content using `indent_table_for_list` for proper nesting
///    - Preserves special caption formatting (lines starting with `*`)
///    - Adds newlines for proper list item separation
///
/// 2. **Normal Context**:
///    - Ensures proper spacing with double newlines around tables
///    - Handles various output state scenarios (empty, ends with newline, etc.)
///
/// # Arguments
/// * `node_handle` - The table node handle
/// * `parser` - The HTML parser instance
/// * `output` - The output string being built
/// * `options` - Conversion options (includes list indent type)
/// * `ctx` - Conversion context (includes list state)
/// * `dom_ctx` - DOM context for tree structure info
/// * `depth` - Current nesting depth
pub fn handle_table_with_context(
    node_handle: &crate::dom::NodeHandle,
    parser: &crate::dom::Parser,
    output: &mut String,
    handler: HandlerContext<'_>,
) {
    begin_table_output(node_handle, parser, handler);
    let mut table_output = String::new();
    builder::handle_table(node_handle, parser, &mut table_output, handler);

    append_table_output(node_handle, parser, output, handler, &table_output);
}

/// Open the table's structure node before its cells render, so a nested table can parent to it
/// and the table appears at its own place in document order.
fn begin_table_output(node_handle: &crate::dom::NodeHandle, parser: &crate::dom::Parser, handler: HandlerContext<'_>) {
    let structure_collector = handler.ctx.structure_collector.as_ref();
    let table_collector = handler.ctx.table_collector.as_ref();
    if structure_collector.is_none() && table_collector.is_none() {
        return;
    }
    // ~keep The enclosing cell's text capture stops at every table it holds, whether or not this
    // ~keep table collects a grid of its own.
    if handler.ctx.capture_cell_text
        && let Some(sc) = structure_collector
    {
        sc.borrow_mut().enter_nested_table_text();
    }
    if handler.ctx.in_table_grid_replay {
        return;
    }
    let report = matches!(
        node_handle.get(parser),
        Some(crate::dom::Node::Tag(tag))
            if crate::types::table_grid::reports_table(tag, parser, Some(&handler.ctx.excluded_node_ids))
    );
    if let Some(sc) = structure_collector {
        sc.borrow_mut().begin_table(report);
    } else if let Some(tc) = table_collector {
        tc.borrow_mut().begin_table(report);
    }
}

fn append_table_output(
    node_handle: &crate::dom::NodeHandle,
    parser: &crate::dom::Parser,
    output: &mut String,
    handler: HandlerContext<'_>,
    table_output: &str,
) {
    let structure_collector = handler.ctx.structure_collector.as_ref();
    let table_collector = handler.ctx.table_collector.as_ref();
    if structure_collector.is_some() || table_collector.is_some() {
        if handler.ctx.capture_cell_text
            && let Some(sc) = structure_collector
        {
            sc.borrow_mut().exit_nested_table_text();
        }
        if !handler.ctx.in_table_grid_replay {
            let grid = collect_table_grid(node_handle, parser, handler).unwrap_or_default();
            let markdown = table_output.trim().to_string();
            if let Some(sc) = structure_collector {
                sc.borrow_mut().finish_table(grid, markdown);
            } else if let Some(tc) = table_collector {
                tc.borrow_mut().finish_table(grid, markdown);
            }
        }
    }

    // ~keep A table that rendered to nothing (a blank layout spacer, an empty `<table>`)
    // ~keep has nothing to separate: the blank line and trailing newline below are for
    // ~keep content. Emitting them anyway split a layout row's list item in two around a
    // ~keep bgcolor bar (`<td><img><table>...</table><br>links</td>`, gh-121 Hacker News).
    if table_output.is_empty() {
        return;
    }

    if handler.ctx.in_list_item {
        let has_caption = table_output.starts_with('*');

        if !has_caption {
            use crate::converter::main_helpers::trim_trailing_whitespace;
            trim_trailing_whitespace(output);
            if !output.is_empty() && !output.ends_with('\n') {
                output.push('\n');
            }
        }

        let indented = layout::indent_table_for_list(
            table_output,
            handler.ctx.list_depth,
            handler.ctx.list_indent_columns,
            handler.options,
        );
        output.push_str(&indented);
    } else {
        if !output.is_empty() && !output.ends_with("\n\n") {
            if output.ends_with('\n') {
                output.push('\n');
            } else {
                output.push_str("\n\n");
            }
        }
        output.push_str(table_output);
    }

    if !output.ends_with('\n') {
        output.push('\n');
    }
}

/// Collect a [`crate::types::TableGrid`] from the DOM for the structure collector.
///
/// The cell positions and header flags come from the layout the standalone builder shares. Each
/// cell is walked once, producing both its rendered content and its plain text with the inline
/// annotations the `DocumentStructure` records.
fn collect_table_grid(
    node_handle: &crate::dom::NodeHandle,
    parser: &crate::dom::Parser,
    handler: HandlerContext<'_>,
) -> Option<crate::types::TableGrid> {
    let crate::dom::Node::Tag(tag) = node_handle.get(parser)? else {
        return None;
    };
    let layout = crate::types::table_grid::layout(tag, parser, Some(&handler.ctx.excluded_node_ids))?;

    let mut cells = Vec::with_capacity(layout.cells.len());
    for placed in layout.cells {
        let (content, text, annotations) = collect_grid_cell(&placed.handle, parser, handler);
        cells.push(crate::types::GridCell {
            content,
            text,
            annotations,
            row: placed.row,
            col: placed.col,
            row_span: placed.row_span,
            col_span: placed.col_span,
            is_header: placed.is_header,
            inferred_header: placed.inferred_header,
        });
    }

    let (caption, caption_annotations) = layout.caption.map_or((None, Vec::new()), |handle| {
        collect_grid_caption(handle, parser, handler)
    });

    Some(crate::types::TableGrid {
        rows: layout.rows,
        cols: layout.cols,
        caption,
        caption_annotations,
        cells,
    })
}

fn collect_grid_cell(
    cell_handle: &crate::dom::NodeHandle,
    parser: &crate::dom::Parser,
    handler: HandlerContext<'_>,
) -> (String, String, Vec<crate::types::TextAnnotation>) {
    // ~keep This walk runs after `builder::handle_table` has already rendered — and recorded —
    // ~keep the same cells; it exists only to fill the `TableGrid` returned here. The collectors
    // ~keep are `Rc`s that `..ctx.clone()` shares, so pointing the walk at a fresh collector
    // ~keep keeps every link, image and table in the cell out of the `DocumentStructure` this
    // ~keep walk exists to build. The fresh collector's single text capture is what gives the
    // ~keep cell its plain text and annotations, from the same walk that renders its content.
    let scratch = std::rc::Rc::new(std::cell::RefCell::new(
        crate::types::structure_collector::StructureCollector::new(),
    ));
    let capture = scratch
        .borrow_mut()
        .begin_text_capture(crate::types::structure_collector::TextCaptureKind::Paragraph);

    let mut cell_ctx = super::super::Context {
        in_table_cell: true,
        capture_cell_text: true,
        in_table_grid_replay: true,
        in_cell_of_inputs: scanner::cell_holds_only_inputs(
            *cell_handle,
            parser,
            handler.dom_ctx,
            handler.options.br_in_tables,
        ),
        ..handler.ctx.clone()
    };
    #[cfg(feature = "metadata")]
    {
        cell_ctx.metadata_collector = None;
        cell_ctx.header_capture = None;
    }
    #[cfg(feature = "inline-images")]
    {
        cell_ctx.inline_collector = None;
    }
    // ~keep The replay measures the cell; with a document tree the visitor has always
    // ~keep observed that count, while the tables-only pass keeps the render pass's callbacks.
    #[cfg(feature = "visitor")]
    if handler.ctx.structure_collector.is_none() {
        cell_ctx.visitor = None;
    }
    cell_ctx.structure_collector = Some(std::rc::Rc::clone(&scratch));
    cell_ctx.table_collector = None;

    let mut text = String::new();
    if let Some(crate::dom::Node::Tag(cell_tag)) = cell_handle.get(parser) {
        for child_handle in cell_tag.children().top() {
            super::super::walk_node(
                child_handle,
                parser,
                &mut text,
                crate::converter::block::container::HandlerContext::new(
                    handler.options,
                    &cell_ctx,
                    handler.depth + 2,
                    handler.dom_ctx,
                ),
            );
        }
    }
    let (plain, annotations) = scratch.borrow_mut().finish_text_capture(capture);

    let content = if handler.options.output_format == crate::options::OutputFormat::Plain {
        plain.clone()
    } else {
        crate::text::normalize_whitespace_cow(&text).trim().to_string()
    };
    (content, plain, annotations)
}

/// The table's caption as plain text plus the annotations inside it.
fn collect_grid_caption(
    caption_handle: crate::dom::NodeHandle,
    parser: &crate::dom::Parser,
    handler: HandlerContext<'_>,
) -> (Option<String>, Vec<crate::types::TextAnnotation>) {
    let Some(crate::dom::Node::Tag(caption_tag)) = caption_handle.get(parser) else {
        return (None, Vec::new());
    };
    let scratch = std::rc::Rc::new(std::cell::RefCell::new(
        crate::types::structure_collector::StructureCollector::new(),
    ));
    let capture = scratch
        .borrow_mut()
        .begin_text_capture(crate::types::structure_collector::TextCaptureKind::Paragraph);

    // ~keep A cell context suppresses block captures, so the caption's text lands in the single
    // ~keep capture this walk opened, exactly as a cell's does.
    let mut caption_ctx = super::super::Context {
        in_table_cell: true,
        capture_cell_text: true,
        ..handler.ctx.clone()
    };
    #[cfg(feature = "metadata")]
    {
        caption_ctx.metadata_collector = None;
        caption_ctx.header_capture = None;
    }
    #[cfg(feature = "inline-images")]
    {
        caption_ctx.inline_collector = None;
    }
    // ~keep The replay measures the caption; the visitor already saw its nodes in the render pass.
    #[cfg(feature = "visitor")]
    {
        caption_ctx.visitor = None;
    }
    caption_ctx.structure_collector = Some(std::rc::Rc::clone(&scratch));
    caption_ctx.table_collector = None;

    let mut sink = String::new();
    for child_handle in caption_tag.children().top() {
        super::super::walk_node(
            child_handle,
            parser,
            &mut sink,
            crate::converter::block::container::HandlerContext::new(
                handler.options,
                &caption_ctx,
                handler.depth + 2,
                handler.dom_ctx,
            ),
        );
    }
    let (text, annotations) = scratch.borrow_mut().finish_text_capture(capture);
    if text.is_empty() {
        (None, Vec::new())
    } else {
        (Some(text), annotations)
    }
}

/// Open a table whose content is captured by the heap-backed Markdown walk.
pub fn open_table_with_context(
    node_handle: &crate::dom::NodeHandle,
    parser: &crate::dom::Parser,
    output: &mut String,
    handler: HandlerContext<'_>,
    children: &mut Vec<crate::dom::NodeHandle>,
) -> Option<crate::converter::walk::Open> {
    begin_table_output(node_handle, parser, handler);
    match walk::open(node_handle, parser, handler, children) {
        walk::Opened::Children(open) => Some(open),
        walk::Opened::Complete(text) => {
            append_table_output(node_handle, parser, output, handler, &text);
            None
        }
    }
}
