//! What an element writes, as far as the text beside it has to know.

use super::is_block_level_name;
use super::line_start::CONTEXT_NODES;
use crate::converter::inline::HandlerContext;
use crate::converter::preprocessing_helpers::should_drop_for_preprocessing;
use crate::converter::text_node::TextSite;
use crate::dom::{Node, NodeHandle};
use crate::options::{OutputFormat, PreprocessingPreset};

/// Whether `name` is an element that may end a block of its own after what it writes.
pub(super) fn writes_blocks(name: &str) -> bool {
    matches!(
        name,
        "audio" | "iframe" | "meter" | "output" | "progress" | "textarea" | "video"
    )
}

/// Whether the element `id` writes neither itself nor what it holds.
pub(super) fn is_silent(id: u32, name: &str, tag: &crate::dom::HTMLTag<'_>, site: TextSite<'_>) -> bool {
    let stripped = |name: &str| site.ctx.strip_tags.contains(name);
    // ~keep The walk applies preprocessing before `strip_tags`, so a dropped element writes nothing
    // ~keep even when it is also stripped. Only the aggressive preset drops inline elements. A dropped
    // ~keep block is left out here: the output shows what it did to the line.
    let preprocessed_away = site.options.preprocessing.preset == PreprocessingPreset::Aggressive
        && !is_block_level_name(name, false)
        && should_drop_for_preprocessing(name, tag, site.options, false);
    // ~keep A stripped element gives its text to the page: so do `rp` under a stripped `ruby`.
    let dropped = preprocessed_away
        || (!stripped(name) && matches!(name, "head" | "noscript" | "script" | "style" | "template" | "title"));
    let ruby_parenthesis = name == "rp"
        && !stripped(name)
        && !stripped("ruby")
        && site.dom_ctx.parent_tag_name(id, site.parser) == Some("ruby");
    site.ctx.excluded_node_ids.contains(&id)
        || dropped
        || ruby_parenthesis
        || matches!(
            object_output(&NodeHandle::new(id), name, tag, site),
            Some(ObjectOutput::Nothing)
        )
}

/// What an element that holds no text of the page writes.
pub(super) enum ObjectOutput {
    Nothing,
    /// White space alone, such as an `alt` of spaces.
    Space(String),
    /// Marks or other text.
    Something,
    /// Nothing is known: a visitor decides, or the element is too large to read.
    Unknown,
}

/// What the `img`, `graphic`, `svg` or `input` of `handle` writes, `None` for another element and
/// for a stripped one, whose children are written. The handler of each element is asked.
pub(super) fn object_output(
    handle: &NodeHandle,
    name: &str,
    tag: &crate::dom::HTMLTag<'_>,
    site: TextSite<'_>,
) -> Option<ObjectOutput> {
    if !matches!(name, "img" | "graphic" | "svg" | "input") || site.ctx.strip_tags.contains(name) {
        return None;
    }
    if site.ctx.preserve_tags.contains(name) {
        return Some(ObjectOutput::Something);
    }
    // ~keep The box of a task item is written by the item. Markdown reads a paragraph after it.
    if site.ctx.task_checkbox == Some(*handle) && site.options.output_format == OutputFormat::Markdown {
        return Some(ObjectOutput::Something);
    }
    #[cfg(feature = "visitor")]
    if site.ctx.visitor.is_some() {
        return Some(ObjectOutput::Unknown);
    }
    // ~keep A large graphic is not read, so the output decides.
    let is_large = || {
        site.dom_ctx
            .children_of(handle.get_inner(), site.parser)
            .is_some_and(|children| !holds_few_nodes(children, site))
    };
    if name == "svg" && is_large() {
        return Some(ObjectOutput::Unknown);
    }
    let text = match name {
        "img" | "graphic" => {
            let mut scratch = String::new();
            let handler = HandlerContext {
                node_handle: handle,
                parser: site.parser,
                output: &mut scratch,
                options: site.options,
                context: site.ctx,
                depth: 0,
                dom_context: site.dom_ctx,
            };
            if name == "img" {
                crate::converter::handlers::image::text_in_place_of_image(tag, &handler)
            } else {
                crate::converter::handlers::graphic::text_in_place_of_graphic(tag, &handler)
            }
        }
        "svg" => {
            crate::converter::media::svg::writes_no_graphic(tag, site.parser, site.options, site.ctx).then(String::new)
        }
        // ~keep An input writes its state only in a cell of inputs.
        _ => (!site.ctx.in_cell_of_inputs).then(String::new),
    };
    Some(match text {
        Some(text) if text.is_empty() => ObjectOutput::Nothing,
        Some(text) if text.trim().is_empty() => ObjectOutput::Space(text),
        _ => ObjectOutput::Something,
    })
}

/// Whether `tag` is a media element that writes its address as a link.
pub(super) fn writes_media_link(name: &str, tag: &crate::dom::HTMLTag<'_>, site: TextSite<'_>) -> bool {
    let choice = site.options.inline_data_media;
    let address = match name {
        "audio" | "video" => crate::converter::media::embedded::media_element_src(tag, site.parser, choice),
        "iframe" => crate::converter::utility::attributes::decoded_attribute(tag, "src").unwrap_or_default(),
        _ => return false,
    };
    !address.is_empty() && site.ctx.inline_data_treatment(choice, &address) == crate::options::InlineDataMedia::Keep
}

/// Whether `name` is an element that writes nothing where it holds nothing.
fn is_empty_when_bare(name: &str) -> bool {
    matches!(
        name,
        "b" | "big" | "cite" | "dfn" | "div" | "em" | "font" | "i" | "label" | "mark" | "p" | "s" | "small"
    ) || matches!(
        name,
        "source" | "span" | "strong" | "sub" | "sup" | "track" | "u" | "var" | "wbr"
    )
}

/// Whether `children` may write anything. Only white space, comments, silent elements and bare
/// elements that are known to write nothing count as nothing: everything else, and a walk that
/// runs out of budget, may write.
fn holds_output(children: &[NodeHandle], site: TextSite<'_>) -> bool {
    let mut pending: Vec<&NodeHandle> = children.iter().take(CONTEXT_NODES + 1).collect();
    let mut nodes = 0usize;
    while let Some(handle) = pending.pop() {
        nodes += 1;
        if nodes > CONTEXT_NODES {
            return true;
        }
        match handle.get(site.parser) {
            Some(Node::Raw(raw)) => {
                if !crate::text::decode_html_entities_cow(&raw.as_utf8_str())
                    .trim()
                    .is_empty()
                {
                    return true;
                }
            }
            Some(Node::Tag(tag)) => {
                let id = handle.get_inner();
                let Some(info) = site.dom_ctx.tag_info(id, site.parser) else {
                    return true;
                };
                let name = info.name.as_str();
                if is_silent(id, name, tag, site) {
                    continue;
                }
                let bare = is_empty_when_bare(name)
                    || (name == "a" && tag.attributes().get("href").is_none())
                    || (writes_blocks(name) && !writes_media_link(name, tag, site));
                if !bare || site.ctx.preserve_tags.contains(name) {
                    return true;
                }
                // ~keep A frame writes its address alone, never what it holds.
                if name != "iframe"
                    && let Some(children) = site.dom_ctx.children_of(id, site.parser)
                {
                    pending.extend(children.iter().take(CONTEXT_NODES + 1));
                }
            }
            _ => {}
        }
    }
    false
}

/// Whether the element of `handle`, of the kinds [`writes_blocks`] names or `math`, writes
/// nothing. A visitor writes what it likes, so with one the element may write.
pub(super) fn writes_nothing(
    handle: &NodeHandle,
    name: &str,
    tag: &crate::dom::HTMLTag<'_>,
    children: &[NodeHandle],
    site: TextSite<'_>,
) -> bool {
    #[cfg(feature = "visitor")]
    if site.ctx.visitor.is_some() {
        return false;
    }
    if site.ctx.preserve_tags.contains(name) {
        return false;
    }
    if name == "math" {
        // ~keep MathML writes brackets and signs for empty operands, so ask what writes it. A
        // ~keep large formula is not read for this.
        return holds_few_nodes(children, site)
            && crate::converter::utility::content::get_math_text_content(
                handle,
                site.parser,
                site.dom_ctx,
                site.options.hidden_content,
            )
            .trim()
            .is_empty();
    }
    !writes_media_link(name, tag, site) && (name == "iframe" || !holds_output(children, site))
}

/// Whether `children` hold no more nodes than the context is read for.
fn holds_few_nodes(children: &[NodeHandle], site: TextSite<'_>) -> bool {
    let mut pending: Vec<u32> = children
        .iter()
        .take(CONTEXT_NODES + 1)
        .map(NodeHandle::get_inner)
        .collect();
    let mut nodes = 0usize;
    while let Some(id) = pending.pop() {
        nodes += 1;
        if nodes > CONTEXT_NODES {
            return false;
        }
        if let Some(children) = site.dom_ctx.children_of(id, site.parser) {
            pending.extend(children.iter().take(CONTEXT_NODES + 1).map(NodeHandle::get_inner));
        }
    }
    true
}
