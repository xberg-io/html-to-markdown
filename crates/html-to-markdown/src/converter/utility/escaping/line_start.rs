//! Escapes page text that would open a block where it starts a line.
//!
//! ~keep Where a line starts is read from the page, not from the output buffer: an inline element
//! ~keep can split a marker from the space that makes it one, or write into a buffer of its own.

use std::borrow::Cow;

use super::block::{block_opener_offset, fresh_block_opener_offset};
use super::djot::without_containers;
use super::element_output::{ObjectOutput, is_silent, object_output, writes_blocks, writes_nothing};
use crate::converter::text_node::TextSite;
use crate::dom::{Node, NodeHandle};
use crate::options::OutputFormat;

/// The longest text before or after a piece that can still decide whether a marker opens a block.
const CONTEXT_BYTES: usize = 64;

/// The most nodes read on either side of a text, so that many empty elements stay linear.
pub(super) const CONTEXT_NODES: usize = 256;
const MARK_RUN_SIBLINGS: usize = 8;

/// The most bytes of output read back to find where the current line starts. A line with no start
/// this near holds text already, and reading further would make long lines quadratic.
const LINE_PREFIX_BYTES: usize = 256;

/// The white space that can stand before a marker inside an inline element: the element's handler
/// moves or drops the Unicode spaces at its edges, which then no longer hold the marker back.
const fn is_loose_space(c: char) -> bool {
    matches!(c, ' ' | '\t') || (!c.is_ascii() && c.is_whitespace())
}

/// Where the line that ends at `output[..at]` starts, if that is near enough to matter.
fn near_line_start(output: &str, at: usize) -> Option<usize> {
    let mut floor = at.saturating_sub(LINE_PREFIX_BYTES);
    while !output.is_char_boundary(floor) {
        floor -= 1;
    }
    output[floor..at]
        .rfind('\n')
        .map(|newline| floor + newline + 1)
        .or_else(|| (floor == 0).then_some(0))
}

/// What a line is to the text above it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LineStart {
    /// The line starts a block.
    Block,
    /// The line continues a paragraph: a `<br>` or text of the same node stands above it.
    Continuation,
    /// The page does not tell, so both kinds of marker are escaped.
    Either,
}

/// What stands before the first line of a piece of text on the line that the reader sees.
struct LineLead {
    before: String,
    start: LineStart,
    /// Whether the text is inside marks such as emphasis, which stand before it on the line.
    marked: bool,
    /// Whether the text is inside an inline element.
    inline: bool,
    /// Whether the page is to be read a second time: an element that writes nothing stands within
    /// what was read, or the node budget ran out.
    recheck: bool,
}

impl LineLead {
    const fn block_start() -> Self {
        Self {
            before: String::new(),
            start: LineStart::Block,
            marked: false,
            inline: false,
            recheck: false,
        }
    }
}

/// Byte offsets in `rest`, a Djot line without its indent, to escape so that it starts no block.
///
/// ~keep A Djot block cannot interrupt a paragraph, so on a continuation line only the fence that
/// ~keep closes a div matters.
fn djot_openers(rest: &str, fresh: bool) -> Vec<usize> {
    if rest.starts_with(":::") {
        return vec![0];
    }
    if !fresh {
        return Vec::new();
    }
    let bytes = rest.as_bytes();
    let ends_word = |at: usize| matches!(bytes.get(at), None | Some(b' ' | b'\t' | b'\r' | b'\n'));
    let Some(&first) = bytes.first() else {
        return Vec::new();
    };
    let opens_at = match first {
        b'#' => ends_word(rest.len() - rest.trim_start_matches('#').len()).then_some(0),
        b'>' | b'+' | b'^' | b':' => ends_word(1).then_some(0),
        b'|' => Some(0),
        b'-' | b'*' => {
            let markers = bytes.iter().filter(|&&byte| matches!(byte, b'-' | b'*')).count();
            if markers >= 3 && bytes.iter().all(|byte| matches!(byte, b'-' | b'*' | b' ' | b'\t')) {
                // ~keep One escape breaks a spaced rule; in a run it would leave the rest of
                // ~keep the run to smart punctuation.
                let spaced = rest.trim_end().contains([' ', '\t']);
                return (0..bytes.len())
                    .filter(|&at| matches!(bytes[at], b'-' | b'*'))
                    .take(if spaced { 1 } else { bytes.len() })
                    .collect();
            }
            ends_word(1).then_some(0)
        }
        b'(' => {
            let end = 1 + enumerator_len(&rest[1..]);
            (end > 1 && bytes.get(end) == Some(&b')') && ends_word(end + 1)).then_some(0)
        }
        _ => {
            let end = enumerator_len(rest);
            (end > 0 && matches!(bytes.get(end), Some(b'.' | b')')) && ends_word(end + 1)).then_some(end)
        }
    };
    opens_at.into_iter().collect()
}

/// Byte length of the Djot list number that starts `text`: digits, a roman numeral or one letter.
fn enumerator_len(text: &str) -> usize {
    let run = |accepts: fn(u8) -> bool| text.bytes().take_while(|&byte| accepts(byte)).count();
    let digits = run(|byte| byte.is_ascii_digit());
    if digits > 0 {
        return digits;
    }
    let lower = run(|byte| matches!(byte, b'i' | b'v' | b'x' | b'l' | b'c' | b'd' | b'm'));
    let upper = run(|byte| matches!(byte, b'I' | b'V' | b'X' | b'L' | b'C' | b'D' | b'M'));
    match lower.max(upper) {
        0 => usize::from(text.starts_with(|c: char| c.is_ascii_alphabetic())),
        roman => roman,
    }
}

/// Whether `rest` is the delimiter row that makes the line above it a table header.
fn is_table_delimiter_row(rest: &str) -> bool {
    rest.contains('-')
        && rest.contains(['|', ':'])
        && rest
            .bytes()
            .all(|byte| matches!(byte, b'|' | b'-' | b':' | b' ' | b'\t'))
}

/// ~keep The wrapper gives a line that looks like a block a place of its own, which turns a
/// ~keep continuation line into the start of a block: in wrapped output `wrapped` is set.
fn openers(rest: &str, format: OutputFormat, start: LineStart, wrapped: bool) -> Vec<usize> {
    match format {
        OutputFormat::Djot => {
            let offsets = djot_openers(rest, start != LineStart::Continuation || wrapped);
            // ~keep The wrapper can leave a run of dashes beside a `*` delimiter alone on a
            // ~keep line, and `*--` is a thematic break.
            let dashes = rest.len() - rest.trim_start_matches('-').len();
            if wrapped && offsets.is_empty() && dashes > 1 && rest[dashes..].starts_with([' ', '\t']) {
                (0..dashes).collect()
            } else {
                offsets
            }
        }
        OutputFormat::Markdown => {
            let interrupting = || {
                block_opener_offset(rest)
                    .or_else(|| ((wrapped && rest.starts_with('|')) || is_table_delimiter_row(rest)).then_some(0))
            };
            let offset = match start {
                LineStart::Block => fresh_block_opener_offset(rest),
                LineStart::Continuation => interrupting(),
                LineStart::Either => fresh_block_opener_offset(rest).or_else(interrupting),
            };
            offset.into_iter().collect()
        }
        OutputFormat::Plain => Vec::new(),
    }
}

/// Escape the openers of the lines of `buffer[from..]`. `lead` is what stands before the first
/// line, `None` when that line starts earlier with other content; `after` follows the last line.
fn escape_lines(
    buffer: &mut String,
    from: usize,
    lead: Option<&LineLead>,
    after: &str,
    format: OutputFormat,
    wrapped: bool,
) {
    let mut positions = Vec::new();
    let mut offset = from;
    let mut previous_blank = false;
    for (index, raw) in buffer[from..].split_inclusive('\n').enumerate() {
        let line = raw.trim_end_matches(['\n', '\r']);
        let following = if previous_blank {
            LineStart::Block
        } else {
            LineStart::Continuation
        };
        let (before, start, marked) = match (index, lead) {
            (0, Some(lead)) => (lead.before.as_str(), lead.start, lead.marked),
            (0, None) => ("", LineStart::Continuation, false),
            _ => ("", following, false),
        };
        let inline = index == 0 && lead.is_some_and(|lead| lead.inline);
        if index > 0 || lead.is_some() {
            let tail = if raw.ends_with('\n') { "" } else { after };
            let whole = if before.is_empty() && tail.is_empty() {
                Cow::Borrowed(line)
            } else {
                Cow::Owned(format!("{before}{line}{tail}"))
            };
            let rest = whole.trim_start_matches(|c| matches!(c, ' ' | '\t') || (inline && is_loose_space(c)));
            let indent = whole.len() - rest.len();
            // ~keep A fence that the text before began is broken in the part that this text adds.
            let open = before.len().saturating_sub(indent);
            if format == OutputFormat::Djot
                && (1..3).contains(&open)
                && line.starts_with(':')
                && rest.starts_with(":::")
            {
                positions.push(offset);
            }
            // ~keep Inside marks only a `#` can reach the start of the line: the wrapper writes
            // ~keep its delimiters after what it reads as a heading marker.
            if !marked || rest.starts_with('#') {
                positions.extend(
                    openers(rest, format, start, wrapped)
                        .into_iter()
                        .map(|at| indent + at)
                        .filter(|&at| at >= before.len() && at < before.len() + line.len())
                        .map(|at| offset + at - before.len()),
                );
            }
        }
        previous_blank = line.trim().is_empty();
        offset += raw.len();
    }
    super::insert_backslashes(buffer, &positions);
}

/// Whether `text` is `marks` and white space, which marks written around or beside it complete to
/// a thematic break: `*-*` in Djot, `*****` in Markdown.
fn is_mark_run(text: &str, marks: &[char]) -> bool {
    text.contains(marks)
        && text
            .chars()
            .all(|c| marks.contains(&c) || matches!(c, '\r' | '\n' | '\x0b' | '\x0c') || is_loose_space(c))
}

fn escape_marks(buffer: &mut String, from: usize, marks: &[char]) {
    let positions: Vec<usize> = buffer[from..].match_indices(marks).map(|(at, _)| from + at).collect();
    super::insert_backslashes(buffer, &positions);
}

/// Whether nothing but container markers stands on the last line of `output`.
fn is_line_empty(output: &str) -> bool {
    near_line_start(output, output.len()).is_some_and(|start| without_containers(&output[start..]).trim().is_empty())
}

/// Whether `name` is a container that writes no marks around or beside its content.
fn is_plain_container(name: &str) -> bool {
    matches!(
        name,
        "article" | "blockquote" | "body" | "div" | "html" | "li" | "ol" | "p" | "section" | "ul"
    )
}

/// Whether the siblings of `id` hold no element that can write anything, and no text of marks.
/// Wide parents are not read.
fn has_no_element_beside(id: u32, site: TextSite<'_>) -> bool {
    family(id, site).is_some_and(|(_, siblings, at)| {
        siblings.len() <= MARK_RUN_SIBLINGS
            && siblings.iter().enumerate().all(|(index, handle)| {
                index == at
                    || match piece(handle, site) {
                        // ~keep A comment can stand between two runs of marks.
                        Piece::Text(text) => !is_mark_run(&text, &['-', '*', '_']),
                        Piece::Break | Piece::Nothing | Piece::Removed => true,
                        _ => false,
                    }
            })
    })
}

/// Whether nothing on the page can write marks beside the text of `site`: no element stands beside
/// it, and every element around it is a plain container.
fn stands_alone(site: TextSite<'_>) -> bool {
    let id = site.node_handle.get_inner();
    let mut ancestors = std::iter::successors(site.dom_ctx.parent_of(id), |&id| site.dom_ctx.parent_of(id));
    // ~keep An element beside the text can write marks, or be a block that writes nothing, which
    // ~keep joins the text on its far side to this one. So can a second `body` or `html`.
    has_no_element_beside(id, site)
        && ancestors.by_ref().take(CONTEXT_NODES).all(|id| {
            site.dom_ctx.tag_info(id, site.parser).is_some_and(|info| {
                let name = info.name.as_str();
                is_plain_container(name) && (!matches!(name, "body" | "html") || has_no_element_beside(id, site))
            })
        })
        && ancestors.next().is_none()
}

/// Whether text of the page other than `marks` follows the text of `site` before the line ends.
fn is_followed_by_text(site: TextSite<'_>, marks: &[char]) -> bool {
    let mut nodes = 0usize;
    let mut id = site.node_handle.get_inner();
    while let Some((parent, siblings, at)) = family(id, site) {
        let mut stack = vec![siblings[at + 1..].iter()];
        while let Some(following) = stack.last_mut() {
            let Some(handle) = following.next() else {
                stack.pop();
                continue;
            };
            nodes += 1;
            if nodes > CONTEXT_NODES {
                return false;
            }
            match piece(handle, site) {
                Piece::Text(text) => {
                    let line = text.split('\n').next().unwrap_or_default();
                    if line.chars().any(|c| !marks.contains(&c) && !c.is_whitespace()) {
                        return true;
                    }
                    if line.len() < text.len() {
                        return false;
                    }
                }
                Piece::Break | Piece::BlockEdge | Piece::Media => return false,
                Piece::Marked(children) | Piece::Transparent(children) => stack.push(children.iter()),
                Piece::Object | Piece::Nothing | Piece::Removed => {}
            }
        }
        let Some(parent) = parent.filter(|&parent| {
            site.dom_ctx
                .tag_info(parent, site.parser)
                .is_some_and(|info| !is_block_edge(&info.name))
        }) else {
            break;
        };
        id = parent;
    }
    false
}

/// Escape every mark of a run that may stand on a line with nothing but marks that the converter
/// writes, and return whether it did.
///
/// What an element writes after the text is not known here, so only text that [`stands_alone`] or
/// that the page follows with other text is left to the openers.
fn escape_mark_run(output: &mut String, from: usize, site: TextSite<'_>) -> bool {
    let symbol = [site.options.strong_em_symbol];
    let marks: &[char] = match site.options.output_format {
        OutputFormat::Djot => &['-', '*'],
        OutputFormat::Markdown => &symbol,
        OutputFormat::Plain => return false,
    };
    if !is_mark_run(&output[from..], marks) {
        return false;
    }
    let lead = line_lead(output, from, site);
    let parent = site.dom_ctx.parent_tag_name(site.node_handle.get_inner(), site.parser);
    // ~keep Text of the page before this one on the line keeps the line from being a thematic
    // ~keep break: if it is marks too, it was the first run of the line and was escaped. Wrapping
    // ~keep can move what an inline element writes to a line of its own. `None` is such text.
    // ~keep A source line end can be written as a space, which leaves the text on the line of
    // ~keep what is already written.
    let written = near_line_start(output, from).map_or("", |start| without_containers(&output[start..from]));
    let joins_text = written.chars().any(|c| !marks.contains(&c) && !c.is_whitespace());
    let follows_text = lead
        .as_ref()
        .is_none_or(|lead| !lead.before.trim().is_empty() || (lead.start != LineStart::Block && joins_text));
    if follows_text && (!site.options.wrap || parent.is_none_or(is_plain_container)) {
        return false;
    }
    let marker_beside = site.ctx.in_list_item
        && openers(
            output[from..].trim(),
            site.options.output_format,
            LineStart::Block,
            false,
        )
        .is_empty();
    // ~keep Wrapping can move the text that follows to a line of its own.
    if !marker_beside && (stands_alone(site) || (!site.options.wrap && is_followed_by_text(site, marks))) {
        return false;
    }
    escape_marks(output, from, marks);
    true
}

/// Escape the annotation that a ruby wrote at `output[start..]` where it stands at the start of
/// a line: `(a)` is a list marker in Djot. Code is read as it is written.
pub fn escape_annotation_start(
    output: &mut String,
    start: usize,
    format: OutputFormat,
    ctx: &crate::converter::Context,
) {
    let is_annotation = output.get(start..).is_some_and(|written| written.starts_with('('));
    if ctx.in_code || ctx.in_code_block || !is_annotation || !is_line_empty(&output[..start]) {
        return;
    }
    // ~keep The lines after the first are what an `rtc` rendered, such as a list or code.
    let end = output[start..]
        .find('\n')
        .map_or(output.len(), |newline| start + newline);
    let rest = output.split_off(end);
    let annotation = output.split_off(start);
    output.push_str(&escape_written_text(annotation, format));
    output.push_str(&rest);
}

/// Escape the `.` or `)` that a formula wrote at `output[start..]` where the line before it is a
/// Djot list number, which it would complete.
pub fn escape_enumerator_close(output: &mut String, start: usize, format: OutputFormat) {
    if format != OutputFormat::Djot || !output[start..].starts_with(['.', ')']) {
        return;
    }
    let number = near_line_start(output, start).map_or("", |line| without_containers(&output[line..start]));
    let digits = number.strip_prefix('(').unwrap_or(number);
    if !digits.is_empty() && enumerator_len(digits) == digits.len() {
        output.insert(start, '\\');
    }
}

/// `text`, written where no text node is, with every line kept from opening a block.
pub fn escape_written_text(mut text: String, format: OutputFormat) -> String {
    let marks: &[char] = match format {
        OutputFormat::Djot => &['-', '*'],
        OutputFormat::Markdown => &['*', '_'],
        OutputFormat::Plain => &[],
    };
    if is_mark_run(&text, marks) {
        escape_marks(&mut text, 0, marks);
        return text;
    }
    escape_lines(&mut text, 0, Some(&LineLead::block_start()), "", format, false);
    text
}

/// Escape the openers in running text that `site` has just written at `output[from..]`.
pub fn escape_running_line_starts(output: &mut String, from: usize, site: TextSite<'_>) {
    let format = site.options.output_format;
    if escape_mark_run(output, from, site) {
        return;
    }
    // ~keep A wrapped line can start at any word, and a `:::` line closes a div.
    if site.options.wrap && format == OutputFormat::Djot {
        let fences: Vec<usize> = output[from..]
            .match_indices(":::")
            .map(|(at, _)| from + at)
            .filter(|&at| output[..at].ends_with([' ', '\t']))
            .collect();
        super::insert_backslashes(output, &fences);
    }
    let text = &output[from..];
    let lead = if may_hold_marker(text) {
        line_lead(output, from, site)
    } else if text.contains('\n') {
        None
    } else {
        return;
    };
    // ~keep Read before the filter: a reading that the output overrules still asks for the second.
    let recheck = lead.as_ref().is_some_and(|lead| lead.recheck);
    // ~keep A source line end that the page does not settle can be written as a space. The
    // ~keep output then holds more on the line than the page puts before the text.
    let lead = lead.filter(|lead| {
        site.options.wrap || lead.start != LineStart::Either || is_at_line_start(output, from, &lead.before)
    });
    let after = if text.ends_with('\n') {
        String::new()
    } else {
        look_ahead(site)
    };
    escape_lines(output, from, lead.as_ref(), &after, format, site.options.wrap);
    // ~keep The white space before an element that writes nothing can be lost with it: the walk
    // ~keep trims it, or a handler takes a stripped `<br>` for a break. Both readings are escaped,
    // ~keep the page as written and the page with the two sides of the element joined.
    if recheck && let Some(joined) = look_behind(site, written_before(output, from), true) {
        escape_lines(output, from, Some(&joined), &after, format, site.options.wrap);
    }
}

/// Whether `output[..from]` holds nothing on its line but container markers and `before`.
fn is_at_line_start(output: &str, from: usize, before: &str) -> bool {
    near_line_start(output, from).is_some_and(|start| {
        before
            .trim_end()
            .ends_with(without_containers(&output[start..from]).trim())
    })
}

/// Whether the first line of `text` can be a block marker or a part of one.
fn may_hold_marker(text: &str) -> bool {
    let line = text.split('\n').next().unwrap_or_default();
    let rest = line.trim_start_matches(is_loose_space).trim_end();
    let Some(first) = rest.chars().next() else {
        return false;
    };
    if "#>-+*_=:|^(.)".contains(first) {
        return true;
    }
    let number = rest.trim_start_matches(|c: char| c.is_ascii_alphanumeric());
    number.len() < rest.len() && (number.starts_with(['.', ')']) || number.is_empty() && rest.len() <= 16)
}

/// What `output` holds on the line of `output[from..]` before it, without container markers.
fn written_before(output: &str, from: usize) -> &str {
    near_line_start(output, from).map_or("", |start| without_containers(&output[start..from]))
}

fn line_lead(output: &String, from: usize, site: TextSite<'_>) -> Option<LineLead> {
    look_behind(site, written_before(output, from), false).or_else(|| {
        // ~keep Content that the page holds but the output does not, such as an excluded
        // ~keep element, leaves the text at the start of its line all the same.
        let before = &output[..from];
        let line_start = near_line_start(output, from)?;
        let in_block = std::ptr::from_ref(output) as usize == site.ctx.block_output_ptr;
        (in_block && without_containers(&before[line_start..]).is_empty()).then(|| {
            let above = before[..line_start].lines().next_back();
            LineLead {
                start: if above.is_none_or(|line| line.trim().is_empty()) {
                    LineStart::Block
                } else {
                    LineStart::Continuation
                },
                ..LineLead::block_start()
            }
        })
    })
}

/// What a node is to the line that the text beside it stands on.
enum Piece<'a> {
    Text(Cow<'a, str>),
    Break,
    BlockEdge,
    /// An inline object, such as an image. Some, such as a hidden input, write nothing.
    Object,
    /// An element that writes a block of its own where it writes anything.
    Media,
    /// An element that writes marks around its content.
    Marked(&'a [NodeHandle]),
    /// An element that writes only its content.
    Transparent(&'a [NodeHandle]),
    Nothing,
    /// An element that the walk skips or strips with nothing in its place.
    Removed,
}

fn is_block_edge(name: &str) -> bool {
    super::is_block_level_name(name, false)
        || matches!(
            name,
            "body" | "html" | "caption" | "colgroup" | "tbody" | "td" | "th" | "thead" | "tr"
        )
}

fn is_emphasis(name: &str) -> bool {
    matches!(
        name,
        "b" | "del" | "dfn" | "em" | "i" | "s" | "strike" | "strong" | "var"
    )
}

fn writes_marks(name: &str, tag: &crate::dom::HTMLTag<'_>) -> bool {
    is_emphasis(name)
        || matches!(name, "code" | "kbd" | "q" | "samp")
        || (name == "a" && tag.attributes().get("href").is_some())
}

fn piece<'a>(handle: &'a NodeHandle, site: TextSite<'a>) -> Piece<'a> {
    match handle.get(site.parser) {
        Some(Node::Raw(raw)) => Piece::Text(match raw.as_utf8_str() {
            Cow::Borrowed(text) => crate::text::decode_html_entities_cow(text),
            Cow::Owned(text) => Cow::Owned(crate::text::decode_html_entities_cow(&text).into_owned()),
        }),
        Some(Node::Tag(tag)) => {
            let id = handle.get_inner();
            let Some(info) = site.dom_ctx.tag_info(id, site.parser) else {
                return Piece::Nothing;
            };
            let name = info.name.as_str();
            let children = site
                .dom_ctx
                .children_of(id, site.parser)
                .map_or(&[][..], |children| &children[..]);
            if is_silent(id, name, tag, site) || (name == "br" && site.ctx.strip_tags.contains(name)) {
                Piece::Removed
            } else if name == "br" {
                Piece::Break
            } else if is_block_edge(name) {
                Piece::BlockEdge
            } else if (writes_blocks(name) || name == "math") && !site.ctx.strip_tags.contains(name) {
                // ~keep A formula is written as text that no text node holds, as media is.
                // ~keep An empty one writes nothing, so what stands on both sides of it is joined.
                if writes_nothing(handle, name, tag, children, site) {
                    Piece::Nothing
                } else {
                    Piece::Media
                }
            } else if matches!(name, "datalist" | "option" | "rb" | "rp" | "ruby" | "select")
                && !site.ctx.strip_tags.contains(name)
                && writes_nothing(handle, name, tag, children, site)
            {
                // ~keep These drop the white space that they hold.
                Piece::Nothing
            } else if let Some(output) = object_output(handle, name, tag, site) {
                match output {
                    ObjectOutput::Nothing => Piece::Nothing,
                    ObjectOutput::Space(text) => Piece::Text(Cow::Owned(text)),
                    ObjectOutput::Something => Piece::Object,
                    ObjectOutput::Unknown => Piece::Media,
                }
            } else if writes_marks(name, tag) && !site.ctx.strip_tags.contains(name) {
                Piece::Marked(children)
            } else {
                Piece::Transparent(children)
            }
        }
        _ => Piece::Nothing,
    }
}

/// The parent of `id`, and the siblings of `id` with its place among them.
fn family(id: u32, site: TextSite<'_>) -> Option<(Option<u32>, &[NodeHandle], usize)> {
    let parent = site.dom_ctx.parent_of(id);
    let siblings: &[NodeHandle] = match parent {
        Some(parent) => &site.dom_ctx.children_of(parent, site.parser)?[..],
        None => &site.dom_ctx.root_children[..],
    };
    let at = site
        .dom_ctx
        .sibling_index(id)
        .or_else(|| siblings.iter().position(|handle| handle.get_inner() == id))?;
    Some((parent, siblings, at))
}

/// The state of the walk back from a text to the start of its line.
#[derive(Default)]
struct Behind<'a> {
    pieces: Vec<Cow<'a, str>>,
    bytes: usize,
    /// A line end of the source does.
    newline: bool,
    /// The text node that holds that line end holds text above it.
    text_above: bool,
    /// The `<br>` elements between the text and what is read.
    breaks: usize,
    /// The source line ends between the text and the nearest content above it.
    line_ends: usize,
    /// Whether that content has been read.
    content_above: bool,
    nodes: usize,
    /// Whether a removed element has been read.
    removed: bool,
    /// Whether the next text read stands before a removed element.
    gap: bool,
    /// Whether the white space before a removed element is read as lost.
    joined: bool,
}

impl<'a> Behind<'a> {
    const fn is_broken(&self) -> bool {
        self.breaks > 0 || self.newline
    }

    /// What stands before the text when text stands above it, if it is on a line of its own.
    fn lead_below_text(&self, marked: bool, inline: bool) -> Option<LineLead> {
        // ~keep A blank line of the source can be written as one, which ends the paragraph.
        let blank_between = self.line_ends > 1 || self.breaks > 1;
        let start = if !blank_between && (self.breaks > 0 || self.text_above) {
            LineStart::Continuation
        } else {
            LineStart::Either
        };
        self.is_broken().then(|| self.lead(start, marked, inline))
    }

    fn lead(&self, start: LineStart, marked: bool, inline: bool) -> LineLead {
        LineLead {
            before: self.pieces.iter().rev().map(AsRef::as_ref).collect(),
            start,
            marked,
            inline,
            recheck: self.removed,
        }
    }

    /// What stands before the text when the node budget ran out. The second reading takes it from
    /// `written`, since the page was not read to the start of the line.
    fn lead_past_budget(&self, written: &str, start: LineStart, marked: bool, inline: bool) -> LineLead {
        let mut lead = self.lead(start, marked, inline);
        lead.recheck = true;
        if self.joined && !written.trim().is_empty() {
            lead.start = LineStart::Either;
            lead.before = written.to_string();
        }
        lead
    }

    /// Read `text`, and return `false` once nothing further back can matter.
    fn text(&mut self, mut text: Cow<'a, str>) -> bool {
        if self.joined && self.gap {
            let end = text.trim_end_matches([' ', '\t', '\r', '\n']).len();
            if end == 0 {
                return true;
            }
            self.gap = false;
            match &mut text {
                Cow::Borrowed(borrowed) => *borrowed = &borrowed[..end],
                Cow::Owned(owned) => owned.truncate(end),
            }
        }
        if !self.content_above {
            let end = text.trim_end().len();
            self.line_ends += text[end..].matches('\n').count();
            self.content_above = end > 0;
        }
        if self.is_broken() {
            return text.trim().is_empty();
        }
        let kept = match text.rfind('\n') {
            Some(at) => {
                self.newline = true;
                if !text[..at].trim().is_empty() {
                    self.text_above = true;
                    self.pieces.push(Cow::Owned(text[at + 1..].to_string()));
                    return false;
                }
                Cow::Owned(text[at + 1..].to_string())
            }
            None => text,
        };
        // ~keep Indentation of any length says no more than one space, and takes no budget.
        if kept.trim().is_empty() {
            if !kept.is_empty() {
                self.pieces.push(Cow::Borrowed(" "));
            }
            return true;
        }
        self.bytes += kept.len();
        self.pieces.push(kept);
        self.bytes <= CONTEXT_BYTES
    }

    /// Read the sibling `handle` and all it holds, last node first.
    fn sibling(&mut self, handle: &'a NodeHandle, site: TextSite<'a>) -> Result<(), Stop> {
        // ~keep Iterators, not the nodes themselves: a wide element is read only as far as needed.
        let mut stack = vec![(std::slice::from_ref(handle).iter(), false)];
        while let Some((nodes, marked)) = stack.last_mut() {
            let marked = *marked;
            let Some(handle) = nodes.next_back() else {
                stack.pop();
                continue;
            };
            self.nodes += 1;
            if self.nodes > CONTEXT_NODES {
                return Err(Stop::Budget);
            }
            match piece(handle, site) {
                Piece::Text(text) if marked && !text.trim().is_empty() => return Err(Stop::Content),
                Piece::Text(text) => {
                    if !self.text(text) {
                        return Err(Stop::Content);
                    }
                }
                Piece::Break => self.breaks += 1,
                // ~keep An element of a block that writes no block of its own, such as an empty
                // ~keep `nav`, leaves the line open, so the output decides here too.
                Piece::BlockEdge | Piece::Media => return Err(Stop::Media),
                Piece::Object => return Err(Stop::Object),
                Piece::Marked(children) => stack.push((children.iter(), true)),
                Piece::Transparent(children) => stack.push((children.iter(), marked)),
                Piece::Nothing => {}
                Piece::Removed => {
                    self.removed = true;
                    self.gap = true;
                }
            }
        }
        Ok(())
    }
}

/// Why the walk back ends.
enum Stop {
    Budget,
    Content,
    Object,
    Media,
}

/// What stands before the text of `site` on its line, or `None` when marks or a long run of
/// text stand there.
fn look_behind(site: TextSite<'_>, written: &str, joined: bool) -> Option<LineLead> {
    let mut behind = Behind {
        joined,
        ..Behind::default()
    };
    let mut marked = false;
    let mut inline = false;
    let mut id = site.node_handle.get_inner();
    loop {
        let (parent, siblings, at) = family(id, site)?;
        for handle in siblings[..at].iter().rev() {
            match behind.sibling(handle, site) {
                Ok(()) => {}
                Err(Stop::Budget) => {
                    return Some(behind.lead_past_budget(written, LineStart::Block, marked, inline));
                }
                Err(Stop::Content) => return behind.lead_below_text(marked, inline),
                Err(Stop::Object) => {
                    return behind
                        .is_broken()
                        .then(|| behind.lead(LineStart::Either, marked, inline));
                }
                Err(Stop::Media) => {
                    // ~keep Only the output tells whether the element ended its line.
                    let mut lead = behind.lead(LineStart::Either, marked, inline);
                    if !written.trim().is_empty() {
                        lead.before = written.to_string();
                    }
                    return Some(lead);
                }
            }
        }
        let Some(parent) = parent else {
            return Some(behind.lead(LineStart::Block, marked, inline));
        };
        let Some(info) = site.dom_ctx.tag_info(parent, site.parser) else {
            return Some(behind.lead(LineStart::Block, marked, inline));
        };
        let name = info.name.as_str();
        if is_block_edge(name) {
            return Some(behind.lead(LineStart::Block, marked, inline));
        }
        inline = true;
        // ~keep Ancestors count against the same budget, so deep nesting stays linear.
        behind.nodes += 1;
        if behind.nodes > CONTEXT_NODES {
            return Some(behind.lead_past_budget(written, LineStart::Either, marked, inline));
        }
        if !site.ctx.strip_tags.contains(name) {
            if is_emphasis(name) {
                // ~keep The opening mark protects only the line that it stands on.
                marked |= !behind.is_broken();
            } else if let Some(Node::Tag(tag)) = NodeHandle::new(parent).get(site.parser)
                && writes_marks(name, tag)
            {
                return behind.lead_below_text(marked, inline);
            }
        }
        id = parent;
    }
}

/// The text that follows the text of `site` on its line, with `x` for marks or an object.
fn look_ahead(site: TextSite<'_>) -> String {
    let mut after = String::new();
    let mut nodes = 0usize;
    let mut id = site.node_handle.get_inner();
    while let Some((parent, siblings, at)) = family(id, site) {
        // ~keep Lazy for the same reason: every text of a long run of siblings looks ahead.
        let mut stack = vec![(siblings[at + 1..].iter(), false)];
        while let Some((following, marked)) = stack.last_mut() {
            let marked = *marked;
            let Some(handle) = following.next() else {
                stack.pop();
                continue;
            };
            nodes += 1;
            if nodes > CONTEXT_NODES || after.len() > CONTEXT_BYTES {
                return after;
            }
            match piece(handle, site) {
                Piece::Text(text) if marked && !text.trim().is_empty() => {
                    after.push('x');
                    return after;
                }
                Piece::Text(text) => {
                    let line = text.split('\n').next().unwrap_or_default();
                    after.push_str(line);
                    if line.len() < text.len() {
                        return after;
                    }
                }
                // ~keep A visitor may write nothing for media, so the line is read on.
                Piece::Media => {
                    #[cfg(feature = "visitor")]
                    if site.ctx.visitor.is_some() {
                        continue;
                    }
                    return after;
                }
                Piece::Break | Piece::BlockEdge => return after,
                Piece::Object => {
                    after.push('x');
                    return after;
                }
                Piece::Marked(children) => stack.push((children.iter(), true)),
                Piece::Transparent(children) => stack.push((children.iter(), marked)),
                Piece::Nothing | Piece::Removed => {}
            }
        }
        let Some(parent) = parent else {
            break;
        };
        let Some(info) = site.dom_ctx.tag_info(parent, site.parser) else {
            break;
        };
        let name = info.name.as_str();
        if is_block_edge(name) {
            break;
        }
        nodes += 1;
        if nodes > CONTEXT_NODES {
            break;
        }
        let marks = matches!(NodeHandle::new(parent).get(site.parser), Some(Node::Tag(tag)) if writes_marks(name, tag));
        if marks && !site.ctx.strip_tags.contains(name) {
            after.push('x');
            break;
        }
        id = parent;
    }
    after
}

/// Whether the fast route must give the page up: the text it wrote at `output[from..]` can open
/// a block, and only the full route reads enough of the page to decide.
pub fn may_open_block(output: &str, from: usize, format: OutputFormat, inside_inline: bool) -> bool {
    // ~keep Only the full route knows whether other marks stand beside these.
    let marks: &[char] = if format == OutputFormat::Djot {
        &['-', '*']
    } else {
        &['*']
    };
    if is_mark_run(&output[from..], marks) {
        return true;
    }
    let near = near_line_start(output, from);
    let line_start = near.unwrap_or_default();
    // ~keep A line that starts further back holds text, so its first piece opens nothing.
    let before = near.map_or("x", |start| without_containers(&output[start..from]));
    // ~keep A wrapper writes its marks after a `#` marker, so the marker starts the line.
    if inside_inline && output[from..].trim_start().starts_with('#') {
        return true;
    }
    // ~keep A line after a hard break continues its paragraph; any other line may start a block.
    let mut after_break = output[..line_start].ends_with("  \n") || output[..line_start].ends_with("\\\n");
    output[from..].split('\n').enumerate().any(|(index, line)| {
        let states: &[LineStart] = if after_break {
            &[LineStart::Continuation]
        } else {
            &[LineStart::Block, LineStart::Continuation]
        };
        after_break = line.ends_with("  ") || line.ends_with('\\');
        let could_open = |rest: &str| {
            states
                .iter()
                .any(|&start| !openers(rest, format, start, false).is_empty())
        };
        let whole = if index == 0 {
            Cow::Owned(format!("{before}{line}"))
        } else {
            Cow::Borrowed(line)
        };
        let rest = whole.trim_start_matches([' ', '\t']);
        // ~keep An inline element's handler can drop a Unicode space that starts its text. Only
        // ~keep the text is read past it: the marks before it would read as markers of their own.
        let text = line.trim_start_matches([' ', '\t']);
        let edge = text.trim_start_matches(is_loose_space);
        (inside_inline && edge.len() < text.len() && could_open(edge))
            || could_open(rest)
            || (!rest.is_empty() && could_open(&format!("{} ", rest.trim_end())))
    })
}
