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
        ctx.set_prev_tag(id, previous_tag);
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
        ctx.set_next_inline_like(id, next_inline_like);
        ctx.set_next_tag(id, next_tag);
        ctx.set_next_whitespace(id, next_whitespace);
        // ~keep Blank text and comments inherit the same following-content answer. Recording
        // ~keep it during this reverse walk avoids a suffix scan for every form-feed text (#791).
        crate::converter::utility::siblings::count_following_content_read();
        ctx.set_following_content(id, following_content);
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
        node_flags: Vec::new(),
        sibling_index_map: Vec::new(),
        root_children: dom.children().iter().copied().collect(),
        tag_name_ids: crate::converter::dom_context::TagNameIds::default(),
        tag_infos: Vec::new(),
        tag_name_index: std::collections::HashMap::new(),
        prev_tag_links: crate::converter::dom_context::TagSiblingLinks::default(),
        next_tag_links: crate::converter::dom_context::TagSiblingLinks::default(),
        table_content_summary_cache: std::cell::RefCell::new(std::collections::HashMap::new()),
        datalist_content_cache: std::cell::RefCell::new(std::collections::HashMap::new()),
        holds_text_cache: std::cell::RefCell::new(std::collections::HashMap::new()),
        silent_heading_images: std::cell::RefCell::new(std::collections::HashSet::new()),
        blank_passthrough_renders: std::cell::RefCell::new(std::collections::HashSet::new()),
        authored_break_cache: std::cell::RefCell::new(std::collections::HashMap::new()),
        omitted_break_owners: std::cell::RefCell::new(std::collections::HashSet::new()),
        first_list_item: None,
        holders_of_lists: std::collections::HashSet::new(),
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

/// Record `ancestor` and every element above it as holding a list.
///
/// ~keep It stops at the first one that is recorded already, so the lists of a deep page do not
/// ~keep each walk all of it.
fn record_holders_of_lists(mut ancestor: Option<u32>, ctx: &mut DomContext) {
    while let Some(id) = ancestor {
        if !ctx.holders_of_lists.insert(id) {
            return;
        }
        ancestor = ctx.parent_of(id);
    }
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
    // ~keep Each open element keeps its children as the slice that the DOM already holds, and
    // ~keep the index of the next child to read. A work list of every child made the build cost
    // ~keep sixteen bytes per node of the page, on top of the context it was building.
    let mut open: Vec<(&[crate::dom::NodeHandle], usize, u32)> = Vec::new();
    let mut next = Some((node_handle, parent));
    while let Some((node_handle, parent)) = next.take() {
        let id = node_handle.get_inner();
        ctx.ensure_capacity(id);
        ctx.parent_map[id as usize] = parent.unwrap_or(NO_NODE);
        // ~keep Preserve literal pre ownership at every depth without rescanning ancestors (#868).
        let literal_pre = parent.is_some_and(|parent| ctx.literal_pre(parent));
        ctx.set_literal_pre(id, literal_pre);
        let line_end_owner = parent.and_then(|parent| ctx.line_end_owner(parent));
        ctx.set_line_end_owner(id, line_end_owner);

        if let Some(crate::dom::Node::Tag(tag)) = node_handle.get(parser) {
            let literal_pre = ctx.literal_pre(id) || tag.name().as_utf8_str().eq_ignore_ascii_case("pre");
            ctx.set_literal_pre(id, literal_pre);
            let name = tag.name().as_utf8_str();
            // ~keep Code renders its entire subtree literally, including a nested del (#868).
            if name.eq_ignore_ascii_case("code") {
                ctx.set_line_end_owner(id, Some(LineEndOwner::Code));
            } else if name.eq_ignore_ascii_case("del") && ctx.line_end_owner(id) != Some(LineEndOwner::Code) {
                ctx.set_line_end_owner(id, Some(LineEndOwner::Del));
            }

            if name.eq_ignore_ascii_case("li") {
                ctx.first_list_item = Some(ctx.first_list_item.map_or(id, |first| first.min(id)));
            }
            if name.eq_ignore_ascii_case("ul") || name.eq_ignore_ascii_case("ol") {
                record_holders_of_lists(parent, ctx);
            }

            let normalized = normalized_tag_name(tag.name().as_utf8_str()).into_owned();
            let name_id = ctx.intern_tag_name(normalized);
            ctx.set_tag_name_id(id, name_id);

            let tag_children = tag.children();
            let children = tag_children.top().as_slice();
            for (index, child) in children.iter().enumerate() {
                let child_id = child.get_inner();
                ctx.ensure_capacity(child_id);
                ctx.sibling_index_map[child_id as usize] = index as u32;
            }
            cache_sibling_context(children, parser, ctx);
            // ~keep The children are read from the last one, as the work list read them.
            if !children.is_empty() {
                open.push((children, children.len(), id));
            }
        }

        loop {
            match open.last_mut() {
                Some((children, position, parent)) if *position > 0 => {
                    *position -= 1;
                    next = Some((children[*position], Some(*parent)));
                    break;
                }
                Some(_) => {
                    open.pop();
                }
                None => break,
            }
        }
    }
}
