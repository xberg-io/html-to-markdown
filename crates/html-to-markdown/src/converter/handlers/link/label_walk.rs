//! The walk of the children of a link into its label.

use std::rc::Rc;

use super::{LinkData, label_from_unescaped};
use crate::converter::Context;
use crate::converter::main_helpers::ends_with_break_backslash;
use crate::converter::utility::content::{floor_char_boundary, keeps_source_white_space};
use crate::converter::utility::escaping::ChildStart;
use crate::converter::walk::{Child, HookSite};
use crate::options::ConversionOptions;

/// The context that the label of a link is built with outside code, where `context` is the
/// state of the link.
fn label_context(data: &LinkData, context: &Context, convert_as_inline: bool) -> Context {
    Context {
        inline_depth: context.inline_depth + 1,
        in_link: context.in_link || !data.href.is_empty(),
        media_boundary: context
            .media_boundary
            .clone()
            .or_else(|| Some(std::rc::Rc::new(std::cell::Cell::new(Default::default())))),
        convert_as_inline: context.convert_as_inline || convert_as_inline,
        link_allow_inline_images: data.link_allow_inline_images,
        ..context.clone()
    }
}

/// The walk of the children of a link into its label. With `convert_as_inline` the blocks among
/// them are written inline, and the walk writes one space at each block boundary.
///
/// ~keep In such a label an image is written as its alternative text. A reader sees the image
/// ~keep and the content beside it as two things, so the text of an image child is a word of
/// ~keep its own: one space separates it from the child before it and the child after it.
pub(super) struct LabelWalk {
    /// The state of the children.
    scope: Rc<Context>,
    convert_as_inline: bool,
    strict: bool,
    content: String,
    /// The end of `content` before the child that the walk visits now.
    child_start: ChildStart,
    /// The end of `content` before that child, ahead of its trailing white space and breaks.
    child_solid_end: usize,
    /// The bytes of `content` from `child_tail_start` to its end before that child.
    child_tail: String,
    child_tail_start: usize,
    after_image: bool,
}

impl LabelWalk {
    /// The walk of the label of the link `data`, where `context` is the state of the link.
    pub(super) fn new(data: &LinkData, options: &ConversionOptions, context: &Context) -> Self {
        let convert_as_inline = data.saw_block && !data.emit_blocks_separately;
        Self {
            scope: Rc::new(label_context(data, context, convert_as_inline)),
            convert_as_inline,
            strict: keeps_source_white_space(options, context),
            content: String::new(),
            child_start: ChildStart::default(),
            child_solid_end: 0,
            child_tail: String::new(),
            child_tail_start: 0,
            after_image: false,
        }
    }

    pub(super) fn before_child(&mut self) -> Child {
        self.child_start = ChildStart::new(&self.content, self.content.len());
        self.child_solid_end = solid_end(&self.content);
        self.child_tail_start = floor_char_boundary(&self.content, self.child_solid_end.saturating_sub(SEAM_CONTEXT));
        self.child_tail.clear();
        self.child_tail.push_str(&self.content[self.child_tail_start..]);
        Child::Walk {
            depth: None,
            buffer: Some(std::mem::take(&mut self.content)),
            scope: Some(Rc::clone(&self.scope)),
        }
    }

    /// `child` wrote to `own`, the content of the label.
    pub(super) fn after_child(&mut self, child: crate::dom::NodeHandle, own: Option<String>, element: &HookSite<'_>) {
        self.content = own.unwrap_or_default();
        if !self.convert_as_inline {
            return;
        }
        let Some(child_start) = self.seam() else {
            return;
        };
        if self.content.len() <= child_start {
            return;
        }
        let is_image = element
            .dom_context
            .tag_info(child.get_inner(), element.parser)
            .is_some_and(|info| matches!(info.name.as_str(), "img" | "picture" | "svg"));
        // ~keep The strict mode writes no space at a block boundary (`separate_from_block`). It
        // ~keep keeps the rule that a label had before: one space between two children that touch.
        let separate = if self.strict {
            texts_touch_at(&self.content, child_start)
        } else {
            (is_image || self.after_image) && words_touch_at(&self.content, child_start)
        };
        if separate {
            self.content.insert(child_start, ' ');
        }
        self.after_image = is_image;
    }

    /// Where the text of the last child meets the text before it. `None` when the child rewrote
    /// that text, as a merge of two marks does: no place there is known to be safe for a space.
    ///
    /// ~keep A block trims the white space and the break before it, so the end of `content` before
    /// ~keep the child can lie inside what the child wrote. A space there splits an escape from its
    /// ~keep `<` or a code fence in two, and page text is read as markup (GHSA-cj6q-7rch-8p8w).
    fn seam(&self) -> Option<usize> {
        let recorded = self.child_start.at();
        let start = self.child_start.in_text(&self.content);
        // ~keep An escaped `!` moved the text by one byte; the text before it is otherwise kept.
        if start != recorded {
            return Some(start);
        }
        let tail = self.content.get(self.child_tail_start..)?;
        if tail.starts_with(&self.child_tail) {
            return Some(start);
        }
        let kept = &self.child_tail[..self.child_solid_end - self.child_tail_start];
        tail.starts_with(kept).then_some(self.child_solid_end)
    }

    /// The content of the label as the walk wrote it. The caller removes the white space at its
    /// two ends.
    pub(super) fn into_content(self, data: &LinkData, options: &ConversionOptions) -> String {
        if self.convert_as_inline && self.content.trim().is_empty() {
            label_from_unescaped(&data.inline_label, &self.scope, options)
        } else {
            self.content
        }
    }
}

/// How many bytes before the trailing white space of a label tell whether a child rewrote it.
const SEAM_CONTEXT: usize = 4;

/// The length of `text` without the white space and the hard breaks that it ends in.
///
/// ~keep The backslash of a break goes with its line end; an even run of backslashes is text.
fn solid_end(text: &str) -> usize {
    let mut end = text.trim_end().len();
    while text[end..].starts_with('\n') && ends_with_break_backslash(&text[..end]) {
        end = text[..end - 1].trim_end().len();
    }
    end
}

/// Whether two texts touch at the byte offset `at` of `content`: no white space on either side.
///
/// ~keep A child can shorten the label (a block trims the white space before it), so `at` can
/// ~keep lie past the end or inside a character: then nothing touches there.
fn texts_touch_at(content: &str, at: usize) -> bool {
    let (Some(before), Some(after)) = (content.get(..at), content.get(at..)) else {
        return false;
    };
    before.ends_with(|character: char| !character.is_whitespace())
        && after.starts_with(|character: char| !character.is_whitespace())
}

/// Whether two words touch at the byte offset `at` of `content`: two texts touch there, with no
/// opening punctuation before it and no closing punctuation after it.
fn words_touch_at(content: &str, at: usize) -> bool {
    texts_touch_at(content, at)
        && !content[..at].ends_with(['(', '[', '{'])
        && !content[at..].starts_with(['.', ',', ';', ':', '!', '?', ')', ']', '}'])
}
