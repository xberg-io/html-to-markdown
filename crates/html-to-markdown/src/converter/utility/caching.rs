//! Performance caching utilities.
//!
//! Caching mechanisms for expensive operations during conversion, including
//! DOM context building.

use crate::converter::DomContext;
use crate::converter::dom_context::{LineEndOwner, NO_NODE};
use crate::converter::main_helpers::is_inline_element;
use crate::converter::utility::content::normalized_tag_name;

#[cfg(test)]
thread_local! {
    pub(crate) static DOM_CONTEXT_BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn inline_like_value(node_handle: crate::dom::NodeHandle, parser: &crate::dom::Parser) -> Option<bool> {
    match node_handle.get(parser) {
        Some(crate::dom::Node::Tag(tag)) => {
            let name = normalized_tag_name(tag.name().as_utf8_str());
            Some(is_inline_element(&name) || matches!(name.as_ref(), "script" | "style"))
        }
        Some(crate::dom::Node::Raw(raw)) if raw.as_utf8_str().trim().is_empty() => None,
        Some(crate::dom::Node::Raw(_)) => Some(false),
        Some(crate::dom::Node::Comment(_)) | None => None,
    }
}

fn cache_sibling_context(siblings: &[crate::dom::NodeHandle], parser: &crate::dom::Parser, ctx: &mut DomContext) {
    let mut previous_tag = None;
    for sibling in siblings {
        let id = sibling.get_inner();
        ctx.ensure_capacity(id);
        ctx.prev_tag_map[id as usize] = previous_tag.unwrap_or(NO_NODE);
        match sibling.get(parser) {
            Some(crate::dom::Node::Tag(_)) => previous_tag = Some(id),
            Some(crate::dom::Node::Raw(raw)) if !raw.as_utf8_str().trim().is_empty() => previous_tag = None,
            _ => {}
        }
    }

    let mut next_inline_like = false;
    let mut next_tag = None;
    let mut next_whitespace = false;
    let mut following_content = crate::converter::utility::siblings::FollowingContent::Absent;
    for sibling in siblings.iter().rev() {
        let id = sibling.get_inner();
        ctx.ensure_capacity(id);
        ctx.next_inline_like_map[id as usize] = next_inline_like;
        ctx.next_tag_map[id as usize] = next_tag.unwrap_or(NO_NODE);
        ctx.next_whitespace_map[id as usize] = next_whitespace;
        // ~keep Blank text and comments inherit the same following-content answer. Recording
        // ~keep it during this reverse walk avoids a suffix scan for every form-feed text (#791).
        crate::converter::utility::siblings::count_following_content_read();
        ctx.following_content_map[id as usize] = following_content;

        match sibling.get(parser) {
            Some(crate::dom::Node::Tag(_)) => {
                next_inline_like = inline_like_value(*sibling, parser).unwrap_or(false);
                next_tag = Some(id);
                next_whitespace = false;
                following_content = if next_inline_like {
                    crate::converter::utility::siblings::FollowingContent::Inline
                } else {
                    crate::converter::utility::siblings::FollowingContent::NotInline
                };
            }
            Some(crate::dom::Node::Raw(raw)) => {
                let is_whitespace = raw.as_utf8_str().trim().is_empty();
                if !is_whitespace {
                    next_inline_like = false;
                    next_tag = None;
                    following_content = if raw.as_utf8_str().starts_with(char::is_whitespace) {
                        crate::converter::utility::siblings::FollowingContent::NotInline
                    } else {
                        crate::converter::utility::siblings::FollowingContent::Inline
                    };
                }
                next_whitespace = is_whitespace;
            }
            Some(crate::dom::Node::Comment(_)) | None => {}
        }
    }
}

/// Build a DOM context with hierarchical node information.
///
/// Pre-computes parent-child relationships, sibling indices, and caches
/// tag information for efficient DOM navigation during conversion.
#[must_use]
pub fn build_dom_context(dom: &crate::dom::VDom, parser: &crate::dom::Parser, _input_len: usize) -> DomContext {
    #[cfg(test)]
    DOM_CONTEXT_BUILDS.with(|builds| builds.set(builds.get() + 1));
    let mut ctx = DomContext {
        parent_map: Vec::new(),
        literal_pre_map: Vec::new(),
        line_end_owner_map: Vec::new(),
        sibling_index_map: Vec::new(),
        root_children: dom.children().iter().copied().collect(),
        tag_name_ids: Vec::new(),
        tag_infos: Vec::new(),
        tag_name_index: std::collections::HashMap::new(),
        next_inline_like_map: Vec::new(),
        prev_tag_map: Vec::new(),
        next_tag_map: Vec::new(),
        next_whitespace_map: Vec::new(),
        following_content_map: Vec::new(),
        table_content_summary_cache: std::cell::RefCell::new(std::collections::HashMap::new()),
        datalist_content_cache: std::cell::RefCell::new(std::collections::HashMap::new()),
        holds_text_cache: std::cell::RefCell::new(std::collections::HashMap::new()),
        silent_heading_images: std::cell::RefCell::new(std::collections::HashSet::new()),
        blank_passthrough_renders: std::cell::RefCell::new(std::collections::HashSet::new()),
        authored_break_cache: std::cell::RefCell::new(std::collections::HashMap::new()),
        omitted_break_owners: std::cell::RefCell::new(std::collections::HashSet::new()),
    };

    // ~keep Node ids index `dom.nodes()`, so the arena length is an exact upper bound on them.
    // ~keep Sizing every map once here replaces incremental grows with one allocation per map.
    if let Some(highest_node_id) = dom.nodes().len().checked_sub(1).and_then(|id| u32::try_from(id).ok()) {
        ctx.ensure_capacity(highest_node_id);
    }

    for (index, child_handle) in dom.children().iter().enumerate() {
        let id = child_handle.get_inner();
        ctx.ensure_capacity(id);
        ctx.sibling_index_map[id as usize] = index as u32;
        record_node_hierarchy(*child_handle, None, parser, &mut ctx);
    }
    cache_sibling_context(dom.children(), parser, &mut ctx);

    // ~keep The name index only serves the build; the interned entries keep their own names.
    ctx.tag_name_index = std::collections::HashMap::new();

    ctx
}

/// Record node hierarchy into DOM context.
///
/// Builds the complete parent-child relationship map for efficient tree traversal.
pub fn record_node_hierarchy(
    node_handle: crate::dom::NodeHandle,
    parent: Option<u32>,
    parser: &crate::dom::Parser,
    ctx: &mut DomContext,
) {
    let mut work = vec![(node_handle, parent)];
    while let Some((node_handle, parent)) = work.pop() {
        let id = node_handle.get_inner();
        ctx.ensure_capacity(id);
        ctx.parent_map[id as usize] = parent.unwrap_or(NO_NODE);
        // ~keep Preserve literal pre ownership at every depth without rescanning ancestors (#868).
        ctx.literal_pre_map[id as usize] = parent
            .and_then(|parent| ctx.literal_pre_map.get(parent as usize))
            .copied()
            .unwrap_or(false);
        ctx.line_end_owner_map[id as usize] = parent
            .and_then(|parent| ctx.line_end_owner_map.get(parent as usize))
            .copied()
            .flatten();

        if let Some(crate::dom::Node::Tag(tag)) = node_handle.get(parser) {
            ctx.literal_pre_map[id as usize] |= tag.name().as_utf8_str().eq_ignore_ascii_case("pre");
            let name = tag.name().as_utf8_str();
            // ~keep Code renders its entire subtree literally, including a nested del (#868).
            if name.eq_ignore_ascii_case("code") {
                ctx.line_end_owner_map[id as usize] = Some(LineEndOwner::Code);
            } else if name.eq_ignore_ascii_case("del")
                && ctx.line_end_owner_map[id as usize] != Some(LineEndOwner::Code)
            {
                ctx.line_end_owner_map[id as usize] = Some(LineEndOwner::Del);
            }

            let normalized = normalized_tag_name(tag.name().as_utf8_str()).into_owned();
            ctx.tag_name_ids[id as usize] = ctx.intern_tag_name(normalized);

            let tag_children = tag.children();
            let children = tag_children.top().as_slice();
            for (index, child) in children.iter().enumerate() {
                let child_id = child.get_inner();
                ctx.ensure_capacity(child_id);
                ctx.sibling_index_map[child_id as usize] = index as u32;
                work.push((*child, Some(id)));
            }
            cache_sibling_context(children, parser, ctx);
        }
    }
}
