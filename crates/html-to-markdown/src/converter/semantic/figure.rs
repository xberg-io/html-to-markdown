//! Handlers for HTML5 figure elements.
//!
//! Processes figure-related semantic elements:
//! - `<figure>` - Self-contained illustration, diagram, photo, code listing, etc.
//! - `<figcaption>` - Caption or legend for a figure
//!
//! Figure elements group an image (or other media) with its associated caption.
//! The Markdown output preserves this relationship through content organization.

#[cfg(feature = "visitor")]
use std::borrow::Cow;

/// Handles the `<figure>` element.
///
/// A figure element contains content (typically images) and optionally a figcaption.
/// The handler collects all content and cleans up extra line breaks.
///
/// # Behavior
///
/// - **Inline mode**: Children are processed inline without block spacing
/// - **Block mode**: Content is collected, line breaks normalized, and wrapped with blank lines
/// - **Image normalization**: Removes extra spaces before `![` to improve Markdown formatting
///
/// # Implementation Details
///
/// The handler performs the following on the collected content:
/// 1. Normalizes newline + image sequences: `\n![` → `![`
/// 2. Normalizes space + image sequences: ` ![` → `![`
/// 3. Trims the final content and wraps it with blank lines
#[cfg_attr(not(feature = "visitor"), allow(unused_variables))]
pub fn handle_figure(
    _tag_name: &str,
    node_handle: &crate::dom::NodeHandle,
    parser: &crate::dom::Parser,
    output: &mut String,
    handler: super::HandlerContext<'_>,
) {
    // ~keep In an inline context the dispatcher gives the children to the walk and this handler
    // ~keep does not run.
    if let Some(crate::dom::Node::Tag(tag)) = node_handle.get(parser) {
        #[cfg(feature = "visitor")]
        if visit_figure_start(tag, node_handle, parser, output, handler) {
            return;
        }

        let figure_start = output.len();

        let figure_ctx = caption_context(output, handler.ctx, handler.options);
        let mut figure_content = collect_figure_content(
            tag,
            parser,
            super::HandlerContext::new(handler.options, &figure_ctx, handler.depth, handler.dom_ctx),
        );

        // ~keep A trailing <br> run with no following sibling has no next dispatch to catch
        // ~keep it in `walk_node`'s pre-block-dispatch strip, since the figure's content is
        // ~keep simply finished here — so this closes its own trailing run the same way
        // ~keep `paragraph.rs` closes its own (issue #464 follow-up). `trim_matches` below
        // ~keep does not treat `\` as trimmable, so it cannot clean this up on its own.
        crate::converter::main_helpers::strip_trailing_backslash_breaks_from_fresh_buffer(
            &mut figure_content,
            handler.options,
        );

        figure_content = join_images(&figure_content, in_item(handler.ctx));

        let content = figure_content
            .trim_start_matches('\n')
            .trim_end_matches(['\n', ' ', '\t']);
        // ~keep Keep the code renderer's four-space prefix, but strip ordinary figure padding (#819).
        let trimmed = if handler.options.code_block_style == crate::options::CodeBlockStyle::Indented
            && content.starts_with("    ")
        {
            content
        } else {
            content.trim_start_matches([' ', '\t'])
        };
        if !trimmed.is_empty() {
            crate::converter::block::div::push_block(output, handler.options, handler.ctx, trimmed);
        }

        #[cfg(feature = "visitor")]
        visit_figure_end(tag, node_handle, parser, output, figure_start, handler);
    }
}

fn collect_figure_content(
    tag: &crate::dom::HTMLTag<'_>,
    parser: &crate::dom::Parser,
    handler: super::HandlerContext<'_>,
) -> String {
    let mut content = String::new();
    super::walk_tag_children(tag, parser, &mut content, handler);
    content
}

#[cfg(feature = "visitor")]
fn visit_figure_start(
    tag: &crate::dom::HTMLTag<'_>,
    node_handle: &crate::dom::NodeHandle,
    parser: &crate::dom::Parser,
    output: &mut String,
    handler: super::HandlerContext<'_>,
) -> bool {
    use crate::visitor::{NodeContext, NodeType, VisitResult};

    let Some(visitor_handle) = handler.ctx.visitor.as_ref() else {
        return false;
    };
    let node_id = node_handle.get_inner();
    let parent_tag = handler.dom_ctx.parent_tag_name(node_id, parser);
    let node_ctx = NodeContext::with_lazy_attributes(
        NodeType::Figure,
        Cow::Borrowed("figure"),
        tag,
        handler.depth,
        handler.dom_ctx.get_sibling_index(node_id).unwrap_or(0),
        parent_tag.map(Cow::Borrowed),
        false,
    );
    let visit_result = visitor_handle
        .lock()
        .expect("visitor mutex poisoned")
        .visit_figure_start(&node_ctx);
    match visit_result {
        VisitResult::Continue => false,
        VisitResult::Skip => true,
        VisitResult::Custom(custom) => {
            render_custom_figure(&node_ctx, node_handle, parser, output, &custom, handler.ctx);
            true
        }
        VisitResult::PreserveHtml => {
            output.push_str(&crate::converter::utility::serialization::serialize_node(
                node_handle,
                parser,
            ));
            true
        }
        VisitResult::Error(error) => {
            record_visitor_error(handler.ctx, error);
            true
        }
    }
}

#[cfg(feature = "visitor")]
fn render_custom_figure(
    node_context: &crate::visitor::NodeContext<'_>,
    node_handle: &crate::dom::NodeHandle,
    parser: &crate::dom::Parser,
    output: &mut String,
    custom: &str,
    ctx: &super::Context,
) {
    use crate::visitor::VisitResult;

    let start = output.len();
    if !output.is_empty() && !output.ends_with("\n\n") {
        output.push_str("\n\n");
    }
    output.push_str(custom);
    let safe_start = crate::converter::utility::content::floor_char_boundary(output, start.min(output.len()));
    let result = ctx
        .visitor
        .as_ref()
        .expect("visitor available")
        .lock()
        .expect("visitor mutex poisoned")
        .visit_figure_end(node_context, &output[safe_start..]);
    match result {
        VisitResult::Continue => ensure_figure_trailing_blank_line(output),
        VisitResult::Custom(replacement) => replace_figure_output(output, safe_start, &replacement),
        VisitResult::Skip => output.truncate(safe_start),
        VisitResult::PreserveHtml => replace_figure_output(
            output,
            safe_start,
            &crate::converter::utility::serialization::serialize_node(node_handle, parser),
        ),
        VisitResult::Error(error) => record_visitor_error(ctx, error),
    }
}

#[cfg(feature = "visitor")]
fn visit_figure_end(
    tag: &crate::dom::HTMLTag<'_>,
    node_handle: &crate::dom::NodeHandle,
    parser: &crate::dom::Parser,
    output: &mut String,
    figure_start: usize,
    handler: super::HandlerContext<'_>,
) {
    use crate::visitor::{NodeContext, NodeType, VisitResult};

    let Some(visitor_handle) = handler.ctx.visitor.as_ref() else {
        return;
    };
    let node_id = node_handle.get_inner();
    let parent_tag = handler.dom_ctx.parent_tag_name(node_id, parser);
    let node_ctx = NodeContext::with_lazy_attributes(
        NodeType::Figure,
        Cow::Borrowed("figure"),
        tag,
        handler.depth,
        handler.dom_ctx.get_sibling_index(node_id).unwrap_or(0),
        parent_tag.map(Cow::Borrowed),
        false,
    );
    let safe_start = crate::converter::utility::content::floor_char_boundary(output, figure_start.min(output.len()));
    let result = visitor_handle
        .lock()
        .expect("visitor mutex poisoned")
        .visit_figure_end(&node_ctx, &output[safe_start..]);
    match result {
        VisitResult::Continue => {}
        VisitResult::Skip => output.truncate(safe_start),
        VisitResult::Custom(custom) => replace_figure_output(output, safe_start, &custom),
        VisitResult::PreserveHtml => replace_figure_output(
            output,
            safe_start,
            &crate::converter::utility::serialization::serialize_node(node_handle, parser),
        ),
        VisitResult::Error(error) => record_visitor_error(handler.ctx, error),
    }
}

#[cfg(feature = "visitor")]
fn ensure_figure_trailing_blank_line(output: &mut String) {
    if !output.ends_with('\n') {
        output.push_str("\n\n");
    } else if !output.ends_with("\n\n") {
        output.push('\n');
    }
}

#[cfg(feature = "visitor")]
fn replace_figure_output(output: &mut String, start: usize, replacement: &str) {
    output.truncate(start);
    output.push_str(replacement);
}

#[cfg(feature = "visitor")]
fn record_visitor_error(ctx: &super::Context, error: String) {
    if ctx.visitor_error.borrow().is_none() {
        *ctx.visitor_error.borrow_mut() = Some(error);
    }
}

/// Handles the `<figcaption>` element.
///
/// A figcaption element contains text that describes or supplements the figure.
/// It is rendered as emphasized (italic) text to distinguish it from regular content.
///
/// # Behavior
///
/// - Content is collected and trimmed
/// - Non-empty content is wrapped in `*text*` (emphasis) markers
/// - Proper spacing is maintained around the caption
///
/// # Implementation Details
///
/// The handler:
/// 1. Collects and processes all children
/// 2. Checks for existing output and adds spacing as needed
/// 3. Wraps content in emphasis markers: `*caption*`
/// 4. Ensures proper blank-line spacing after the caption
#[cfg_attr(not(feature = "visitor"), allow(unused_variables))]
pub fn handle_figcaption(
    _tag_name: &str,
    node_handle: &crate::dom::NodeHandle,
    parser: &crate::dom::Parser,
    output: &mut String,
    handler: super::HandlerContext<'_>,
) {
    let mut children = Vec::new();
    let Some(opened) = open_figcaption(node_handle, parser, handler, &mut children) else {
        return;
    };
    let mut text = String::new();
    let caption_ctx = opened
        .scope
        .as_deref()
        .unwrap_or(handler.ctx)
        .with_inline_break_owner(&text);
    for child in &children {
        super::walk_node(
            child,
            parser,
            &mut text,
            super::HandlerContext::new(handler.options, &caption_ctx, handler.depth + 1, handler.dom_ctx),
        );
    }
    close_figcaption(&text, node_handle, parser, output, handler);
}

pub fn open_figcaption(
    node_handle: &crate::dom::NodeHandle,
    parser: &crate::dom::Parser,
    handler: super::HandlerContext<'_>,
    children: &mut Vec<crate::dom::NodeHandle>,
) -> Option<crate::converter::walk::Open> {
    let Some(crate::dom::Node::Tag(tag)) = node_handle.get(parser) else {
        return None;
    };
    children.extend(tag.children().top().iter().copied());
    Some(crate::converter::walk::Open {
        scope: Some(std::rc::Rc::new(super::Context {
            text_in_markers: true,
            ..handler.ctx.clone()
        })),
        close: crate::converter::walk::Close::Capture(crate::converter::walk::CaptureEnd::Figcaption),
    })
}

pub fn close_figcaption(
    content: &str,
    node_handle: &crate::dom::NodeHandle,
    parser: &crate::dom::Parser,
    output: &mut String,
    handler: super::HandlerContext<'_>,
) {
    let Some(crate::dom::Node::Tag(tag)) = node_handle.get(parser) else {
        return;
    };
    #[cfg(not(feature = "visitor"))]
    let _ = tag;
    let mut text = content.to_owned();
    crate::converter::main_helpers::strip_trailing_backslash_breaks_from_fresh_buffer(&mut text, handler.options);
    let text = crate::converter::main_helpers::trim_rendered(&text, handler.options, handler.ctx.in_code);
    if text.is_empty() {
        return;
    }
    #[cfg(feature = "visitor")]
    if visit_figcaption(tag, node_handle, parser, output, text, handler) {
        return;
    }
    separate_caption(output, handler);
    use crate::converter::inline::wrapped::{needs_block_wrapping, wrap_block_runs};
    let symbol = handler.options.strong_em_symbol;
    if needs_block_wrapping(text) {
        let marker = symbol.to_string();
        output.push_str(&wrap_block_runs(text, &marker, &marker));
    } else {
        output.push(symbol);
        output.push_str(text);
        output.push(symbol);
    }
    output.push_str("\n\n");
}

#[cfg(feature = "visitor")]
fn visit_figcaption(
    tag: &crate::dom::HTMLTag<'_>,
    node_handle: &crate::dom::NodeHandle,
    parser: &crate::dom::Parser,
    output: &mut String,
    text: &str,
    handler: super::HandlerContext<'_>,
) -> bool {
    use crate::visitor::{NodeContext, NodeType, VisitResult};

    let Some(visitor_handle) = handler.ctx.visitor.as_ref() else {
        return false;
    };
    let node_id = node_handle.get_inner();
    let parent_tag = handler.dom_ctx.parent_tag_name(node_id, parser);
    let node_ctx = NodeContext::with_lazy_attributes(
        NodeType::Figcaption,
        Cow::Borrowed("figcaption"),
        tag,
        handler.depth,
        handler.dom_ctx.get_sibling_index(node_id).unwrap_or(0),
        parent_tag.map(Cow::Borrowed),
        false,
    );
    let visit_result = visitor_handle
        .lock()
        .expect("visitor mutex poisoned")
        .visit_figcaption(&node_ctx, text);
    match visit_result {
        VisitResult::Continue => false,
        VisitResult::Skip => true,
        VisitResult::Custom(custom) => {
            separate_caption(output, handler);
            output.push_str(&custom);
            if !custom.ends_with('\n') {
                output.push_str("\n\n");
            }
            true
        }
        VisitResult::PreserveHtml => {
            output.push_str(&crate::converter::utility::serialization::serialize_node(
                node_handle,
                parser,
            ));
            true
        }
        VisitResult::Error(error) => {
            record_visitor_error(handler.ctx, error);
            true
        }
    }
}

/// The context for what a figure holds, with the answer whether the list item is still open where
/// the figure is written.
///
/// ~keep Only the caption uses the answer. The other blocks keep the one they had, because a
/// ~keep figure can be written where the item is open and `nested_block_context` does not see it,
/// ~keep such as after a table or a marker without its space.
fn caption_context(output: &str, ctx: &super::Context, options: &crate::options::ConversionOptions) -> super::Context {
    let probe = super::Context {
        list_item_open: ctx.figure_item_open.unwrap_or(ctx.list_item_open),
        ..ctx.clone()
    };
    let open = crate::converter::list::utils::nested_block_context(output, &probe, options).list_item_open;
    super::Context {
        figure_item_open: Some(open),
        figure_joined: Some(JoinedImages::default()),
        item_lines: crate::converter::list::utils::ItemLineScan::new_item(),
        ..ctx.clone()
    }
}

/// Whether a block written in this context is placed in a list item.
const fn in_item(ctx: &super::Context) -> bool {
    ctx.in_list_item && !ctx.in_table_cell && !ctx.convert_as_inline
}

/// Remove the line end or the space that the figure holds before an image.
///
/// ~keep In a list item the spaces that start a block are the item's indent. Taking one of them ends
/// ~keep the item, or turns the image into an indented code block once the column is 5 or more.
fn join_images(content: &str, in_item: bool) -> String {
    let joined = content.replace("\n![", "![");
    let mut result = String::with_capacity(joined.len());
    let mut copied = 0;
    let mut searched = 0;
    let mut line_start = 0;
    for (position, _) in joined.match_indices(" ![") {
        if let Some(end) = joined[searched..position].rfind('\n') {
            line_start = searched + end + 1;
        }
        searched = position;
        let is_indent = in_item
            && joined[..line_start].ends_with("\n\n")
            && joined[line_start..position].bytes().all(|byte| byte == b' ');
        if !is_indent && !follows_list_marker(&joined[line_start..=position]) {
            result.push_str(&joined[copied..position]);
            copied = position + 1;
        }
    }
    result.push_str(&joined[copied..]);
    result
}

/// The buffer whose images were last joined, where its content ended, and the text ending there.
#[derive(Debug, Clone, Default)]
pub struct JoinedImages(std::rc::Rc<std::cell::RefCell<Option<(usize, usize, String)>>>);

/// Enough of the text before the joined end to notice another buffer at the same address.
const CHECKED_BYTES: usize = 64;

/// Join the lines before images that the figure wrote since its last caption.
///
/// ~keep Reading the whole buffer for each caption takes quadratic time. The stored end counts only
/// ~keep while the text ending there is unchanged: a visitor can truncate a buffer that then grows
/// ~keep again, and a later buffer can have the address of a dropped one.
fn join_new_image_lines(output: &mut String, joined: &JoinedImages) {
    let buffer = output.as_ptr() as usize;
    let start = joined
        .0
        .borrow()
        .as_ref()
        .filter(|(last_buffer, end, text)| {
            let checked = end.checked_sub(text.len()).and_then(|from| output.get(from..*end));
            *last_buffer == buffer && checked == Some(text.as_str())
        })
        .map_or(0, |(_, end, _)| *end);
    if output[start..].contains("\n![") {
        let tail = output[start..].replace("\n![", "![");
        output.truncate(start);
        output.push_str(&tail);
    }
    let end = output.trim_end().len();
    let from = crate::converter::utility::content::floor_char_boundary(output, end.saturating_sub(CHECKED_BYTES));
    *joined.0.borrow_mut() = Some((output.as_ptr() as usize, end, output[from..end].to_string()));
}

/// Whether `line`, up to and with a space, is list markers and a task box before that space, after
/// any quote prefixes.
///
/// ~keep That space is part of the marker: without it the line is no list item.
fn follows_list_marker(line: &str) -> bool {
    const BEFORE_MARKER: [char; 3] = [' ', '\t', '>'];
    let mut rest = line.trim_start_matches(BEFORE_MARKER);
    let mut has_marker = false;
    while let Some(next) = crate::converter::list::utils::strip_leading_bare_marker(rest) {
        // ~keep A marker can open a quote, which then holds the next marker.
        rest = if next.starts_with('>') {
            next.trim_start_matches(BEFORE_MARKER)
        } else {
            next
        };
        has_marker = true;
    }
    has_marker && matches!(rest, "" | "[ ] " | "[x] ")
}

/// Start the caption after what the figure holds before it.
///
/// ~keep A caption that opens the figure gets no indent: the figure starts at the content column,
/// ~keep and four spaces at its start are read as an indented code block (#819).
fn separate_caption(output: &mut String, handler: super::HandlerContext<'_>) {
    if output.is_empty() {
        return;
    }
    let ctx = handler.ctx;
    if in_item(ctx) && !output.trim_ascii_start().is_empty() {
        // ~keep The figure joins these lines when it closes. Left apart, an image at the start of a
        // ~keep line reads as content that ended the item. A caption outside a figure shares its
        // ~keep buffer with the document, which stays as it is.
        if let Some(joined) = ctx.figure_joined.as_ref() {
            join_new_image_lines(output, joined);
        }
        let caption_ctx = super::Context {
            list_item_open: ctx.figure_item_open.unwrap_or(ctx.list_item_open),
            ..ctx.clone()
        };
        crate::converter::list::utils::start_block_in_list_item(output, &caption_ctx, handler.options);
        return;
    }
    if output.ends_with("```\n") {
        output.push('\n');
        return;
    }
    while output.ends_with(' ') || output.ends_with('\t') {
        output.pop();
    }
    if output.ends_with('\n') && !output.ends_with("\n\n") {
        output.push('\n');
    } else if !output.ends_with('\n') {
        output.push_str("\n\n");
    }
}

/// Dispatcher for figure-related elements.
///
/// Routes `<figure>` and `<figcaption>` elements to their respective handlers.
pub fn handle(
    tag_name: &str,
    node_handle: &crate::dom::NodeHandle,
    parser: &crate::dom::Parser,
    output: &mut String,
    handler: super::HandlerContext<'_>,
) {
    match tag_name {
        "figure" => handle_figure(tag_name, node_handle, parser, output, handler),
        "figcaption" => handle_figcaption(tag_name, node_handle, parser, output, handler),
        _ => {}
    }
}

pub fn open_figure(
    site: crate::converter::inline::HandlerContext<'_>,
    children: &mut Vec<crate::dom::NodeHandle>,
) -> Option<crate::converter::walk::Open> {
    let node_handle = site.node_handle;
    let parser = site.parser;
    let output = site.output;
    #[cfg(feature = "visitor")]
    let handler = super::HandlerContext::new(site.options, site.context, site.depth, site.dom_context);
    let Some(crate::dom::Node::Tag(tag)) = node_handle.get(parser) else {
        return None;
    };
    #[cfg(feature = "visitor")]
    if visit_figure_start(tag, node_handle, parser, output, handler) {
        return None;
    }
    children.extend(tag.children().top().iter().copied());
    let figure_ctx = caption_context(output, site.context, site.options);
    Some(crate::converter::walk::Open {
        scope: Some(std::rc::Rc::new(figure_ctx)),
        close: crate::converter::walk::Close::Capture(crate::converter::walk::CaptureEnd::Figure(output.len())),
    })
}

pub fn close_figure(
    figure_start: usize,
    content: &str,
    node_handle: &crate::dom::NodeHandle,
    parser: &crate::dom::Parser,
    output: &mut String,
    handler: super::HandlerContext<'_>,
) {
    let Some(crate::dom::Node::Tag(tag)) = node_handle.get(parser) else {
        return;
    };
    #[cfg(not(feature = "visitor"))]
    let _ = (tag, figure_start);
    let mut figure_content = content.to_owned();
    // ~keep A trailing <br> run with no following sibling has no next dispatch to catch
    // ~keep it in `walk_node`'s pre-block-dispatch strip, since the figure's content is
    // ~keep simply finished here — so this closes its own trailing run the same way
    // ~keep `paragraph.rs` closes its own (issue #464 follow-up). `trim_matches` below
    // ~keep does not treat `\` as trimmable, so it cannot clean this up on its own.
    crate::converter::main_helpers::strip_trailing_backslash_breaks_from_fresh_buffer(
        &mut figure_content,
        handler.options,
    );

    figure_content = join_images(&figure_content, in_item(handler.ctx));

    let content = figure_content
        .trim_start_matches('\n')
        .trim_end_matches(['\n', ' ', '\t']);
    // ~keep Keep the code renderer's four-space prefix, but strip ordinary figure padding (#819).
    let trimmed = if handler.options.code_block_style == crate::options::CodeBlockStyle::Indented
        && content.starts_with("    ")
    {
        content
    } else {
        content.trim_start_matches([' ', '\t'])
    };
    if !trimmed.is_empty() {
        crate::converter::block::div::push_block(output, handler.options, handler.ctx, trimmed);
    }

    #[cfg(feature = "visitor")]
    visit_figure_end(tag, node_handle, parser, output, figure_start, handler);
}

#[cfg(test)]
mod tests {
    #[test]
    fn figure_caption_separated_from_image() {
        let html = r#"<figure><img src="photo.jpg" alt="Photo"><figcaption>A nice photo</figcaption></figure>"#;
        let result = crate::convert(html, None).unwrap();
        let content = result.content.unwrap_or_default();
        assert!(
            content.contains("![Photo](photo.jpg)"),
            "image should be present: {content}"
        );
        assert!(content.contains("A nice photo"), "caption should be present: {content}");
        let lines: Vec<&str> = content.lines().filter(|l| !l.trim().is_empty()).collect();
        let img_line = lines.iter().position(|l| l.contains("![")).unwrap_or(999);
        let cap_line = lines.iter().position(|l| l.contains("A nice photo")).unwrap_or(999);
        assert!(
            cap_line > img_line,
            "caption should be on a separate line after image, lines: {lines:?}"
        );
    }
}
