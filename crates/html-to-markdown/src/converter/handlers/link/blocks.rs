use crate::converter::utility::content::{node_is_block_level, normalized_tag_name};
use crate::converter::{Context, dom_context::DomContext};

/// Partition an anchor's DIRECT children into (inline, block) using `node_is_block_level`
/// (issue #490).
///
/// ~keep Deliberately direct children only, not `collect_link_label_text`'s topmost block
/// ~keep *descendants* (which can sit several inline wrappers deep) -- every byte of the
/// ~keep anchor's content must land in exactly one of the two halves, which is also what
/// ~keep catches a table buried under a block wrapper (`<a><div><table>...`).
pub(super) fn partition_link_children(
    children: &[crate::dom::NodeHandle],
    parser: &crate::dom::Parser,
    dom_ctx: &DomContext,
) -> (Vec<crate::dom::NodeHandle>, Vec<crate::dom::NodeHandle>) {
    children
        .iter()
        .copied()
        .partition(|child| !node_is_block_level(child, parser, dom_ctx))
}

/// Decide whether an anchor's deferred (direct block) children should be rendered as
/// separate blocks after the link, instead of being walked into the inline label
/// (issue #490).
///
/// ~keep A wrapped `<table>` crushed a whole GFM table into the link label: the label would
/// ~keep contain literal `|`/`\n` that either get escaped into noise or, unescaped, corrupt
/// ~keep the OUTER row on reparse. Emitting the table as a separate block after the link is
/// ~keep the only shape that round-trips. Gated on an actual `<table>` inside a deferred
/// ~keep subtree so the common case (a `<p>`/`<div>`-only anchor) pays nothing and behaves
/// ~keep exactly as before. `!ctx.convert_as_inline` and `!ctx.in_heading` are load-bearing,
/// ~keep not polish: a heading's `normalize_heading_text` folds `\n` to spaces, so a block
/// ~keep table inside a heading is no better than the crushed-label bug; an inline context (a
/// ~keep data cell's own label, or this link nested inside an outer link's label) has nowhere
/// ~keep to put a deferred block at all.
///
/// ~keep A layout cell is the exception among inline contexts (issue #503): it converts as
/// ~keep inline only because its row becomes one list item, and that item's text already
/// ~keep holds a bare nested table. Refusing there sent the table through the label, where
/// ~keep `escape_link_label` turned every inner link into `\[One\](/one)` text.
pub(super) fn should_defer_table_blocks(
    ctx: &Context,
    deferred: &[crate::dom::NodeHandle],
    parser: &crate::dom::Parser,
    dom_ctx: &DomContext,
) -> bool {
    (!ctx.convert_as_inline || ctx.in_layout_cell)
        && !ctx.in_heading
        && deferred.iter().any(|handle| subtree_has_table(handle, parser, dom_ctx))
}

/// Short-circuiting DFS: does `handle`'s subtree (itself or any descendant) contain a
/// `<table>`?
///
/// ~keep Checked only against a deferred block child of an `<a>` (issue #490), so the cost
/// ~keep is paid only when the anchor actually has a block child, and the walk stops at the
/// ~keep first `<table>` found regardless of subtree size.
#[allow(clippy::trivially_copy_pass_by_ref)]
fn subtree_has_table(handle: &crate::dom::NodeHandle, parser: &crate::dom::Parser, dom_ctx: &DomContext) -> bool {
    // ~keep Rendering's max_depth does not bound the raw DOM scanned here (issue #923).
    let mut pending = vec![*handle];
    while let Some(handle) = pending.pop() {
        let Some(crate::dom::Node::Tag(tag)) = handle.get(parser) else {
            continue;
        };
        if normalized_tag_name(tag.name().as_utf8_str()) == "table" {
            return true;
        }
        let descendants_start = pending.len();
        if let Some(children) = dom_ctx.children_of(handle.get_inner(), parser) {
            pending.extend(children.iter().copied());
        } else {
            pending.extend(tag.children().top().iter().copied());
        }
        pending[descendants_start..].reverse();
    }
    false
}
