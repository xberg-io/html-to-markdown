//! DOM context providing efficient access to parent/child relationships and text content.
//!
//! This module defines the `DomContext` structure which is built once during conversion
//! and provides O(1) access to node relationships via precomputed maps.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use crate::converter::main_helpers::is_inline_element;
use crate::converter::utility::content::normalized_tag_name;
use crate::converter::utility::escaping::is_block_level_name;
use crate::converter::utility::white_space::{TextClass, classify_text};
use crate::text;

/// Cached information about an HTML tag element.
///
/// This struct stores pre-computed information about tag elements to avoid
/// repeated parsing during tree traversal.
pub struct TagInfo {
    /// The normalized (lowercase) tag name.
    pub(crate) name: String,
    /// Whether this element behaves like an inline element (including script/style).
    pub(crate) is_inline_like: bool,
    /// Whether this element is a block-level element.
    pub(crate) is_block: bool,
}

/// Memoized summary of a `<table>` element's full subtree (including nested tables):
/// whether it contains non-whitespace text, links, header cells, or a caption.
///
/// ~keep Caching this per table node (see [`DomContext::cached_table_content_summary`]) is
/// ~keep what keeps `scanner::scan_table` linear across a chain of nested tables — without it,
/// ~keep every table's own full-subtree scan re-walks every table nested below it, an O(n²)
/// ~keep cost documented at `tests/deep_nesting_overflow.rs`.
#[derive(Clone, Copy, Default)]
pub struct TableContentSummary {
    pub(crate) has_text: bool,
    pub(crate) link_count: usize,
    pub(crate) has_header: bool,
    pub(crate) has_caption: bool,
}

impl TableContentSummary {
    pub(crate) const fn merge(&mut self, other: Self) {
        self.has_text |= other.has_text;
        self.link_count += other.link_count;
        self.has_header |= other.has_header;
        self.has_caption |= other.has_caption;
    }

    /// Whether the scan counted nothing.
    pub(crate) const fn is_empty(&self) -> bool {
        !self.has_text && self.link_count == 0 && !self.has_header && !self.has_caption
    }
}

/// The sentinel of an id or index field that names no node.
pub const NO_NODE: u32 = u32::MAX;

/// The bit of [`DomContext::node_flags`] that says a node is inside a literal `<pre>`.
const LITERAL_PRE_BIT: u8 = 1 << 0;
/// The bit of [`DomContext::node_flags`] that says the next meaningful sibling is inline-like.
const NEXT_INLINE_LIKE_BIT: u8 = 1 << 1;
/// The bit of [`DomContext::node_flags`] that says the next node that is not a comment is blank text.
const NEXT_WHITESPACE_BIT: u8 = 1 << 2;
/// The two bits of [`DomContext::node_flags`] that hold the code/del line-end owner.
const LINE_END_OWNER_SHIFT: u32 = 3;
const LINE_END_OWNER_MASK: u8 = 0b11 << LINE_END_OWNER_SHIFT;
/// The two bits of [`DomContext::node_flags`] that hold what follows a node.
const FOLLOWING_SHIFT: u32 = 5;
const FOLLOWING_MASK: u8 = 0b11 << FOLLOWING_SHIFT;

/// A link from each node to the closest tag sibling on one side, stored as a distance in node
/// ids instead of an absolute id.
///
/// ~keep The distances that the links of a document hold sum to at most the node count, so fewer
/// ~keep than `nodes / 65535` links do not fit a `u16`; those keep their absolute id in `far`.
#[derive(Default)]
pub struct TagSiblingLinks {
    near: Vec<u16>,
    far: HashMap<u32, u32>,
}

impl TagSiblingLinks {
    fn ensure_capacity(&mut self, len: usize) {
        if self.near.len() < len {
            self.near.resize(len, 0);
        }
    }

    fn set(&mut self, id: u32, target: Option<u32>) {
        self.ensure_capacity(id as usize + 1);
        let Some(target) = target else {
            self.near[id as usize] = 0;
            self.far.remove(&id);
            return;
        };
        let distance = target.abs_diff(id);
        if distance < u32::from(u16::MAX) {
            self.near[id as usize] = distance as u16;
            self.far.remove(&id);
        } else {
            self.near[id as usize] = u16::MAX;
            self.far.insert(id, target);
        }
    }

    /// Whether the context recorded an answer for `id`.
    pub(crate) fn recorded(&self, id: u32) -> bool {
        self.near.get(id as usize).is_some()
    }

    /// The distance from `id` to its link, or `None` when the link is absent.
    fn distance(&self, id: u32) -> Option<u32> {
        let near = *self.near.get(id as usize)?;
        match near {
            0 => None,
            u16::MAX => self.far.get(&id).map(|target| target.abs_diff(id)),
            distance => Some(u32::from(distance)),
        }
    }

    fn back(&self, id: u32) -> Option<u32> {
        self.distance(id).map(|distance| id - distance)
    }

    fn forward(&self, id: u32) -> Option<u32> {
        self.distance(id).map(|distance| id + distance)
    }
}

/// The interned tag-name id of each node, narrow while the document has few distinct names.
///
/// ~keep A document names a few dozen elements at most, so the id fits a `u16` and the map costs
/// ~keep half of a `u32` per node. A document that interns 65534 names takes the wide map.
pub enum TagNameIds {
    Narrow(Vec<u16>),
    Wide(Vec<u32>),
}

impl Default for TagNameIds {
    fn default() -> Self {
        Self::Narrow(Vec::new())
    }
}

impl TagNameIds {
    fn ensure_capacity(&mut self, len: usize) {
        match self {
            Self::Narrow(ids) if ids.len() < len => ids.resize(len, 0),
            Self::Wide(ids) if ids.len() < len => ids.resize(len, 0),
            _ => {}
        }
    }

    fn get(&self, id: u32) -> u32 {
        match self {
            Self::Narrow(ids) => ids.get(id as usize).copied().unwrap_or(0).into(),
            Self::Wide(ids) => ids.get(id as usize).copied().unwrap_or(0),
        }
    }

    fn set(&mut self, id: u32, value: u32) {
        if let Self::Narrow(ids) = self
            && value >= u32::from(u16::MAX)
        {
            let wide: Vec<u32> = ids.iter().map(|id| u32::from(*id)).collect();
            *self = Self::Wide(wide);
        }
        match self {
            Self::Narrow(ids) => ids[id as usize] = value as u16,
            Self::Wide(ids) => ids[id as usize] = value,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LineEndOwner {
    Code,
    Del,
}

impl LineEndOwner {
    const fn encoded(self) -> u8 {
        match self {
            Self::Code => 1,
            Self::Del => 2,
        }
    }

    const fn decode(bits: u8) -> Option<Self> {
        match bits {
            1 => Some(Self::Code),
            2 => Some(Self::Del),
            _ => None,
        }
    }
}

/// DOM context that provides efficient access to parent/child relationships and text content.
///
/// This context is built once during conversion and provides O(1) access to node relationships
/// via precomputed maps.
pub struct DomContext {
    /// The parent id of each node, or [`NO_NODE`].
    pub(crate) parent_map: Vec<u32>,
    /// The flags of each node: the literal-pre, next-inline, next-blank and line-end-owner
    /// answers, packed into one byte so five per-node maps cost one byte and not five.
    pub(crate) node_flags: Vec<u8>,
    /// The index of each node among its siblings, or [`NO_NODE`].
    pub(crate) sibling_index_map: Vec<u32>,
    pub(crate) root_children: crate::dom::RawChildren,
    /// For each node: 1 + its index in `tag_infos`, or 0 when it is not an element.
    pub(crate) tag_name_ids: TagNameIds,
    /// One entry per distinct normalized tag name in the document.
    pub(crate) tag_infos: Vec<TagInfo>,
    /// The tag name to its entry in `tag_infos`, while the context is built.
    pub(crate) tag_name_index: HashMap<String, u32>,
    /// The closest tag sibling before each node.
    pub(crate) prev_tag_links: TagSiblingLinks,
    /// The closest tag sibling after each node.
    pub(crate) next_tag_links: TagSiblingLinks,
    pub(crate) table_content_summary_cache: RefCell<HashMap<u32, TableContentSummary>>,
    pub(crate) datalist_content_cache: RefCell<HashMap<u32, bool>>,
    /// For each element that [`DomContext::holds_text`] read: whether it holds text.
    pub(crate) holds_text_cache: RefCell<HashMap<u32, bool>>,
    pub(crate) silent_heading_images: RefCell<HashSet<u32>>,
    pub(crate) blank_passthrough_renders: RefCell<HashSet<u32>>,
    pub(crate) authored_break_cache: RefCell<HashMap<u32, bool>>,
    pub(crate) omitted_break_owners: RefCell<HashSet<u32>>,
}

#[cfg(test)]
thread_local! {
    /// The nodes that `DomContext::holds_text` and `DomContext::holds_content` read on this thread.
    pub(crate) static HOLDS_TEXT_NODE_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(crate) static AUTHORED_BREAK_CACHE_STATS: std::cell::Cell<(usize,usize)> = const { std::cell::Cell::new((0,0)) };
    /// Actual emitted bytes examined by observed passthrough registration. ~keep
    pub(crate) static FONT_RENDER_BYTE_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Number of actual observed font registration guards, including length rejections. ~keep
    pub(crate) static FONT_RENDER_GUARD_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Maximum actual sparse observed-font entries and reserved capacity during this test. ~keep
    pub(crate) static FONT_RENDER_SET_STATS: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) };
}

#[cfg(test)]
fn count_node_read() {
    HOLDS_TEXT_NODE_READS.with(|total| total.set(total.get() + 1));
}

#[cfg(not(test))]
const fn count_node_read() {}

/// What one node is to a walk of [`DomContext::holds`].
enum Held {
    /// The node is what the walk looks for.
    Yes,
    /// The node is not.
    No,
    /// The node is an element: the walk reads its nodes.
    Inside,
}

/// The answer that a walk recorded for the element `id`.
fn recorded(record: &RefCell<HashMap<u32, bool>>, id: u32) -> Option<bool> {
    record.borrow().get(&id).copied()
}

impl DomContext {
    pub(crate) fn ensure_capacity(&mut self, id: u32) {
        let idx = id as usize;
        if self.parent_map.len() <= idx {
            let new_len = idx + 1;
            self.parent_map.resize(new_len, NO_NODE);
            self.node_flags.resize(new_len, 0);
            self.sibling_index_map.resize(new_len, NO_NODE);
            self.tag_name_ids.ensure_capacity(new_len);
            self.prev_tag_links.ensure_capacity(new_len);
            self.next_tag_links.ensure_capacity(new_len);
        }
    }

    pub(crate) fn set_prev_tag(&mut self, id: u32, previous: Option<u32>) {
        self.prev_tag_links.set(id, previous);
    }

    pub(crate) fn set_next_tag(&mut self, id: u32, next: Option<u32>) {
        self.next_tag_links.set(id, next);
    }

    pub(crate) fn set_tag_name_id(&mut self, id: u32, name_id: u32) {
        self.tag_name_ids.ensure_capacity(id as usize + 1);
        self.tag_name_ids.set(id, name_id);
    }

    fn flags(&self, id: u32) -> u8 {
        self.node_flags.get(id as usize).copied().unwrap_or(0)
    }

    fn set_flag(&mut self, id: u32, bit: u8, value: bool) {
        let idx = id as usize;
        self.ensure_capacity(id);
        let flags = &mut self.node_flags[idx];
        if value {
            *flags |= bit;
        } else {
            *flags &= !bit;
        }
    }

    pub(crate) fn literal_pre(&self, id: u32) -> bool {
        self.flags(id) & LITERAL_PRE_BIT != 0
    }

    pub(crate) fn set_literal_pre(&mut self, id: u32, value: bool) {
        self.set_flag(id, LITERAL_PRE_BIT, value);
    }

    pub(crate) fn line_end_owner(&self, id: u32) -> Option<LineEndOwner> {
        LineEndOwner::decode((self.flags(id) & LINE_END_OWNER_MASK) >> LINE_END_OWNER_SHIFT)
    }

    pub(crate) fn set_line_end_owner(&mut self, id: u32, owner: Option<LineEndOwner>) {
        let bits = owner.map_or(0, LineEndOwner::encoded) << LINE_END_OWNER_SHIFT;
        let idx = id as usize;
        self.ensure_capacity(id);
        self.node_flags[idx] = (self.node_flags[idx] & !LINE_END_OWNER_MASK) | bits;
    }

    pub(crate) fn next_inline_like_flag(&self, id: u32) -> bool {
        self.flags(id) & NEXT_INLINE_LIKE_BIT != 0
    }

    pub(crate) fn set_next_inline_like(&mut self, id: u32, value: bool) {
        self.set_flag(id, NEXT_INLINE_LIKE_BIT, value);
    }

    pub(crate) fn next_whitespace_flag(&self, id: u32) -> bool {
        self.flags(id) & NEXT_WHITESPACE_BIT != 0
    }

    pub(crate) fn set_next_whitespace(&mut self, id: u32, value: bool) {
        self.set_flag(id, NEXT_WHITESPACE_BIT, value);
    }

    pub(crate) fn following_content(&self, id: u32) -> crate::converter::utility::siblings::FollowingContent {
        use crate::converter::utility::siblings::FollowingContent;
        match (self.flags(id) & FOLLOWING_MASK) >> FOLLOWING_SHIFT {
            1 => FollowingContent::Inline,
            2 => FollowingContent::NotInline,
            _ => FollowingContent::Absent,
        }
    }

    pub(crate) fn set_following_content(
        &mut self,
        id: u32,
        content: crate::converter::utility::siblings::FollowingContent,
    ) {
        use crate::converter::utility::siblings::FollowingContent;
        let bits = match content {
            FollowingContent::Absent => 0,
            FollowingContent::Inline => 1,
            FollowingContent::NotInline => 2,
        } << FOLLOWING_SHIFT;
        let idx = id as usize;
        self.ensure_capacity(id);
        self.node_flags[idx] = (self.node_flags[idx] & !FOLLOWING_MASK) | bits;
    }

    pub(crate) fn parent_of(&self, id: u32) -> Option<u32> {
        self.parent_map
            .get(id as usize)
            .copied()
            .filter(|parent| *parent != NO_NODE)
    }

    /// Whether at least `count` elements with one of the tags `names` are ancestors of `id`.
    pub(crate) fn is_inside(&self, id: u32, names: &[&str], count: usize, parser: &crate::dom::Parser) -> bool {
        std::iter::successors(self.parent_of(id), |&parent| self.parent_of(parent))
            .filter(|&parent| {
                self.tag_info(parent, parser)
                    .is_some_and(|info| names.contains(&info.name.as_str()))
            })
            .nth(count - 1)
            .is_some()
    }

    /// The closest tag sibling before `id`, if the context recorded one.
    pub(crate) fn prev_tag_id(&self, id: u32) -> Option<u32> {
        self.prev_tag_links.back(id)
    }

    pub(crate) fn node_handle(&self, id: u32) -> Option<crate::dom::NodeHandle> {
        self.parent_map
            .get(id as usize)
            .map(|_| crate::dom::NodeHandle::new(id))
    }

    pub(crate) fn children_of<'p>(
        &self,
        id: u32,
        parser: &'p crate::dom::Parser<'_>,
    ) -> Option<&'p crate::dom::RawChildren> {
        match parser.resolve_node_id(id)? {
            crate::dom::Node::Tag(tag) => Some(tag.children().top()),
            _ => None,
        }
    }

    pub(crate) fn sibling_index(&self, id: u32) -> Option<usize> {
        let index = *self.sibling_index_map.get(id as usize)?;
        (index != NO_NODE).then_some(index as usize)
    }

    pub(crate) fn tag_info(&self, id: u32, _parser: &crate::dom::Parser) -> Option<&TagInfo> {
        match self.tag_name_ids.get(id) {
            0 => None,
            name_id => self.tag_infos.get((name_id - 1) as usize),
        }
    }

    /// The entry of `name` in `tag_infos`, adding it when this document has no entry yet.
    pub(crate) fn intern_tag_name(&mut self, name: String) -> u32 {
        if let Some(&name_id) = self.tag_name_index.get(&name) {
            return name_id;
        }
        let is_inline = is_inline_element(&name);
        let is_inline_like = is_inline || matches!(name.as_str(), "script" | "style");
        let is_block = is_block_level_name(&name, is_inline);
        self.tag_infos.push(TagInfo {
            name: name.clone(),
            is_inline_like,
            is_block,
        });
        let name_id = self.tag_infos.len() as u32;
        self.tag_name_index.insert(name, name_id);
        name_id
    }

    pub(crate) fn tag_name_for<'a>(
        &'a self,
        node_handle: crate::dom::NodeHandle,
        parser: &'a crate::dom::Parser,
    ) -> Option<std::borrow::Cow<'a, str>> {
        if let Some(info) = self.tag_info(node_handle.get_inner(), parser) {
            return Some(std::borrow::Cow::Borrowed(info.name.as_str()));
        }
        if let Some(crate::dom::Node::Tag(tag)) = node_handle.get(parser) {
            return Some(normalized_tag_name(tag.name().as_utf8_str()));
        }
        None
    }

    pub(crate) fn next_tag_name<'a>(
        &'a self,
        node_handle: crate::dom::NodeHandle,
        parser: &'a crate::dom::Parser,
    ) -> Option<&'a str> {
        let next_id = self.next_tag_id(node_handle.get_inner(), parser)?;
        self.tag_info(next_id, parser).map(|info| info.name.as_str())
    }

    /// Whether the next meaningful sibling is an inline-like element. Recorded for every node
    /// by [`crate::converter::utility::caching::build_dom_context`].
    pub(crate) fn next_inline_like(&self, node_handle: crate::dom::NodeHandle, _parser: &crate::dom::Parser) -> bool {
        self.next_inline_like_flag(node_handle.get_inner())
    }

    /// Whether the next node that is not a comment is white-space-only text.
    pub(crate) fn next_whitespace_text(
        &self,
        node_handle: crate::dom::NodeHandle,
        _parser: &crate::dom::Parser,
    ) -> bool {
        self.next_whitespace_flag(node_handle.get_inner())
    }

    /// The next tag sibling of `id`, if no text with content stands before it.
    pub(crate) fn next_tag_id(&self, id: u32, _parser: &crate::dom::Parser) -> Option<u32> {
        self.next_tag_links.forward(id)
    }

    /// ~keep Deliberately uncached. An LRU keyed by node id used to live here; it was removed
    /// ~keep because a cache *hit* still cloned - every caller needs an owned `String` - so the
    /// ~keep cache only ever saved the subtree walk while adding one allocation on every miss.
    /// ~keep Since 3a7c115a4 the table width pre-pass reuses its rendered cell text instead of
    /// ~keep re-reading it, so the dominant repeat-read is gone and the hit rate can only fall.
    pub(crate) fn text_content(&self, node_handle: crate::dom::NodeHandle, parser: &crate::dom::Parser) -> String {
        self.text_content_uncached(node_handle, parser)
    }

    pub(crate) fn text_content_uncached(
        &self,
        node_handle: crate::dom::NodeHandle,
        parser: &crate::dom::Parser,
    ) -> String {
        let mut text = String::with_capacity(64);

        let mut stack = vec![node_handle];
        while let Some(handle) = stack.pop() {
            let Some(node) = handle.get(parser) else {
                continue;
            };

            match node {
                crate::dom::Node::Raw(bytes) => {
                    let raw = bytes.as_utf8_str();
                    let decoded = text::decode_html_entities_cow(raw.as_ref());
                    text.push_str(decoded.as_ref());
                }
                crate::dom::Node::Tag(tag) => {
                    if let Some(children) = self.children_of(handle.get_inner(), parser) {
                        for child_handle in children.iter().rev() {
                            stack.push(*child_handle);
                        }
                    } else {
                        let children = tag.children();
                        let mut child_handles: Vec<_> = children.top().iter().copied().collect();
                        child_handles.reverse();
                        for child_handle in child_handles {
                            stack.push(child_handle);
                        }
                    }
                }
                crate::dom::Node::Comment(_) => {}
            }
        }
        text
    }

    /// Whether the element `id` holds text: a text node in it, at any depth, has a character that
    /// is not collapsible white space ([`classify_text`]). A comment is no text, and an element
    /// with no text node (an image, a `<br>`) holds none.
    ///
    /// ~keep The walk reads the nodes in the order of the document and stops at the first text.
    /// ~keep It records the answer of each element that it leaves or stops in, so no node is read
    /// ~keep twice in one conversion: the texts after `n` nested elements ask `n` times, and
    /// ~keep without the record each of them reads the elements below it again.
    /// ~keep A loop rather than recursion: nested elements are attacker-controlled depth.
    pub(crate) fn holds_text(&self, id: u32, parser: &crate::dom::Parser) -> bool {
        self.holds(id, parser, &self.holds_text_cache, |node, _| match node {
            crate::dom::Node::Raw(raw) => {
                let raw = raw.as_utf8_str();
                let decoded = text::decode_html_entities_cow(raw.as_ref());
                if matches!(classify_text(decoded.as_ref()), TextClass::WhiteSpaceOnly(_)) {
                    Held::No
                } else {
                    Held::Yes
                }
            }
            crate::dom::Node::Tag(_) => Held::Inside,
            crate::dom::Node::Comment(_) => Held::No,
        })
    }

    /// Whether the element `id` holds content: text other than code/del-owned line ends, literal pre content,
    /// or a void element
    /// that can write Markdown outside a table cell (a break, a rule or an image), at any depth.
    /// A comment is no content, and an element with
    /// neither in it is none: `<span><b></b></span>` and `<span><span><!-- c --></span></span>`
    /// hold none, and `<span><br></span>` holds content.
    ///
    /// ~keep A void element writes output with no content of its own (a `<br>`, an image): the
    /// ~keep element around it is not empty.
    /// ~keep The walk is that of [`DomContext::holds_text`], with a record that lives for this
    /// ~keep one question. The caller asks only for an element that holds no text, right before a
    /// ~keep text that starts with a Unicode space. Such a text is text, so no element that is
    /// ~keep asked about holds another one that is asked about: no node is read for two questions.
    pub(crate) fn holds_content(&self, id: u32, parser: &crate::dom::Parser) -> bool {
        let record = RefCell::new(HashMap::new());
        self.holds(id, parser, &record, |node, child| match node {
            crate::dom::Node::Raw(raw) => {
                let raw = raw.as_utf8_str();
                let decoded = text::decode_html_entities_cow(raw.as_ref());
                let parent = self.parent_tag_name(child, parser);
                let owner = self.line_end_owner(child);
                let line_ends_only = match owner {
                    Some(LineEndOwner::Code) => decoded.trim_matches('\n').is_empty(),
                    // ~keep Nested CR-only spans retain their existing boundary; only authored line ends collapse (#868).
                    Some(LineEndOwner::Del) => {
                        decoded.trim_matches(['\n', '\r']).is_empty()
                            && (parent == Some("del") || decoded.contains('\n'))
                    }
                    None => false,
                };
                if line_ends_only && !self.literal_pre(child) {
                    Held::No
                } else {
                    Held::Yes
                }
            }
            crate::dom::Node::Tag(_) if self.writes_void_content(child, parser) => Held::Yes,
            crate::dom::Node::Tag(_) => Held::Inside,
            crate::dom::Node::Comment(_) => Held::No,
        })
    }

    pub(crate) fn begin_passthrough_render(
        &self,
        id: u32,
        output_len: usize,
        handler: crate::converter::block::container::HandlerContext<'_>,
    ) -> Option<usize> {
        let ctx = handler.ctx;
        #[cfg(feature = "visitor")]
        let observer_suppressed = ctx.skip_visitor_hooks && ctx.has_observer();
        #[cfg(not(feature = "visitor"))]
        let observer_suppressed = false;
        (!observer_suppressed
            && !ctx.code_element_is_transparent()
            && !ctx.in_code_block
            && handler.options.whitespace_mode != crate::WhitespaceMode::Strict)
            .then(|| {
                self.blank_passthrough_renders.borrow_mut().remove(&id);
                output_len
            })
    }

    pub(crate) fn record_blank_passthrough_render(&self, id: u32, written: &str) {
        #[cfg(test)]
        FONT_RENDER_GUARD_CALLS.with(|calls| calls.set(calls.get() + 1));
        let blank = written.is_empty()
            || (written.len() == 1 && {
                #[cfg(test)]
                FONT_RENDER_BYTE_READS.with(|reads| reads.set(reads.get() + 1));
                matches!(written.as_bytes()[0], b' ' | b'\t')
            });
        if blank {
            let mut fonts = self.blank_passthrough_renders.borrow_mut();
            fonts.insert(id);
            #[cfg(test)]
            FONT_RENDER_SET_STATS.with(|stats| {
                let (entries, capacity) = stats.get();
                stats.set((entries.max(fonts.len()), capacity.max(fonts.capacity())));
            });
        }
    }

    pub(crate) fn holds_authored_break(&self, id: u32, parser: &crate::dom::Parser) -> bool {
        let found = self.holds(id, parser, &self.authored_break_cache, |node, child| match node {
            crate::dom::Node::Tag(_) if self.tag_info(child, parser).is_some_and(|info| info.name == "br") => {
                if recorded(&self.authored_break_cache, child) == Some(false) {
                    Held::No
                } else {
                    Held::Yes
                }
            }
            crate::dom::Node::Tag(_) => Held::Inside,
            crate::dom::Node::Raw(_) | crate::dom::Node::Comment(_) => Held::No,
        });
        #[cfg(test)]
        AUTHORED_BREAK_CACHE_STATS.with(|stats| {
            let cache = self.authored_break_cache.borrow();
            let (entries, capacity) = stats.get();
            stats.set((entries.max(cache.len()), capacity.max(cache.capacity())));
        });
        found
    }

    // ~keep Strict wrappers must not transport BRs in omitted subtrees or space-only callbacks.
    // ~keep Later renders can retain them; status changes invalidate ancestors, preserving siblings.
    // ~keep Ordinary negative query memo entries are not omissions and survive retaining renders.
    pub(crate) fn record_absent_breaks(&self, id: u32, skipped: bool) {
        let changed = if skipped {
            self.omitted_break_owners.borrow_mut().insert(id)
        } else {
            self.omitted_break_owners.borrow_mut().remove(&id)
        };
        if !changed {
            return;
        }
        let mut cache = self.authored_break_cache.borrow_mut();
        if skipped {
            cache.insert(id, false);
        } else {
            cache.remove(&id);
        }
        let mut parent = self.parent_of(id);
        while let Some(id) = parent {
            cache.remove(&id);
            parent = self.parent_of(id);
        }
    }

    /// ~keep Code/del can render an empty line end, and a break can render whitespace; neither is a blank passthrough element.
    pub(crate) fn passthrough_boundary_has_content(&self, id: u32, parser: &crate::dom::Parser) -> bool {
        let record = RefCell::new(HashMap::new());
        self.holds(id, parser, &record, |node, child| match node {
            crate::dom::Node::Raw(raw) => {
                let raw = raw.as_utf8_str();
                let decoded = text::decode_html_entities_cow(raw.as_ref());
                if matches!(classify_text(decoded.as_ref()), TextClass::WhiteSpaceOnly(_)) {
                    Held::No
                } else {
                    Held::Yes
                }
            }
            crate::dom::Node::Tag(_)
                if self.writes_void_content(child, parser)
                    || self
                        .tag_info(child, parser)
                        .is_some_and(|info| matches!(info.name.as_str(), "code" | "del" | "pre")) =>
            {
                Held::Yes
            }
            crate::dom::Node::Tag(_) => Held::Inside,
            crate::dom::Node::Comment(_) => Held::No,
        })
    }

    /// ~keep Silent void descendants do not separate the line end from a following NBSP (#868).
    /// ~keep That boundary rule skips table cells, whose checkboxes can write their state.
    fn writes_void_content(&self, id: u32, parser: &crate::dom::Parser) -> bool {
        self.tag_info(id, parser).is_some_and(|info| match info.name.as_str() {
            "br" | "hr" => true,
            "img" => !self.silent_heading_images.borrow().contains(&id),
            _ => false,
        })
    }

    /// Whether a node in the element `id` is held, as `held` answers for each node, with the
    /// answers of `record`.
    fn holds(
        &self,
        id: u32,
        parser: &crate::dom::Parser,
        record: &RefCell<HashMap<u32, bool>>,
        held: impl Fn(&crate::dom::Node, u32) -> Held,
    ) -> bool {
        if let Some(known) = recorded(record, id) {
            return known;
        }
        let mut open = vec![(id, 0_usize)];
        while let Some((element, position)) = open.last_mut() {
            let child = self
                .children_of(*element, parser)
                .and_then(|children| children.get(*position))
                .copied();
            *position += 1;
            let Some(child) = child else {
                record.borrow_mut().insert(*element, false);
                open.pop();
                continue;
            };
            count_node_read();
            let found = match child.get(parser).map(|node| held(node, child.get_inner())) {
                Some(Held::Yes) => true,
                Some(Held::Inside) => {
                    let known = recorded(record, child.get_inner());
                    if known.is_none() {
                        open.push((child.get_inner(), 0));
                    }
                    known.unwrap_or(false)
                }
                Some(Held::No) | None => false,
            };
            if found {
                for (element, _) in &open {
                    record.borrow_mut().insert(*element, true);
                }
                return true;
            }
        }
        false
    }

    /// Get the parent tag name for a given node ID.
    ///
    /// Returns a borrow into the cached [`TagInfo`] for the parent element,
    /// or `None` if there is no tag parent. The result has the same lifetime
    /// as `&self` because `TagInfo` is stored in a `OnceCell` owned by this
    /// context.
    pub(crate) fn parent_tag_name<'s>(&'s self, node_id: u32, parser: &crate::dom::Parser) -> Option<&'s str> {
        let parent_id = self.parent_of(node_id)?;
        self.tag_info(parent_id, parser).map(|info| info.name.as_str())
    }

    pub(crate) fn has_raw_text_ancestor(&self, node_id: u32, parser: &crate::dom::Parser) -> bool {
        let mut current_id = node_id;
        while let Some(parent_id) = self.parent_of(current_id) {
            if self.tag_info(parent_id, parser).is_some_and(|info| {
                crate::converter::tier1::tags::lookup(info.name.as_bytes()).is_some_and(|spec| spec.is_rawtext)
            }) {
                return true;
            }
            current_id = parent_id;
        }
        false
    }

    /// Get the index of a node among its siblings.
    ///
    /// Returns the 0-based index if the node has siblings,
    /// otherwise returns None.
    #[cfg_attr(not(feature = "visitor"), allow(dead_code))]
    pub(crate) fn get_sibling_index(&self, node_id: u32) -> Option<usize> {
        self.sibling_index(node_id)
    }

    /// Look up a memoized table content summary, if already computed.
    pub(crate) fn cached_table_content_summary(&self, table_id: u32) -> Option<TableContentSummary> {
        self.table_content_summary_cache.borrow().get(&table_id).copied()
    }

    /// Store a computed table content summary for reuse by ancestor/descendant table scans.
    pub(crate) fn cache_table_content_summary(&self, table_id: u32, summary: TableContentSummary) {
        self.table_content_summary_cache.borrow_mut().insert(table_id, summary);
    }
}

#[cfg(test)]
mod tests;
