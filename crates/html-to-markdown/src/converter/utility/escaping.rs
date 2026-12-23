//! Text-escaping helpers for Markdown link/label rendering.
//!
//! Split out of `content.rs` to stay under the 1000-line quality gate; these
//! functions evolve independently of the extraction helpers that remain there.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use crate::options::OutputFormat;
use std::rc::Rc;

use crate::converter::Context;
use crate::text::opens_raw_html_tag;

mod block;

#[cfg(test)]
use block::block_opener_offset;
use block::escape_block_openers_on_continuation_lines;
pub use block::{
    atx_closing_sequence_offset, code_fence, ends_with_hard_break, escape_block_start, escape_continuation_line_start,
    escape_djot_continuation_line_start, escape_djot_list_item_start, escape_paragraph_start, first_ordered_marker_len,
    is_block_level_name, is_heading_underline, is_rule, leading_indent, line_opens_block, opens_block,
};

/// Whether `text` ends in a `!` that no backslash escapes: a link written after it reads as an
/// image (issue #1017).
pub fn ends_with_unescaped_bang(text: &str) -> bool {
    text.strip_suffix('!')
        .is_some_and(|before| trailing_backslashes(before).is_multiple_of(2))
}

fn trailing_backslashes(text: &str) -> usize {
    text.bytes().rev().take_while(|&byte| byte == b'\\').count()
}

/// The most text after a `!` that is read to find the end of a link label.
const MAX_LINK_PROBE_BYTES: usize = 4096;

/// Whether `text` may start with what a link writes: `[label](address)` or `[label][number]`.
///
/// ~keep Each level of a nesting asks this about all of its text, so the read is bounded. A longer
/// ~keep text with no answer counts as a link: `\!` renders as `!`, and a missed link is an image.
fn starts_with_link(text: &str) -> bool {
    let bytes = text.as_bytes();
    let probe = &bytes[..bytes.len().min(MAX_LINK_PROBE_BYTES)];
    bytes.first() == Some(&b'[')
        && (bytes.len() > probe.len() || probe.windows(2).any(|pair| pair == b"](" || pair == b"]["))
}

/// Whether `output` needs a backslash before the `!` that ends at the byte offset `at`: a link
/// starts there.
fn bang_fuses_at(output: &str, at: usize) -> bool {
    output.split_at_checked(at).is_some_and(|(before, written)| {
        before.ends_with('!') && starts_with_link(written) && ends_with_unescaped_bang(before)
    })
}

/// Escape the `!` before `at` in a text that no offsets are kept for, when a link starts there.
pub fn escape_bang_before_link(output: &mut String, at: usize) {
    if bang_fuses_at(output, at) {
        output.insert(at - 1, '\\');
    }
}

/// The `!`s that an open node escapes when it ends: the buffer of each and where the node starts.
///
/// ~keep The escape inserts before an offset. Every offset that an enclosing node recorded there
/// ~keep would then point at the `!`, so the outermost node that starts after a `!` owns the escape,
/// ~keep and writes it when that node and all the nodes in it have ended.
#[derive(Clone, Default)]
pub struct BangClaims(Rc<RefCell<Vec<(usize, usize)>>>);

impl BangClaims {
    /// Whether an open node owns the `!` before `at`. Claims nest, so only the last one can.
    fn holds(&self, output: &String, at: usize) -> bool {
        self.0.borrow().last() == Some(&(std::ptr::from_ref(output) as usize, at))
    }
}

impl Context {
    /// Claim the `!` that ends `output` for the node that starts here. `None` when there is none,
    /// or when an enclosing node has claimed it.
    ///
    /// ~keep The backslashes before the `!` are counted only when the node wrote a link: a count at
    /// ~keep each node is quadratic in a long run of them.
    pub(crate) fn claim_bang(&self, output: &String) -> Option<usize> {
        let at = output.len();
        if self.in_code || self.in_code_block || !output.ends_with('!') || self.bang_claims.holds(output, at) {
            return None;
        }
        let claim = (std::ptr::from_ref(output) as usize, at);
        self.bang_claims.0.borrow_mut().push(claim);
        Some(at)
    }

    /// End the node that made `claim`: escape its `!` when the node wrote a link after it.
    pub(crate) fn release_bang(&self, output: &mut String, claim: Option<usize>) {
        if let Some(at) = claim {
            self.bang_claims.0.borrow_mut().pop();
            self.escape_bang(output, at);
        }
    }

    /// Write `piece`, a text that was built in a buffer of its own, at the end of `output`.
    ///
    /// ~keep A handler that joins two such texts uses this: no node of the walk sees the joint.
    pub(crate) fn push_joined(&self, output: &mut String, piece: &str) {
        let at = output.len();
        output.push_str(piece);
        if !self.in_code && !self.bang_claims.holds(output, at) {
            self.escape_bang(output, at);
        }
    }

    fn escape_bang(&self, output: &mut String, at: usize) {
        if bang_fuses_at(output, at) {
            self.insert_tracked(output, at - 1, '\\');
        }
    }
}

/// An offset that a handler recorded before a child wrote, and whether a `!` ended the text there.
///
/// ~keep The escape of that `!` inserts a backslash before it, so the offset then points at the
/// ~keep `!`, and a space written there would free it. Only the text at the time of the record can
/// ~keep tell: a backslash of a hard break before an image reads the same as an escaped `\!`.
#[derive(Clone, Copy, Default)]
pub struct ChildStart {
    at: usize,
    after_bang: bool,
}

impl ChildStart {
    pub(crate) fn new(text: &str, at: usize) -> Self {
        Self {
            at,
            after_bang: text.get(..at).is_some_and(|before| before.ends_with('!')),
        }
    }

    /// The offset as it was recorded.
    pub(crate) const fn at(self) -> usize {
        self.at
    }

    /// The recorded offset in `text`, moved past the `!` when that `!` has been escaped since.
    pub(crate) fn in_text(self, text: &str) -> usize {
        let escaped = self.after_bang
            && text.get(..self.at).is_some_and(|before| before.ends_with('\\'))
            && text.get(self.at..).is_some_and(|after| after.starts_with("!["));
        // ~keep A join escape of the character before the recorded place moves it the same way.
        let split = is_escaped(text.as_bytes(), self.at);
        if escaped || split { self.at + 1 } else { self.at }
    }
}

/// Escape a link label or image alt text so it cannot break out of the `[...]` / `![...]`
/// it is about to be wrapped in.
///
/// Two independent escapes, in order:
///
/// 1. [`escape_label_brackets`] -- a `]` with no local opener, or a matched pair that is
///    itself link- or reference-link-shaped.
/// 2. [`escape_block_openers_on_continuation_lines`] -- a `CommonMark` block-structure
///    marker opening a line after the first (issue #496).
///
/// Both are unconditional, unlike the `escape_misc`/`escape_asterisks` family: those decide
/// whether text that merely *looks* like Markdown is emitted verbatim, whereas these two
/// decide whether the link or image survives at all.
pub fn escape_link_label(text: &str) -> Cow<'_, str> {
    match escape_label_brackets(text) {
        Cow::Borrowed(bracketed) => escape_block_openers_on_continuation_lines(bracketed),
        Cow::Owned(bracketed) => Cow::Owned(escape_block_openers_on_continuation_lines(&bracketed).into_owned()),
    }
}

/// The one sanitizer for text that comes from an attribute, or from any other place no text node
/// escaped. It puts a backslash before every `<`, backtick, `[` and `]`, and in Djot before every
/// `{`, that has none yet, so the value can open no raw HTML, autolink, code span, link, image,
/// raw span or attribute block, and can pair with nothing around it. Unconditional on purpose: a
/// later step may join, trim or normalize the text, so what it spells here proves nothing.
pub fn neutralize_attribute_markup(markdown: &str, format: OutputFormat) -> Cow<'_, str> {
    let djot = format == OutputFormat::Djot;
    let is_marker = |c: char| matches!(c, '<' | '`' | '[' | ']') || (djot && c == '{');
    if !markdown.contains(is_marker) && !markdown.contains("~~~") {
        return Cow::Borrowed(markdown);
    }
    let mut out = String::with_capacity(markdown.len() + 8);
    let mut backslashes = 0usize;
    let mut line_start = true;
    for (index, c) in markdown.char_indices() {
        // ~keep A tilde fence opens a raw block in Djot (`~~~ =html`), where backslashes are text.
        let fence = line_start && c == '~' && markdown[index..].starts_with("~~~");
        if (is_marker(c) || fence) && backslashes.is_multiple_of(2) {
            out.push('\\');
        }
        backslashes = if c == '\\' { backslashes + 1 } else { 0 };
        line_start = c == '\n' || (line_start && c.is_whitespace());
        out.push(c);
    }
    Cow::Owned(out)
}

/// Escape attribute text as a text node is escaped under `options`, then neutralize it.
pub fn escape_unwritten_text(value: &str, options: &crate::options::ConversionOptions) -> String {
    let escaped = crate::text::escape(
        value,
        options.escape_misc,
        options.escape_asterisks,
        options.escape_underscores,
        options.escape_ascii,
    );
    neutralize_attribute_markup(&escaped, options.output_format).into_owned()
}

/// [`escape_unwritten_text`] for a value written on one line, such as a link label taken from
/// `aria-label`: white space runs, Unicode spaces included, collapse to one space first.
pub fn escape_attribute_text(value: &str, options: &crate::options::ConversionOptions) -> String {
    let line = value.split_whitespace().collect::<Vec<_>>().join(" ");
    escape_unwritten_text(&line, options)
}

/// The alt text of an image that is written as text instead of an image.
pub fn escape_alt_as_text(alt: &str, format: OutputFormat) -> String {
    let escaped = crate::text::escape(alt, false, false, false, false);
    neutralize_attribute_markup(&escaped, format).into_owned()
}

/// Escape raw image-alt text before placing it inside a Markdown image label. ~keep
pub fn escape_image_alt(text: &str, format: OutputFormat) -> Cow<'_, str> {
    // ~keep Escape the text before encoding a blank line as `&#10;`: the reference is markup
    // ~keep this converter writes on purpose, so the literal-entity escape must not touch it.
    let escaped = escape_alt_as_text(text, format);
    if !contains_blank_line(text) {
        return Cow::Owned(escape_link_label(&escaped).into_owned());
    }

    let mut normalized = String::with_capacity(escaped.len() + 8);
    let mut lines = escaped.split_inclusive('\n').peekable();
    while let Some(line) = lines.next() {
        if lines.peek().is_some_and(|next| is_blank_line(next)) {
            normalized.push_str(line.strip_suffix('\n').unwrap_or(line));
            normalized.push_str("&#10;");
        } else {
            normalized.push_str(line);
        }
    }

    Cow::Owned(escape_link_label(&normalized).into_owned())
}

fn contains_blank_line(text: &str) -> bool {
    let mut lines = text.split_inclusive('\n').peekable();
    while lines.next().is_some() {
        if lines.peek().is_some_and(|line| is_blank_line(line)) {
            return true;
        }
    }
    false
}

fn is_blank_line(line: &str) -> bool {
    line.strip_suffix('\n')
        .is_some_and(|content| content.bytes().all(|byte| matches!(byte, b' ' | b'\t')))
}

/// Escape the brackets in a link label or image alt text that would otherwise terminate it.
///
/// One of the two halves of [`escape_link_label`]; see there for the other.
/// Tracks matched bracket pairs and escapes a closing bracket that has no local opener
/// (it would otherwise close the caller's own wrapping `[`/`![` early), an opening
/// bracket that is never matched by a later closer (it would otherwise open a
/// link/image span that swallows the caller's own closing `]`/`)` on reparse), and
/// escapes a matched pair outright when it is itself link- or reference-link-shaped.
///
/// # Examples
/// ```text
/// Input:  "]"
/// Output: "\\]"
///
/// Input:  "[A;B)"
/// Output: "\\[A;B)"
///
/// Input:  "[outer [inner]]"
/// Output: "[outer [inner]]"
///
/// Input:  "[foo](uri2)"
/// Output: "\\[foo\\](uri2)"
/// ```
///
/// Scan `text` for `[`/`]` bytes that must be escaped and return a per-byte marker vector
/// (`true` at a byte offset that needs a preceding `\`). Split out of
/// [`escape_label_brackets`] to keep that function under the line-count quality gate.
fn mark_bracket_escapes(text: &str) -> Vec<bool> {
    let mut escape_at = vec![false; text.len()];
    // ~keep Byte offsets (into `text`) of unescaped `[` openers not yet matched by a `]`,
    // ~keep innermost last. A bare depth counter cannot tell "is there a local opener"
    // ~keep from "which one", and the `](`/`][` check below needs the specific opener.
    let mut open_positions: Vec<usize> = Vec::new();
    let mut backslash_count = 0usize;
    let mut chars = text.char_indices().peekable();

    while let Some((byte_pos, ch)) = chars.next() {
        if ch == '\\' {
            backslash_count += 1;
            continue;
        }

        let is_escaped = backslash_count % 2 == 1;
        backslash_count = 0;

        match ch {
            '[' if !is_escaped => open_positions.push(byte_pos),
            ']' if !is_escaped => match open_positions.pop() {
                None => {
                    // ~keep No local opener: left alone, this `]` closes the caller's own
                    // ~keep wrapping `[`/`![` early, truncating the label.
                    escape_at[byte_pos] = true;
                }
                Some(open_pos) => {
                    // ~keep A `]` immediately followed by `(` or `[` completes an inline
                    // ~keep link/image (`](dest)`) or a reference link (`][ref]`) on
                    // ~keep reparse: `CommonMark` parses link/image label content as full
                    // ~keep inline markdown, so a literal `[foo](uri2)` inside it silently
                    // ~keep becomes a real nested link and the destination is lost --
                    // ~keep escaping only this closer is not enough and is actively worse:
                    // ~keep the still-open outer `[`/`![` is then free to be captured by a
                    // ~keep *later* unescaped `]` instead (verified against comrak), so the
                    // ~keep image/link fails to form at all. Escaping both ends of the
                    // ~keep matched pair together is the only shape that round-trips.
                    //
                    // ~keep Exempted when the opener is itself preceded by `!`: that is a
                    // ~keep real, intentional `![alt](src)` this converter already emitted
                    // ~keep while walking a nested `<img>` inside link text (CommonMark
                    // ~keep permits images, just not links, inside link text), not literal
                    // ~keep text that merely looks link-shaped -- escaping it would corrupt
                    // ~keep the nested image instead of protecting the label (caught by
                    // ~keep `test_commonmark_compliance`'s `[![moon](moon.jpg)](/uri)`).
                    let is_link_shaped = matches!(chars.peek(), Some((_, '(' | '[')));
                    let is_nested_image = open_pos > 0 && text.as_bytes()[open_pos - 1] == b'!';
                    if is_link_shaped && !is_nested_image {
                        escape_at[open_pos] = true;
                        escape_at[byte_pos] = true;
                    }
                }
            },
            _ => {}
        }
    }

    // ~keep Whatever is left in `open_positions` once the scan ends is a `[` with no
    // ~keep matching `]` anywhere in the label. Left alone, it starts a link/image span
    // ~keep that CommonMark's inline parser will happily extend into the *caller's own*
    // ~keep closing `]`/`)` on reparse -- the exact failure in issue #499, where
    // ~keep `![[A;B)](S)` reparses as dangling `!` text followed by a real
    // ~keep `[A;B)](S)` link, silently dropping the image. Escaping every such opener
    // ~keep is the mirror of the unmatched-`]` case above.
    for open_pos in open_positions {
        escape_at[open_pos] = true;
    }

    escape_at
}

/// Returns `Cow::Borrowed` when `text` contains neither `[` nor `]` (escaping is then
/// necessarily a no-op), or `Cow::Owned` with the escaped text otherwise.
fn escape_label_brackets(text: &str) -> Cow<'_, str> {
    if text.is_empty() {
        return Cow::Borrowed("");
    }

    // ~keep Escapes are only ever inserted at `[`/`]` byte positions (see the match below),
    // ~keep so when neither appears the two-pass logic further down is guaranteed to be a
    // ~keep no-op -- skip both its allocations (the `escape_at` vec and the output String).
    if memchr::memchr2(b'[', b']', text.as_bytes()).is_none() {
        return Cow::Borrowed(text);
    }

    // ~keep Two linear passes rather than one pass that mutates the output string as it
    // ~keep goes: escaping a matched bracket pair needs to touch the *opener*, which by
    // ~keep the time its `]` is found has already been written. Retroactively
    // ~keep `String::insert`-ing it back in is O(remaining length) per escape, so a label
    // ~keep built of many link-shaped pairs (`[a](b)[a](b)...`) would make the whole
    // ~keep function O(n^2) -- the same denial-of-service shape `bare_lt_complexity.rs`
    // ~keep exists to catch elsewhere in this crate. Precomputing which byte offsets need
    // ~keep an escape first keeps the second pass a single linear append.
    let escape_at = mark_bracket_escapes(text);

    let mut result = String::with_capacity(text.len() + 2);
    for (byte_pos, ch) in text.char_indices() {
        if escape_at[byte_pos] {
            result.push('\\');
        }
        result.push(ch);
    }

    Cow::Owned(result)
}

/// The longest link label `CommonMark` reads.
const MAX_LABEL_LEN: usize = 999;

/// Where [`escape_page_link_shapes`] writes.
#[derive(Clone, Copy)]
pub struct PageText {
    pub format: OutputFormat,
    /// False where no line can define a reference, as in a heading or a table cell.
    pub definitions: bool,
}

/// Escape what makes a link, an image, an autolink, a reference definition or, in Djot, raw
/// syntax or an attribute set out of page text, without `escape_misc`. `from` is where the new
/// text starts in `buffer`. Returns whether it escaped anything.
///
/// A code span that the text holds is left as it is.
///
/// ~keep Another element can write the rest of a shape, so a Djot `{` that the text ends in is
/// ~keep escaped here, and [`escape_join`] checks the rest where the walk starts each node. A link
/// ~keep the converter writes does not pass through here.
pub fn escape_page_link_shapes(buffer: &mut String, from: usize, page: PageText) -> bool {
    let djot = page.format == OutputFormat::Djot;
    let bytes = buffer.as_bytes();
    let (spans, _) = pair_backticks(bytes, from);
    // ~keep Read once: a search from each `<` for its `>` would be quadratic.
    let last_close = bytes[from..]
        .iter()
        .rposition(|&byte| byte == b'>')
        .map(|index| from + index);
    let mut escapes = Vec::new();
    for at in from..bytes.len() {
        let before = at.checked_sub(1).map(|index| bytes[index]);
        let found = match bytes[at] {
            b'(' | b'[' if before == Some(b']') && !is_escaped(bytes, at - 1) => Some(at),
            b'[' if before == Some(b'!') && !is_escaped(bytes, at - 1) => Some(at),
            b':' if page.definitions && before == Some(b']') && ends_definition_label(bytes, at - 1) => Some(at),
            b'<' if opens_autolink(&bytes[at + 1..], djot) => Some(at),
            // ~keep A Djot autolink holds no space, and elements can complete one from here even
            // ~keep when they merge or rewrite what they write, which a join does not see.
            b'<' if djot && reaches_the_end(&bytes[at + 1..]) => Some(at),
            // ~keep A dropped element can leave a space and a `>` after a tag name that ends here.
            b'<' if ends_in_tag_name(&bytes[at + 1..]) => Some(at),
            // ~keep A tag that the text does not end can get its `>` from the next element.
            b'<' if last_close.is_none_or(|close| close < at) && opens_raw_html_tag(bytes, at) => Some(at),
            b'{' if djot && opens_attributes(&bytes[at + 1..]) => Some(at),
            b'=' if djot && follows_fence(bytes, at) => Some(at),
            _ => None,
        };
        let in_code = |index: usize| {
            let after = spans.partition_point(|&(start, _)| start <= index);
            after > 0 && index < spans[after - 1].1
        };
        if let Some(index) = found.filter(|&index| !is_escaped(bytes, index) && !in_code(index)) {
            escapes.push(index);
        }
    }
    let length = buffer.len();
    insert_backslashes(buffer, &escapes);
    escape_adjacent_backticks(buffer, from);
    buffer.len() != length
}

/// Whether no white space, `<` or `>` ends the word that `rest` starts.
fn reaches_the_end(rest: &[u8]) -> bool {
    rest.iter().all(|&byte| byte > b' ' && !matches!(byte, b'<' | b'>'))
}

/// Whether `rest`, the text after a `<`, is a tag name that the text does not end.
fn ends_in_tag_name(rest: &[u8]) -> bool {
    let name = rest.strip_prefix(b"/").unwrap_or(rest);
    name.first().is_some_and(u8::is_ascii_alphabetic)
        && name.iter().all(|&byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

/// Escape a backtick run at `from` that would lengthen the run that closes a code span before it.
fn escape_adjacent_backticks(buffer: &mut String, from: usize) {
    let bytes = buffer.as_bytes();
    if from == 0 || bytes.get(from) != Some(&b'`') || bytes[from - 1] != b'`' || is_escaped(bytes, from - 1) {
        return;
    }
    let run = bytes[from..].iter().take_while(|&&byte| byte == b'`').count();
    let escapes: Vec<usize> = (from..from + run).collect();
    insert_backslashes(buffer, &escapes);
}

/// Record in `ctx` that the page text from `from` on holds a backtick that nothing closes.
pub fn note_open_backtick(ctx: &Context, buffer: &str, from: usize) {
    if has_open_backtick(buffer, from) {
        let mut state = ctx.page_backtick.get();
        state.found = true;
        ctx.page_backtick.set(state);
    }
}

/// Whether the text from `from` on holds a backtick that nothing closes.
pub fn has_open_backtick(buffer: &str, from: usize) -> bool {
    buffer
        .get(from..)
        .is_some_and(|text| text.contains('`') && !pair_backticks(text.as_bytes(), 0).1.is_empty())
}

/// How far back the check for an open backtick reads.
const MAX_PARAGRAPH_SCAN: usize = 64 * 1024;

/// The length of the text before a settled place that tells whether it is still the same place.
const SETTLED_TAIL: usize = 16;

/// What the joins know about the backticks that the page wrote and nothing closes.
///
/// ~keep Every backtick before the settled place of a buffer is paired or escaped, so the next
/// ~keep join reads from there. Without it each code span would read the whole paragraph again.
#[derive(Clone, Copy, Default)]
pub struct PageBacktick {
    found: bool,
    buffer: usize,
    settled: usize,
    tail: [u8; SETTLED_TAIL],
}

impl PageBacktick {
    fn tail_of(bytes: &[u8], at: usize) -> [u8; SETTLED_TAIL] {
        let mut tail = [0; SETTLED_TAIL];
        let before = &bytes[at.saturating_sub(SETTLED_TAIL)..at];
        tail[..before.len()].copy_from_slice(before);
        tail
    }

    fn settled_in(&self, buffer: usize, bytes: &[u8]) -> Option<usize> {
        let holds = self.buffer == buffer
            && self.settled > 0
            && self.settled <= bytes.len()
            && Self::tail_of(bytes, self.settled) == self.tail;
        holds.then_some(self.settled)
    }
}

/// Escape the backticks before `at` that nothing closes, when the text from `at` on holds a
/// backtick: the page wrote them, and they would pair with a code span written after them.
fn escape_open_backticks(buffer: &mut String, at: usize, format: OutputFormat, page: &Cell<PageBacktick>) {
    let mut state = page.get();
    if !state.found {
        return;
    }
    let address = std::ptr::from_ref::<String>(buffer) as usize;
    let bytes = buffer.as_bytes();
    // ~keep Only a backtick of the same paragraph can pair, and the walk asks at every element,
    // ~keep so the search for one is bounded.
    let appended = &bytes[at..bytes.len().min(at + MAX_PARAGRAPH_SCAN)];
    let end = appended.windows(2).position(|pair| pair == b"\n\n");
    let Some(first) = appended[..end.unwrap_or(appended.len())]
        .iter()
        .position(|&byte| byte == b'`')
    else {
        return;
    };
    let settled = state.settled_in(address, bytes);
    if settled.is_some_and(|settled| at <= settled) {
        return;
    }
    let mut open = open_backticks(&bytes[..at], settled);
    // ~keep A code span ends with its block. Djot lets no list item or heading interrupt a
    // ~keep paragraph, so there a backslash too many is the safe side.
    if format == OutputFormat::Markdown && !open.is_empty() {
        let block = last_block_start(bytes, open[0], at + first);
        open.retain(|&backtick| backtick >= block);
    }
    let length = buffer.len();
    insert_backslashes(buffer, &open);
    state.buffer = address;
    state.settled = at + (buffer.len() - length);
    state.tail = PageBacktick::tail_of(buffer.as_bytes(), state.settled);
    page.set(state);
}

/// The backticks of the runs that nothing closes in the paragraph that `bytes` ends in.
fn open_backticks(bytes: &[u8], settled: Option<usize>) -> Vec<usize> {
    let mut floor = settled.unwrap_or_else(|| bytes.len().saturating_sub(MAX_PARAGRAPH_SCAN));
    // ~keep A code span of the converter stays on its line, so the pairing starts at a line
    // ~keep start. A longer line stays as it is: a start inside a span would pair wrongly.
    if settled.is_none() && floor > 0 {
        match bytes[floor..].iter().position(|&byte| byte == b'\n') {
            Some(newline) => floor += newline + 1,
            None => return Vec::new(),
        }
    }
    if let Some(start) = bytes[floor..].windows(2).rposition(|pair| pair == b"\n\n") {
        floor += start;
    }
    if !bytes[floor..].contains(&b'`') {
        return Vec::new();
    }
    pair_backticks(bytes, floor).1
}

/// The start of the last line, up to the one that holds `end`, that opens a list item or a
/// heading: no code span before it reaches into it.
fn last_block_start(bytes: &[u8], from: usize, end: usize) -> usize {
    // ~keep A block that starts before `from` drops no backtick.
    let floor = from.min(end);
    let mut line_end = end;
    while let Some(newline) = bytes[floor..line_end].iter().rposition(|&byte| byte == b'\n') {
        let start = floor + newline + 1;
        if opens_interrupting_block(&bytes[start..]) {
            return start;
        }
        line_end = start - 1;
    }
    0
}

/// Whether `line` starts a list item or a heading, which interrupts a `CommonMark` paragraph.
fn opens_interrupting_block(line: &[u8]) -> bool {
    let indent = line.iter().take_while(|&&byte| matches!(byte, b' ' | b'>')).count();
    let rest = &line[indent..];
    let hashes = rest.iter().take_while(|&&byte| byte == b'#').count();
    [b"- ", b"* ", b"+ "].iter().any(|marker| rest.starts_with(*marker))
        || rest.starts_with(b"1. ")
        || (hashes > 0 && rest.get(hashes) == Some(&b' '))
}

/// Escape a shape that starts before `at` and that the text written from `at` on completes.
///
/// `page_backtick` is what is known of the backticks that the page wrote, or `None` where the
/// caller handles them.
pub fn escape_join(
    buffer: &mut String,
    at: usize,
    format: OutputFormat,
    definitions: bool,
    page_backtick: Option<&Cell<PageBacktick>>,
) {
    if at == 0 || at >= buffer.len() || !buffer.is_char_boundary(at) {
        return;
    }
    let length = buffer.len();
    if let Some(page) = page_backtick {
        escape_open_backticks(buffer, at, format, page);
    }
    // ~keep Those escapes all stand before `at`.
    let at = at + (buffer.len() - length);
    let bytes = buffer.as_bytes();
    let (before, next) = (bytes[at - 1], bytes[at]);
    let open = !is_escaped(bytes, at - 1);
    let joined = match (before, next) {
        (b']', b'(') if open => Some(at),
        (b']' | b'!', b'[') if open && !opens_written_link(bytes, at) => Some(at),
        _ => None,
    };
    let definition = definitions.then(|| definition_colon(bytes, at)).flatten();
    let fence = (format == OutputFormat::Djot)
        .then(|| {
            let spaces = bytes[at..]
                .iter()
                .take_while(|&&byte| matches!(byte, b' ' | b'\t'))
                .count();
            Some(at + spaces).filter(|&index| bytes.get(index) == Some(&b'=') && follows_fence(bytes, index))
        })
        .flatten();
    let raw = (format == OutputFormat::Djot && before == b'`' && open)
        .then(|| raw_format_end(bytes, at))
        .flatten();
    let mut escapes: Vec<usize> = [completed_angle(bytes, at, format), joined, definition, fence, raw]
        .into_iter()
        .flatten()
        .collect();
    escapes.sort_unstable();
    escapes.dedup();
    insert_backslashes(buffer, &escapes);
}

/// The `}` of a `{=format}` at `at`, which a code span before it turns into raw syntax. A mark
/// writes the `{=` itself, so the page text after it spells the rest.
fn raw_format_end(bytes: &[u8], at: usize) -> Option<usize> {
    let name = bytes[at..].strip_prefix(b"{=")?;
    let length = name.iter().take_while(|byte| byte.is_ascii_alphanumeric()).count();
    (length > 0 && name.get(length) == Some(&b'}')).then_some(at + 2 + length)
}

/// The `:` that makes a definition of a label which the text from `at` on closes.
fn definition_colon(bytes: &[u8], at: usize) -> Option<usize> {
    let end = bytes.len().min(at + MAX_LABEL_LEN);
    let close = (at..end).find(|&index| matches!(bytes[index], b'[' | b']') && !is_escaped(bytes, index));
    let colon = match close {
        // ~keep The label closes before `at`, and the `:` opens the element.
        _ if bytes[at] == b':' && bytes[at - 1] == b']' => at,
        Some(close) if bytes[close] == b']' && bytes.get(close + 1) == Some(&b':') => close + 1,
        _ => return None,
    };
    (ends_definition_label(bytes, colon - 1) && !is_escaped(bytes, colon)).then_some(colon)
}

/// Whether the `[` at `at` opens a link, a footnote or a checkbox that the converter writes.
fn opens_written_link(bytes: &[u8], at: usize) -> bool {
    if matches!(bytes.get(at + 1), Some(b'^')) || matches!(bytes.get(at + 1..at + 3), Some(b" ]" | b"x]")) {
        return true;
    }
    let mut depth = 0usize;
    for index in at..bytes.len().min(at + MAX_LABEL_LEN) {
        match bytes[index] {
            b'[' if !is_escaped(bytes, index) => depth += 1,
            b']' if !is_escaped(bytes, index) => {
                depth -= 1;
                if depth == 0 {
                    return matches!(bytes.get(index + 1), Some(b'(' | b'['));
                }
            }
            _ => {}
        }
    }
    false
}

/// The `<` before `at` that only the text from `at` on makes a tag or an autolink: no white
/// space, `<` or `>` stands between the two.
fn completed_angle(bytes: &[u8], at: usize, format: OutputFormat) -> Option<usize> {
    let floor = at.saturating_sub(MAX_LABEL_LEN);
    let open = (floor..at)
        .rev()
        .find(|&index| bytes[index] <= b' ' || matches!(bytes[index], b'<' | b'>'))?;
    let djot = format == OutputFormat::Djot;
    let completes = bytes[open] == b'<'
        && !is_escaped(bytes, open)
        && !opens_raw_html_tag(&bytes[..at], open)
        && (opens_raw_html_tag(bytes, open) || opens_autolink(&bytes[open + 1..], djot));
    completes.then_some(open)
}

/// Whether `rest`, the text after a `{`, can start a Djot attribute set: a class, an id, a
/// comment, a raw format or a key with `=`, or a part of one that a later element completes.
fn opens_attributes(rest: &[u8]) -> bool {
    let mut rest = rest.iter().skip_while(|byte| byte.is_ascii_whitespace()).copied();
    match rest.next() {
        None | Some(b'.' | b'#' | b'%' | b'=') => true,
        Some(first) => {
            let is_key = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b':' | b'-');
            // ~keep White space alone may remain: the next element can write the `=`.
            is_key(first)
                && rest
                    .find(|&byte| !is_key(byte) && !byte.is_ascii_whitespace())
                    .is_none_or(|byte| byte == b'=')
        }
    }
}

/// The code spans of one line each in the text from `from` on, and each backtick of the runs
/// that nothing closes.
fn pair_backticks(bytes: &[u8], from: usize) -> (Vec<(usize, usize)>, Vec<usize>) {
    let mut runs = Vec::new();
    let mut at = from;
    while at < bytes.len() {
        let length = bytes[at..].iter().take_while(|&&byte| byte == b'`').count();
        if length >= 3 && opens_fence(bytes, at, length) {
            at = fence_end(bytes, at + length, length);
            continue;
        }
        if length > 0 {
            runs.push((at, length));
        }
        at += length.max(1);
    }
    let mut closers = vec![None; runs.len()];
    let mut next_of_length = HashMap::new();
    for (index, &(_, length)) in runs.iter().enumerate().rev() {
        closers[index] = next_of_length.insert(length, index);
    }
    let (mut spans, mut unpaired, mut index) = (Vec::new(), Vec::new(), 0);
    while index < runs.len() {
        let (start, length) = runs[index];
        // ~keep A backslash makes the first backtick of an opening run text.
        if let Some(close) = closers[index].filter(|_| !is_escaped(bytes, start)) {
            let end = runs[close].0 + length;
            if !bytes[start..end].contains(&b'\n') {
                spans.push((start, end));
            }
            index = close + 1;
        } else {
            unpaired.extend(start + usize::from(is_escaped(bytes, start))..start + length);
            index += 1;
        }
    }
    (spans, unpaired)
}

/// Whether the run of `length` backticks at `at` opens a fenced code block: it starts its line
/// and no other backtick follows on it.
fn opens_fence(bytes: &[u8], at: usize, length: usize) -> bool {
    starts_a_line(bytes, at)
        && !bytes[at + length..]
            .iter()
            .take_while(|&&byte| byte != b'\n')
            .any(|&byte| byte == b'`')
}

/// The end of the fenced block whose opening run of `length` backticks ends at `from`, or the
/// end of the text when nothing closes it.
fn fence_end(bytes: &[u8], from: usize, length: usize) -> usize {
    let mut at = from;
    while at < bytes.len() {
        let run = bytes[at..].iter().take_while(|&&byte| byte == b'`').count();
        if run >= length && starts_a_line(bytes, at) {
            return at + run;
        }
        at += run.max(1);
    }
    bytes.len()
}

/// Write a backslash before each position of `escapes`, which ascend. Returns whether any did.
fn insert_backslashes(buffer: &mut String, escapes: &[usize]) -> bool {
    let Some(&first) = escapes.first() else {
        return false;
    };
    // ~keep One rewrite of the tail: an insert for each escape would be quadratic.
    let tail = buffer.split_off(first);
    let mut copied = 0;
    for index in escapes {
        buffer.push_str(&tail[copied..index - first]);
        buffer.push('\\');
        copied = index - first;
    }
    buffer.push_str(&tail[copied..]);
    true
}

pub fn is_escaped(bytes: &[u8], index: usize) -> bool {
    bytes.len() > index && bytes[..index].iter().rev().take_while(|&&byte| byte == b'\\').count() % 2 == 1
}

/// Whether only markers of block quotes and list items stand before `index` on its line.
fn starts_a_line(bytes: &[u8], index: usize) -> bool {
    bytes[..index]
        .iter()
        .rev()
        .take_while(|&&byte| byte != b'\n')
        .all(|&byte| {
            matches!(
                byte,
                b' ' | b'\t' | b'>' | b'-' | b'*' | b'+' | b'.' | b')' | b'0'..=b'9'
            )
        })
}

/// Whether the `]` at `close` ends a label that opens a line, so `:` makes it a definition.
fn ends_definition_label(bytes: &[u8], close: usize) -> bool {
    if is_escaped(bytes, close) {
        return false;
    }
    let floor = close.saturating_sub(MAX_LABEL_LEN);
    (floor..close)
        .rev()
        .find(|&index| matches!(bytes[index], b'[' | b']') && !is_escaped(bytes, index))
        .is_some_and(|open| bytes[open] == b'[' && starts_a_line(bytes, open))
}

/// Whether `rest`, the text after a `<`, starts an autolink.
///
/// ~keep The `>` can come from a later element, so an address that reaches the end of the text
/// ~keep counts; white space or a `<` before any `>` ends it. `CommonMark` takes a URI scheme or
/// ~keep an email address; Djot takes any run without white space that holds `:` or `@`.
fn opens_autolink(rest: &[u8], djot: bool) -> bool {
    let run = |accepts: fn(u8) -> bool| rest.iter().take_while(|&&byte| accepts(byte)).count();
    let address_end = |marker: usize| {
        rest[marker..]
            .iter()
            .find(|&&byte| byte <= b' ' || matches!(byte, b'<' | b'>'))
            .is_none_or(|&byte| byte == b'>')
    };
    if djot {
        let marker = run(|byte| byte > b' ' && !matches!(byte, b'<' | b'>' | b':' | b'@'));
        return matches!(rest.get(marker), Some(b':' | b'@')) && address_end(marker);
    }
    let scheme = run(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.'));
    if (2..=32).contains(&scheme) && rest[0].is_ascii_alphabetic() && rest.get(scheme) == Some(&b':') {
        return address_end(scheme);
    }
    let local = run(|byte| byte.is_ascii_alphanumeric() || b".!#$%&'*+/=?^_`{|}~-".contains(&byte));
    local > 0
        && rest.get(local) == Some(&b'@')
        && rest.get(local + 1).is_some_and(u8::is_ascii_alphanumeric)
        && address_end(local)
}

/// Whether `bytes[at]` follows a code fence, where `=` names a Djot raw block.
fn follows_fence(bytes: &[u8], at: usize) -> bool {
    let spaces = bytes[..at]
        .iter()
        .rev()
        .take_while(|&&byte| matches!(byte, b' ' | b'\t'))
        .count();
    let end = at - spaces;
    let Some(&marker @ (b'`' | b'~')) = end.checked_sub(1).and_then(|index| bytes.get(index)) else {
        return false;
    };
    let run = bytes[..end].iter().rev().take_while(|&&byte| byte == marker).count();
    run >= 3 && starts_a_line(bytes, end - run)
}

/// Escape every `|` in a Markdown table cell that no backslash escapes yet.
///
/// GFM splits a row on each unescaped `|` before it reads any inline syntax, so a pipe in a
/// code span, a link destination or title, an image description or a flattened nested table
/// ends the cell like a pipe in plain text does, and the row no longer matches the delimiter
/// row. `\|` is a literal pipe everywhere in a cell, code spans included. A pipe after an odd
/// run of backslashes is escaped already and stays as it is.
pub fn escape_cell_pipes(text: &str) -> Cow<'_, str> {
    if !text.contains('|') {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len() + 4);
    let mut backslashes = 0usize;
    for c in text.chars() {
        if c == '|' && backslashes.is_multiple_of(2) {
            out.push('\\');
        }
        backslashes = if c == '\\' { backslashes + 1 } else { 0 };
        out.push(c);
    }
    Cow::Owned(out)
}

/// Escape every unescaped backtick and dash in literal text emitted into a Djot table cell. ~keep
///
/// Djot treats even an unmatched backtick as the start of a verbatim span, which then
/// consumes the rest of the row and its delimiter row, and parses dash runs as en/em dashes.
/// Callers pass only fragments in which these characters came from literal text, before
/// combining them with generated markup delimiters, so generated syntax remains unchanged.
/// A character after an odd run of backslashes is already escaped.
pub fn escape_djot_table_cell_literal(
    text: &str,
    output_format: crate::options::OutputFormat,
    in_table_cell: bool,
) -> Cow<'_, str> {
    if output_format != crate::options::OutputFormat::Djot
        || !in_table_cell
        || (!text.contains('`') && !text.contains('-'))
    {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len() + 4);
    let mut backslashes = 0usize;
    for c in text.chars() {
        if matches!(c, '`' | '-') && backslashes.is_multiple_of(2) {
            out.push('\\');
        }
        backslashes = if c == '\\' { backslashes + 1 } else { 0 };
        out.push(c);
    }
    Cow::Owned(out)
}

/// Escape any bare pipe left in a nested table's rendered markdown: one that is neither
/// already backslash-escaped nor inside a matched backtick code span (a `CommonMark`-
/// compliant reparse does not treat either as a cell delimiter, so this must not touch
/// them either).
///
/// Scoped to a nested `<table>`'s own rendered text (see the call site in
/// [`render_cell_text`]). Markdown output then escapes the whole cell with
/// [`escape_cell_pipes`], because GFM also splits a row on a pipe in a code span.
///
/// Walks backtick runs the same way a spec-compliant parser does: a run of N backticks
/// opens a code span only if a later run of exactly N backticks closes it; otherwise the
/// backticks are literal text and any pipes among them still need escaping.
pub fn escape_bare_pipes_outside_code_spans(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() + 4);
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' && i + 1 < chars.len() {
            out.push(c);
            out.push(chars[i + 1]);
            i += 2;
            continue;
        }
        if c == '`' {
            let run_start = i;
            while i < chars.len() && chars[i] == '`' {
                i += 1;
            }
            let run_len = i - run_start;
            if let Some(close_start) = find_matching_backtick_run(&chars, i, run_len) {
                out.extend(&chars[run_start..close_start + run_len]);
                i = close_start + run_len;
            } else {
                out.extend(&chars[run_start..i]);
            }
            continue;
        }
        if c == '|' {
            out.push('\\');
            out.push('|');
        } else {
            out.push(c);
        }
        i += 1;
    }
    out
}

// ~keep Lives here, shared, rather than beside either caller. Both tiers must escape a
// ~keep flattened nested table identically or the output forks: unescaped, these pipes are
// ~keep read as the OUTER row's cell delimiters on reparse, and GFM truncates the row to the
// ~keep header's column count, dropping the inner cells outright. That is content loss, and a
// ~keep silently drifting second copy would reintroduce it on whichever tier fell behind.

/// Find the start index of the next backtick run of exactly `run_len` backticks at or
/// after `start`, treating a longer or shorter run as not matching (mirroring `CommonMark`
/// code span matching, which requires an exact backtick-count match).
pub const fn find_matching_backtick_run(chars: &[char], start: usize, run_len: usize) -> Option<usize> {
    let mut i = start;
    while i < chars.len() {
        if chars[i] == '`' {
            let candidate_start = i;
            while i < chars.len() && chars[i] == '`' {
                i += 1;
            }
            if i - candidate_start == run_len {
                return Some(candidate_start);
            }
        } else {
            i += 1;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::super::content::{chomp_inline, merge_adjacent_emphasis, normalize_link_label};
    use super::*;

    #[test]
    fn escape_cell_pipes_escapes_each_pipe_no_backslash_escapes() {
        assert!(matches!(escape_cell_pipes("a b"), Cow::Borrowed("a b")));
        assert_eq!(escape_cell_pipes("a|b"), r"a\|b");
        assert_eq!(escape_cell_pipes(r"a\|b"), r"a\|b");
        assert_eq!(escape_cell_pipes(r"a\\|b"), r"a\\\|b");
        assert_eq!(escape_cell_pipes("`a|b` [t](u|v)"), r"`a\|b` [t](u\|v)");
        assert_eq!(escape_cell_pipes("||"), r"\|\|");
    }

    #[test]
    fn escape_djot_table_cell_literal_escapes_only_unescaped_backticks_in_scope() {
        use crate::options::OutputFormat;

        assert!(matches!(
            escape_djot_table_cell_literal("a`b", OutputFormat::Markdown, true),
            Cow::Borrowed("a`b")
        ));
        assert!(matches!(
            escape_djot_table_cell_literal("a`b", OutputFormat::Djot, false),
            Cow::Borrowed("a`b")
        ));
        assert_eq!(escape_djot_table_cell_literal("a`b", OutputFormat::Djot, true), r"a\`b");
        assert_eq!(
            escape_djot_table_cell_literal(r"a\`b", OutputFormat::Djot, true),
            r"a\`b"
        );
        assert_eq!(
            escape_djot_table_cell_literal(r"a\\`b", OutputFormat::Djot, true),
            r"a\\\`b"
        );
        assert_eq!(
            escape_djot_table_cell_literal("``a``", OutputFormat::Djot, true),
            r"\`\`a\`\`"
        );
        assert_eq!(
            escape_djot_table_cell_literal("a---b", OutputFormat::Djot, true),
            r"a\-\-\-b"
        );
        assert_eq!(
            escape_djot_table_cell_literal(r"a\-b", OutputFormat::Djot, true),
            r"a\-b"
        );
    }

    #[test]
    fn escape_link_label_leaves_plain_text_unchanged() {
        assert_eq!(escape_link_label("plain text"), "plain text");
    }

    #[test]
    fn escape_link_label_escapes_an_unmatched_closing_bracket() {
        assert_eq!(escape_link_label("]"), "\\]");
    }

    // ~keep A `[...]` pair with a local opener and no trailing `(`/`[` is left unescaped
    // ~keep even though it superficially resembles the unmatched-bracket case above: the
    // ~keep opener/closer here match each other, so unlike a bare `]` they do not close
    // ~keep the caller's own wrapping bracket early.
    #[test]
    fn escape_link_label_leaves_a_matched_non_link_shaped_pair_unchanged() {
        assert_eq!(escape_link_label("[link]"), "[link]");
    }

    #[test]
    fn escape_link_label_leaves_balanced_nested_brackets_unchanged() {
        assert_eq!(escape_link_label("[outer [inner]]"), "[outer [inner]]");
    }

    // ~keep Regression for Cluster B (image alt text losing its nested destination):
    // ~keep `<img alt="[foo](uri2)">` must not let the alt text's own `[foo](uri2)` be
    // ~keep reparsed as a real nested link, or `uri2` is silently dropped on a second
    // ~keep conversion pass (CommonMark parses an image's alt as full inline content).
    #[test]
    fn escape_link_label_escapes_a_link_shaped_bracket_pair() {
        assert_eq!(escape_link_label("[foo](uri2)"), "\\[foo\\](uri2)");
    }

    // ~keep Same hazard, reference-link form: `[foo][ref]` is just as reparsable as
    // ~keep `[foo](uri2)`.
    #[test]
    fn escape_link_label_escapes_a_reference_link_shaped_bracket_pair() {
        assert_eq!(escape_link_label("[foo][ref]"), "\\[foo\\][ref]");
    }

    // ~keep A `[...]` NOT immediately followed by `(` or `[` cannot complete a link on
    // ~keep reparse, so it is left alone -- this is the exact shape the task's proposed
    // ~keep narrower rule ("escape `]` only before `(`") would also leave alone, but this
    // ~keep also confirms plain non-link-shaped bracket text is unaffected.
    #[test]
    fn escape_link_label_leaves_non_link_shaped_brackets_unchanged() {
        assert_eq!(escape_link_label("see [note] here"), "see [note] here");
    }

    // ~keep Regression: a link whose *label* is a real, intentionally-emitted nested
    // ~keep image (`![moon](moon.jpg)`, CommonMark permits images -- just not links --
    // ~keep inside link text) must not be escaped merely because it is link-shaped: it
    // ~keep is not literal text, it is markdown this converter already produced while
    // ~keep walking a nested `<img>`. Caught by `commonmark_compliance_test`'s example
    // ~keep 517 (`[![moon](moon.jpg)](/uri)`) before this exemption was added.
    #[test]
    fn escape_link_label_does_not_escape_a_nested_image() {
        assert_eq!(escape_link_label("![moon](moon.jpg)"), "![moon](moon.jpg)");
    }

    // ~keep A link-shaped bracket pair still nested inside an outer, non-link-shaped
    // ~keep bracket pair: only the inner (dangerous) pair is escaped, and the escape is
    // ~keep inserted at the correct byte offset for the *matching* opener, not just
    // ~keep prepended to the whole string.
    #[test]
    fn escape_link_label_escapes_only_the_link_shaped_inner_pair() {
        assert_eq!(escape_link_label("[a[b](c)]"), "[a\\[b\\](c)]");
    }

    // ~keep Regression for issue #499: an unmatched `[` is the mirror hazard of the
    // ~keep unmatched-`]` case above -- left alone, `![[A;B)](S)` reparses as dangling
    // ~keep `!` text followed by a real `[A;B)](S)` link, silently dropping the image.
    #[test]
    fn escape_link_label_escapes_an_unmatched_opening_bracket() {
        assert_eq!(escape_link_label("[A;B)"), "\\[A;B)");
    }

    #[test]
    fn escape_link_label_escapes_an_unmatched_opening_bracket_before_plain_text() {
        assert_eq!(escape_link_label("[a"), "\\[a");
    }

    // ~keep The outer `[` is unmatched and must be escaped; the inner `[a]` is a
    // ~keep matched, non-link-shaped pair and stays untouched -- the two rules apply
    // ~keep independently at their own byte offsets.
    #[test]
    fn escape_link_label_escapes_an_unmatched_outer_bracket_around_a_matched_inner_pair() {
        assert_eq!(escape_link_label("[[a]"), "\\[[a]");
    }

    #[test]
    fn escape_link_label_escapes_an_unmatched_opening_bracket_after_plain_text() {
        assert_eq!(escape_link_label("a[b"), "a\\[b");
    }

    #[test]
    fn escape_link_label_leaves_an_already_escaped_opening_bracket_unchanged() {
        assert_eq!(escape_link_label("\\[a"), "\\[a");
    }

    #[test]
    fn escape_image_alt_encodes_blank_line_as_html_line_feed() {
        assert_eq!(escape_image_alt("A\n\n B C", OutputFormat::Markdown), "A&#10;\n B C");
    }

    #[test]
    fn escape_image_alt_encodes_each_blank_line_without_losing_line_feeds() {
        assert_eq!(escape_image_alt("A\n\n\nB", OutputFormat::Markdown), "A&#10;&#10;\nB");
    }

    #[test]
    fn escape_image_alt_encodes_space_and_tab_only_blank_lines() {
        assert_eq!(escape_image_alt("A\n \nB", OutputFormat::Markdown), "A&#10; \nB");
        assert_eq!(escape_image_alt("A\n\t\nB", OutputFormat::Markdown), "A&#10;\t\nB");
    }

    #[test]
    fn escape_image_alt_preserves_single_newline() {
        assert_eq!(escape_image_alt("A\nB", OutputFormat::Markdown), "A\nB");
    }

    // ~keep Regression for CommonMark spec examples 642/643: a `<br>`-produced hard
    // ~keep line break (`"  \n"`, matching `NewlineStyle::Spaces`) mid-label must
    // ~keep survive, not collapse to a plain space.
    #[test]
    fn normalize_link_label_preserves_a_mid_label_spaces_style_hard_break() {
        assert_eq!(normalize_link_label("foo  \nbar"), "foo  \nbar");
    }

    #[test]
    fn normalize_link_label_preserves_a_mid_label_backslash_style_hard_break() {
        assert_eq!(normalize_link_label("foo\\\nbar"), "foo\\\nbar");
    }

    // ~keep Issue #497: a break at the label's edge is real content, not incidental
    // ~keep whitespace. `<a href="H">A<br></a>B` renders as A, a line break, then B, and
    // ~keep `[A  \n](H)B` re-parses to exactly that -- verified against comrak. These two
    // ~keep previously asserted the opposite (the break dropped), which is where the bug
    // ~keep lived: the whole label was `str::trim`-ed, and a flattened `"  \n"` is
    // ~keep indistinguishable from trailing source whitespace before a `</a>`.
    #[test]
    fn normalize_link_label_keeps_a_leading_hard_break() {
        assert_eq!(normalize_link_label("  \nbar"), "  \nbar");
    }

    #[test]
    fn normalize_link_label_keeps_a_trailing_hard_break() {
        assert_eq!(normalize_link_label("foo  \n"), "foo  \n");
    }

    #[test]
    fn normalize_link_label_keeps_a_boundary_hard_break_past_incidental_whitespace() {
        assert_eq!(normalize_link_label(" \u{a0}foo  \n "), "foo  \n");
    }

    // ~keep A run of breaks at one edge collapses to a single break: two adjacent markers
    // ~keep put a blank line in the label, and a blank line ends the paragraph the link
    // ~keep lives in -- destroying the link rather than preserving a second break nobody
    // ~keep can see.
    #[test]
    fn normalize_link_label_collapses_a_run_of_boundary_hard_breaks_to_one() {
        assert_eq!(normalize_link_label("  \n  \nbar"), "  \nbar");
        assert_eq!(normalize_link_label("foo  \n  \n"), "foo  \n");
    }

    // ~keep A break needs a line on both sides to mean anything, so a label of nothing but
    // ~keep breaks still collapses to empty and the caller's own href fallback takes over.
    #[test]
    fn normalize_link_label_drops_a_label_that_is_only_hard_breaks() {
        assert_eq!(normalize_link_label("  \n"), "");
        assert_eq!(normalize_link_label("  \n  \n"), "");
    }

    // ~keep An ordinary soft newline (no `<br>` behind it, e.g. wrapped source text)
    // ~keep still collapses to a single space -- only the two exact hard-break marker
    // ~keep shapes are preserved.
    #[test]
    fn normalize_link_label_still_collapses_an_incidental_newline_to_a_space() {
        assert_eq!(normalize_link_label("foo\nbar"), "foo bar");
        assert_eq!(normalize_link_label("foo \n bar"), "foo bar");
    }

    #[test]
    fn normalize_link_label_still_collapses_ordinary_whitespace_runs() {
        assert_eq!(normalize_link_label("foo   bar"), "foo bar");
        assert_eq!(normalize_link_label("  foo bar  "), "foo bar");
    }

    // ~keep Regression for a real collision in an earlier version of this function: it used
    // ~keep Private Use Area code points (U+E000/U+E001) as placeholders for the hard-break
    // ~keep markers, reasoning that no producer this crate parses assigns them. That is false
    // ~keep -- icon fonts live in the PUA (Bootstrap 3's Glyphicons start at U+E001) -- so a
    // ~keep label already containing that literal character collided with the placeholder and
    // ~keep reappeared as a spurious hard break once the placeholder was "restored". The
    // ~keep trigger needs both a literal PUA character AND a real hard-break marker in the
    // ~keep same label -- a PUA character alone never entered the placeholder-substitution
    // ~keep branch at all, which is why this was not caught by the other tests above.
    #[test]
    fn normalize_link_label_does_not_confuse_a_literal_pua_character_with_the_spaces_sentinel() {
        assert_eq!(normalize_link_label("a\u{E000}b  \nc"), "a\u{E000}b  \nc");
    }

    #[test]
    fn normalize_link_label_does_not_confuse_a_literal_pua_character_with_the_backslash_sentinel() {
        assert_eq!(normalize_link_label("a\u{E001}b\\\nc"), "a\u{E001}b\\\nc");
    }

    // ~keep The Glyphicon code point itself (U+E001) is exactly the second placeholder this
    // ~keep function used to use, so this pins the specific real-world icon-font byte, not
    // ~keep just "some" PUA character.
    #[test]
    fn normalize_link_label_preserves_a_glyphicon_code_point_alongside_a_spaces_style_hard_break() {
        assert_eq!(normalize_link_label("\u{E001} foo  \nbar"), "\u{E001} foo  \nbar");
    }

    #[test]
    fn normalize_link_label_preserves_a_glyphicon_code_point_alongside_a_backslash_style_hard_break() {
        assert_eq!(normalize_link_label("\u{E001} foo\\\nbar"), "\u{E001} foo\\\nbar");
    }

    // ~keep ── chomp_inline whitespace-only dedup (issue #481) ──────────────────────────

    #[test]
    fn chomp_inline_returns_a_single_space_prefix_for_whitespace_only_content() {
        assert_eq!(chomp_inline(" "), (" ", "", ""));
    }

    #[test]
    fn chomp_inline_returns_a_single_space_prefix_for_a_multi_char_whitespace_only_run() {
        assert_eq!(chomp_inline("   "), (" ", "", ""));
        assert_eq!(chomp_inline("\t "), (" ", "", ""));
    }

    #[test]
    fn chomp_inline_preserves_a_hard_trailing_linebreak_over_the_whitespace_only_collapse() {
        assert_eq!(chomp_inline("  \n"), (" ", "  \n", ""));
        assert_eq!(chomp_inline("\\\n"), ("", "\\\n", ""));
    }

    #[test]
    fn chomp_inline_leaves_non_whitespace_content_unaffected() {
        assert_eq!(chomp_inline(" a "), (" ", " ", "a"));
        assert_eq!(chomp_inline("a"), ("", "", "a"));
    }

    #[test]
    fn chomp_inline_returns_empty_for_empty_input() {
        assert_eq!(chomp_inline(""), ("", "", ""));
    }

    // ~keep ── merge_adjacent_emphasis (issue #483) ─────────────────────────────────────

    #[test]
    fn merge_adjacent_emphasis_pops_a_lone_matching_close_marker() {
        let mut output = String::from("*A*");
        assert!(merge_adjacent_emphasis(&mut output, '*', 1));
        assert_eq!(output, "*A");
    }

    #[test]
    fn merge_adjacent_emphasis_pops_a_double_matching_close_marker() {
        let mut output = String::from("**A**");
        assert!(merge_adjacent_emphasis(&mut output, '*', 2));
        assert_eq!(output, "**A");
    }

    #[test]
    fn merge_adjacent_emphasis_returns_false_when_output_does_not_end_with_the_marker() {
        let mut output = String::from("*A* ");
        assert!(!merge_adjacent_emphasis(&mut output, '*', 1));
        assert_eq!(output, "*A* ", "untouched on refusal");
    }

    #[test]
    fn merge_adjacent_emphasis_refuses_a_run_longer_than_count() {
        // ~keep `***x***` must not be half-eaten: a trailing run of 3 is not "exactly 2".
        let mut output = String::from("***x***");
        assert!(!merge_adjacent_emphasis(&mut output, '*', 2));
        assert_eq!(output, "***x***");
    }

    #[test]
    fn merge_adjacent_emphasis_refuses_when_the_run_is_shorter_than_count() {
        let mut output = String::from("*A*");
        assert!(!merge_adjacent_emphasis(&mut output, '*', 2));
        assert_eq!(output, "*A*");
    }

    #[test]
    fn merge_adjacent_emphasis_refuses_an_escaped_literal_asterisk() {
        // ~keep `\*` immediately before the run: the preceding character is a backslash,
        // ~keep so this is a literal escaped asterisk, not a mergeable close marker.
        let mut output = String::from(r"a\*");
        assert!(!merge_adjacent_emphasis(&mut output, '*', 1));
        assert_eq!(output, r"a\*");
    }

    #[test]
    fn merge_adjacent_emphasis_returns_false_for_zero_count() {
        let mut output = String::from("*A*");
        assert!(!merge_adjacent_emphasis(&mut output, '*', 0));
        assert_eq!(output, "*A*");
    }

    #[test]
    fn merge_adjacent_emphasis_respects_the_underscore_symbol_variant() {
        let mut output = String::from("__A__");
        assert!(merge_adjacent_emphasis(&mut output, '_', 2));
        assert_eq!(output, "__A");
    }

    #[test]
    fn opens_block_reads_an_ordered_marker_by_its_value() {
        for line in ["1. x", "1) x", "01. x", "001) x", "000000001. x", "01.\tx"] {
            assert!(opens_block(line), "{line:?} starts a list at 1");
        }
        for line in [
            "0000000001. x",
            "2. x",
            "02. x",
            "0. x",
            "00. x",
            "10. x",
            "11. x",
            "01.",
            "01. ",
            "01.x",
            "01",
        ] {
            assert!(!opens_block(line), "{line:?} cannot interrupt a paragraph");
        }
        assert_eq!(block_opener_offset("001) x"), Some(3));
        assert_eq!(block_opener_offset("1. x"), Some(1));
    }

    fn escaped_continuation(before: &str, text: &str) -> String {
        let mut buffer = format!("{before}{text}");
        escape_continuation_line_start(&mut buffer, before.len(), false);
        buffer
    }

    #[test]
    fn should_escape_block_prefixes_split_across_text_fragments() {
        for (before, text, in_list_item, expected) in [
            ("", "# x", false, "\\# x"),
            ("1.", " x", false, "1\\. x"),
            ("a\u{c} ", "# x", false, "a\u{c} # x"),
            ("\u{c} ", "# x", false, "\u{c} # x"),
            ("1.", "\u{c} x", false, "1.\u{c} x"),
            ("- ", "# x", true, "- \\# x"),
        ] {
            let mut buffer = format!("{before}{text}");
            escape_block_start(&mut buffer, before.len(), in_list_item, false);
            assert_eq!(buffer, expected, "{before:?} + {text:?}");
        }
    }

    #[test]
    fn escape_continuation_line_start_escapes_a_line_after_text() {
        assert_eq!(escaped_continuation("a  \n", "1) t"), "a  \n1\\) t");
        assert_eq!(escaped_continuation("x\n- a  \n  ", "- t"), "x\n- a  \n  \\- t");
        assert_eq!(escaped_continuation("a\\\n\t", "> t"), "a\\\n\t\\> t");
        assert_eq!(escaped_continuation("a  \n", "-\nx"), "a  \n\\-\nx");
    }

    #[test]
    fn escape_continuation_line_start_uses_the_enclosing_inline_buffer_context() {
        let mut buffer = String::from("- t");
        escape_continuation_line_start(&mut buffer, 0, true);
        assert_eq!(buffer, "\\- t");
    }

    #[test]
    fn escape_continuation_line_start_leaves_other_text_alone() {
        for (before, text) in [
            ("", "1) t"),
            ("a", "1) t"),
            ("a  \nb ", "1) t"),
            ("a\n\n", "1) t"),
            ("a\n  \n", "1) t"),
            ("a  \n", "2. t"),
            ("a  \n", "    1) t"),
            ("a  \n", "1)\n- t"),
        ] {
            assert_eq!(
                escaped_continuation(before, text),
                format!("{before}{text}"),
                "{before:?} {text:?}"
            );
        }
    }

    #[test]
    fn escape_paragraph_start_escapes_a_link_reference_definition() {
        for text in [
            "[a]: b",
            "[a]:",
            "[a]:b \"t\"",
            "[a]:b 't'",
            "[a]: b (t)",
            "[a]: <b c>",
            "[a]: <>",
            "[**a**]: b",
            "[a\\]]: b",
            "[a]: b(c)",
            "[a]: b\"t\"",
        ] {
            assert_eq!(escape_paragraph_start(text, b'='), format!("\\{text}"), "{text:?}");
        }
        assert_eq!(escape_paragraph_start("[a]: b", b'-'), "\\[a]: b");
    }

    #[test]
    fn escape_paragraph_start_leaves_a_line_that_starts_no_definition() {
        for text in [
            "[a]: b c",
            "[a]: b \"t\" x",
            "[a]: b\\ c",
            "[a]: b \"t",
            "[a]: b (t(u))",
            "[a]: b (t(u)",
            "[a]: <b>\"t\"",
            "[a[b]: c",
            "[a]: b(",
            "[a]: <b",
            "[a]: <b<c>",
            "[a] b",
            "[a]",
            "[ ]: b",
            "[a][b]: c",
            "[[a]]: b",
            "a [b]: c",
            "plain text",
        ] {
            assert_eq!(escape_paragraph_start(text, b'='), text, "{text:?}");
        }
        assert_eq!(escape_paragraph_start("[a]:", b'-'), "[a]:");
        let long_label = format!("[{}]: b", "é".repeat(1000));
        assert_eq!(escape_paragraph_start(&long_label, b'='), long_label);
        let longest_label = format!("[{}]: b", "é".repeat(999));
        assert_eq!(
            escape_paragraph_start(&longest_label, b'='),
            format!("\\{longest_label}")
        );
    }

    #[test]
    fn atx_closing_sequence_offset_finds_a_run_the_line_closes_on() {
        assert_eq!(atx_closing_sequence_offset("#"), Some(0));
        assert_eq!(atx_closing_sequence_offset("##"), Some(0));
        assert_eq!(atx_closing_sequence_offset("a #"), Some(2));
        assert_eq!(atx_closing_sequence_offset("a ##"), Some(2));
        assert_eq!(atx_closing_sequence_offset("a\t#"), Some(2));
        assert_eq!(atx_closing_sequence_offset("a # #"), Some(4));
        assert_eq!(atx_closing_sequence_offset("**a** #"), Some(6));
        for text in ["a#", "a \\#", "a \\\\#", "#a", "a # b", "plain text", ""] {
            assert_eq!(atx_closing_sequence_offset(text), None, "{text:?}");
        }
    }

    #[test]
    fn merge_adjacent_emphasis_returns_false_on_empty_output() {
        let mut output = String::new();
        assert!(!merge_adjacent_emphasis(&mut output, '*', 1));
        assert_eq!(output, "");
    }
}
