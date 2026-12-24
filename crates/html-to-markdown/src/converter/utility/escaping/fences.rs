//! The code blocks that the converter writes, and the one pass that keeps each of them a block.
//!
//! ~keep A handler around a `<pre>` can write a mark, a tag or text on the line of its fence, take
//! ~keep the line break away or trim the indent. The block is then no block, and the code is read
//! ~keep as markup (GHSA-cj6q-7rch-8p8w). The writer marks every block it writes, and this pass
//! ~keep repairs those and no other text, so nothing on the page is taken for a block. A mark holds
//! ~keep a number that a page cannot know, and no mark is left in any result.

use std::borrow::Cow;
use std::cell::RefCell;
use std::hash::{BuildHasher, RandomState};

use super::djot::without_containers;
use crate::options::{CodeBlockStyle, ConversionOptions, OutputFormat};

const MIN_FENCE: usize = 3;
/// The white space that Markdown knows: a no-break space is text.
const WHITE_SPACE: [char; 4] = [' ', '\t', '\r', '\n'];
/// The indent that makes a line code.
const CODE_INDENT: usize = 4;
/// Noncharacters around a mark.
const OPEN: char = '\u{fdd0}';
const CLOSE: char = '\u{fdd1}';

/// The kinds of mark: after the run of a fence, and at the two ends of an indented block.
const FENCE: char = 'f';
const INDENT_START: char = 'i';
const INDENT_END: char = 'e';

/// What every mark of one conversion starts with.
#[derive(Debug, Clone)]
pub struct Marks(String);

/// `text` without the two characters that stand around a mark: no page may spell one.
pub fn strip_mark_characters(text: &str) -> Cow<'_, str> {
    if !text.contains([OPEN, CLOSE]) {
        return Cow::Borrowed(text);
    }
    Cow::Owned(text.replace([OPEN, CLOSE], ""))
}

impl Marks {
    /// `text` without the marks of this conversion.
    pub fn strip<'t>(&self, text: &'t str) -> Cow<'t, str> {
        if !text.contains(&self.0) {
            return Cow::Borrowed(text);
        }
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(at) = rest.find(&self.0) {
            out.push_str(&rest[..at]);
            let tail = &rest[at + self.0.len()..];
            rest = tail.find(CLOSE).map_or("", |end| &tail[end + CLOSE.len_utf8()..]);
        }
        out.push_str(rest);
        Cow::Owned(out)
    }

    /// Take the marks out of `text`.
    pub fn strip_in_place(&self, text: &mut String) {
        if let Cow::Owned(stripped) = self.strip(text) {
            *text = stripped;
        }
    }
}

/// The code blocks of one conversion.
#[derive(Debug)]
pub struct CodeBlocks {
    marks: Marks,
    /// The code of each indented block, for the fence that takes its place if it must.
    indented: RefCell<Vec<String>>,
}

impl CodeBlocks {
    /// The log for the page `html`.
    ///
    /// ~keep The keys of `RandomState` are random where the platform has randomness. The page is
    /// ~keep hashed as well, so that a page cannot hold its own number where the keys are fixed.
    pub fn new(html: &str) -> Self {
        let number = RandomState::new().hash_one(html);
        Self {
            marks: Marks(format!("{OPEN}{number:016x}")),
            indented: RefCell::new(Vec::new()),
        }
    }

    /// The mark that follows the run of an opening fence of `length`.
    pub fn fence_mark(&self, length: usize) -> String {
        format!("{}{FENCE}{length}{CLOSE}", self.marks.0)
    }

    /// The marks for the start and the end of the indented block of `code`.
    pub fn indented_marks(&self, code: &str) -> (String, String) {
        let mut indented = self.indented.borrow_mut();
        let id = indented.len();
        indented.push(code.to_owned());
        (
            format!("{}{INDENT_START}{id}{CLOSE}", self.marks.0),
            format!("{}{INDENT_END}{id}{CLOSE}", self.marks.0),
        )
    }

    /// The marks alone, for what outlives the walk or crosses threads.
    pub fn marks(&self) -> Marks {
        self.marks.clone()
    }

    /// `text` without the marks of this conversion.
    pub fn strip<'t>(&self, text: &'t str) -> Cow<'t, str> {
        self.marks.strip(text)
    }

    /// Whether `at` is inside the run of a fence of the converter, after its first mark. A run
    /// that starts there is no code span of its own.
    pub fn is_inside_fence(&self, text: &str, at: usize) -> bool {
        let Some(rest) = text.get(at..) else {
            return false;
        };
        let run = rest.len() - rest.trim_start_matches(['`', '~']).len();
        let after = &rest[run..];
        after.starts_with(&self.marks.0)
            && self
                .find(after)
                .is_some_and(|(_, _, kind, length)| kind == FENCE && length > run)
    }

    /// The first mark in `text`: its place, the length of the mark, its kind and its number.
    fn find(&self, text: &str) -> Option<(usize, usize, char, usize)> {
        let at = text.find(&self.marks.0)?;
        let tail = &text[at + self.marks.0.len()..];
        let end = tail.find(CLOSE)?;
        let mut body = tail[..end].chars();
        let kind = body.next()?;
        let id = body.as_str().parse().unwrap_or(0);
        Some((at, self.marks.0.len() + end + CLOSE.len_utf8(), kind, id))
    }

    /// Repair the blocks of `output` from the byte `from` on, and take the marks out.
    pub fn repair(&self, output: &mut String, from: usize, options: &ConversionOptions) {
        if !output[from..].contains(&self.marks.0) {
            return;
        }
        let tail = output.split_off(from);
        let mut repair = Repair {
            blocks: self,
            lines: tail.split_inclusive('\n').collect(),
            next: 0,
            out: std::mem::take(output),
            lists: Vec::new(),
            after_span: false,
            // ~keep Nested subscripts and superscripts written with `~` can spell a fence.
            stray_tildes: options.sub_symbol.contains('~') || options.sup_symbol.contains('~'),
            in_html: false,
            djot: options.output_format == OutputFormat::Djot,
            tildes: options.code_block_style == CodeBlockStyle::Tildes,
        };
        repair.run();
        *output = repair.out;
    }
}

struct Repair<'a> {
    blocks: &'a CodeBlocks,
    lines: Vec<&'a str>,
    /// The index of the line after the one that is read.
    next: usize,
    out: String,
    /// The open list items: the quote depth and the column of the content of each.
    lists: Vec<(usize, usize)>,
    /// Whether the line that is written holds a code span that was a fence, so that what follows
    /// does not start a line.
    after_span: bool,
    /// Whether a line of tildes that no code block wrote is escaped.
    stray_tildes: bool,
    /// Whether an HTML block is open, which only a blank line ends.
    in_html: bool,
    djot: bool,
    tildes: bool,
}

impl<'a> Repair<'a> {
    fn run(&mut self) {
        while let Some(line) = self.take_line() {
            self.after_span = false;
            let mut rest = Some(line);
            // ~keep What follows a closing fence on its line is read as a line of its own.
            while let Some(part) = rest.take() {
                rest = self.text(part);
            }
        }
    }

    fn take_line(&mut self) -> Option<&'a str> {
        let line = *self.lines.get(self.next)?;
        self.next += 1;
        Some(line)
    }

    /// The last line that is written, without its line feed.
    fn above(&self) -> &str {
        let text = self.out.strip_suffix('\n').unwrap_or(&self.out);
        text.rsplit('\n').next().unwrap_or("")
    }

    /// Whether nothing stands before a line with `depth` quote marks in the block that holds it.
    fn starts_block(&self, depth: usize) -> bool {
        is_blank(self.above()) || self.starts_quote(depth)
    }

    /// Whether a line with `depth` quote marks opens a quote, in which nothing stands before it.
    ///
    /// ~keep A line with fewer marks can continue the paragraph of a deeper quote lazily, so every
    /// ~keep line back to the last blank one must have fewer.
    fn starts_quote(&self, depth: usize) -> bool {
        for line in self.out.strip_suffix('\n').unwrap_or(&self.out).rsplit('\n') {
            if quotes(line) >= depth {
                return false;
            }
            if is_blank(line) {
                break;
            }
        }
        depth > 0
    }

    /// Read `part`, which starts a line of running text. Returns what is left to read.
    fn text(&mut self, part: &'a str) -> Option<&'a str> {
        let Some((at, length, kind, id)) = self.blocks.find(part) else {
            self.plain(part);
            return None;
        };
        match kind {
            FENCE => self.fence(part, at, length, id),
            INDENT_START => self.indented(part, at, length, id),
            _ => {
                self.plain(&self.blocks.strip(part));
                None
            }
        }
    }

    /// Write a line that holds no block, and record what it opens and closes.
    fn plain(&mut self, part: &str) {
        if self.after_span {
            self.out.push_str(part);
            self.after_span = !part.ends_with('\n');
            return;
        }
        self.line(part);
    }

    /// Write `part`, which starts a line, and record what the line opens and closes.
    fn line(&mut self, part: &str) {
        let text = part.strip_suffix('\n').unwrap_or(part);
        let quotes = quotes(text);
        let body = text.trim_start_matches([' ', '\t', '>']);
        if body.is_empty() {
            self.in_html = false;
            self.out.push_str(part);
            return;
        }
        let blank_above = is_blank(self.above());
        let indent = indent_at(text, quotes);
        let columns = item_columns(past_quotes(text));
        if blank_above || !columns.is_empty() {
            // ~keep An item holds a line that is indented to its column inside its own quote.
            self.lists
                .retain(|&(depth, open)| depth <= quotes && open <= indent_at(text, depth));
        }
        self.lists.extend(columns.into_iter().map(|column| (quotes, column)));
        let shown = without_containers(text);
        self.in_html |= shown.starts_with('<') && !(shown.starts_with("<!--") && shown.contains("-->"));
        // ~keep A run of tildes with a mark behind it is the writer's own fence.
        let run = shown.bytes().take_while(|&byte| byte == b'~').count();
        let is_stray = run >= MIN_FENCE && !shown[run..].starts_with(&self.blocks.marks.0);
        if self.stray_tildes && is_stray && !self.in_html && indent < CODE_INDENT {
            let start = text.len() - shown.len();
            self.out.push_str(&part[..start]);
            self.out.push('\\');
            self.out.push_str(&part[start..]);
        } else {
            self.out.push_str(part);
        }
    }

    /// Take the line that is written back, if it holds only the margin of a closing fence.
    fn take_margin(&mut self) -> String {
        if self.after_span || self.out.ends_with('\n') {
            return String::new();
        }
        let start = self.out.rfind('\n').map_or(0, |end| end + 1);
        if margin(&self.out[start..]) != &self.out[start..] {
            return String::new();
        }
        self.out.split_off(start)
    }

    /// Write `part` up to `end` as text that holds no fence, and return the rest of the line.
    fn text_up_to(&mut self, part: &'a str, end: usize) -> &'a str {
        let text = self.blocks.strip(&part[..end]).into_owned();
        if self.after_span {
            self.out.push_str(&text);
        } else {
            self.line(&text);
        }
        // ~keep A line feed here starts a new line.
        self.after_span = !text.ends_with('\n');
        &part[end..]
    }

    fn blank_line(&mut self, margin: &str) {
        self.out.push_str(margin.trim_end_matches([' ', '\t']));
        self.out.push('\n');
    }

    /// Write the fenced block whose opening run ends at `at`.
    ///
    /// ~keep `run` is the length that the writer gave the fence: a mark of the same character that
    /// ~keep an element wrote right before it is no part of it.
    fn fence(&mut self, part: &'a str, at: usize, length: usize, run: usize) -> Option<&'a str> {
        let marker = part[..at].bytes().last().filter(|&byte| byte == b'`' || byte == b'~');
        let whole =
            marker.is_some_and(|marker| part[..at].bytes().rev().take_while(|&byte| byte == marker).count() >= run);
        let after = &part[at + length..];
        let (Some(marker), true) = (marker, whole && run >= MIN_FENCE) else {
            return Some(self.text_up_to(part, at + length));
        };
        if let Some(end) = joined_end(after, marker, run) {
            return Some(self.text_up_to(part, at + length + end));
        }
        // ~keep After a closing fence the line that is written holds the indent and no more; it is
        // ~keep part of what stands before this fence.
        let written = self.take_margin();
        let before = written + &self.blocks.strip(&part[..at - run]);
        // ~keep The closing fence stands at the column of the block that holds the code.
        let column = self.lines[self.next..]
            .iter()
            .find(|line| find_run(line, marker, run).is_some())
            .map_or("", |line| margin(line))
            .to_owned();
        let start = self.open_line(&before, &column);
        let start = start.as_str();
        let quotes = quotes(start);
        if let Some((_, column)) = item_column(past_quotes(start)).map(|column| (quotes, column)) {
            self.lists.push((quotes, column));
        }
        self.out.push_str(start);
        self.out.push_str(&part[at - run..at]);
        self.out.push_str(&self.blocks.strip(after));
        self.code(marker, run, quotes)
    }

    /// Make room for the fence that follows `before`, whose closing fence stands at `column`.
    /// Returns what the line of the opening fence starts with.
    fn open_line(&mut self, before: &str, column: &str) -> String {
        // ~keep `: ` holds a block in Djot only, where it starts a definition.
        let shown = without_containers(before);
        let block = shown.is_empty() || (self.djot && (shown.trim_start_matches(": ").is_empty() || shown == ":"));
        // ~keep A list marker holds the code only when its closing fence stands in the item.
        let outside_item = before.len() > margin(before).len() && column_of(column) < column_of(before);
        // ~keep A quote mark that the code does not carry is text: a quote would end before the code.
        let outside_quote = quotes(before) > quotes(column);
        let split = self.after_span || !block || outside_item || outside_quote;
        if split {
            let text = before.trim_end_matches([' ', '\t']);
            self.plain(&format!("{text}\n"));
        }
        // ~keep Both fences of a block start at one column: an indent of the first alone can be
        // ~keep four spaces too many.
        let start = if split || margin(before) == before {
            column
        } else {
            before
        };
        let above = self.above();
        // ~keep A Djot fence does not interrupt a paragraph.
        let in_paragraph = self.djot && !is_blank(above) && !without_containers(above).starts_with("```");
        if self.in_html
            || (self.djot && (split || (in_paragraph && before == margin(before))))
            || continues_paragraph(above, start)
        {
            self.blank_line(column);
            self.in_html = false;
        }
        start.to_owned()
    }

    /// Copy the code of an open fence up to its end. Returns what stands after the closing fence.
    fn code(&mut self, marker: u8, run: usize, quote_depth: usize) -> Option<&'a str> {
        while let Some(line) = self.take_line() {
            // ~keep A line outside the quote that holds the fence ends it.
            if !line.trim().is_empty() && quotes(line) < quote_depth {
                self.next -= 1;
                return None;
            }
            // ~keep A fence is longer than every run in its content, so a run this long ends it.
            let Some((start, end)) = find_run(line, marker, run) else {
                self.out.push_str(&self.blocks.strip(line));
                continue;
            };
            let margin = margin(line);
            let before = self.blocks.strip(&line[..start]).into_owned();
            self.out.push_str(&before);
            if before.len() > margin.len() {
                self.out.push('\n');
                self.out.push_str(margin);
            }
            // ~keep A longer run is the fence with a tilde mark right behind it.
            let end = end.min(start + run);
            self.out.push_str(&line[start..end]);
            let after = &line[end..];
            // ~keep Only spaces and tabs can stand behind a closing fence.
            if after.trim_matches(WHITE_SPACE).is_empty() {
                self.out.push_str(after);
                return None;
            }
            self.out.push('\n');
            self.out.push_str(margin);
            return Some(after);
        }
        None
    }

    /// Write the indented block that starts at `at`, or a fence where it would not be code.
    fn indented(&mut self, part: &'a str, at: usize, length: usize, id: usize) -> Option<&'a str> {
        let before = self.blocks.strip(&part[..at]).into_owned();
        let (index, rest) = self.block_end(part, at + length, id);

        let item = item_column(past_quotes(&before));
        let quotes = quotes(&before);
        let holder = self
            .lists
            .iter()
            .rev()
            .find(|&&(depth, _)| depth == quotes)
            .map_or(0, |&(_, column)| column);
        let indent = column_of(past_quotes(&before));
        let text_before = self.after_span || !without_containers(&before).is_empty();
        // ~keep Not every list item interrupts a paragraph, so one must not follow a line of text.
        let starts_item = is_blank(self.above()) || item_column(past_quotes(self.above())).is_some();
        let in_item = item.is_some() && !text_before && starts_item && trailing_spaces(&before) > CODE_INDENT;
        let after_blank = !text_before
            && item.is_none()
            && indent >= holder + CODE_INDENT
            && self.starts_block(quotes)
            && !self.in_html;
        // ~keep Every line of the block must be code: in the same quote and four columns deeper
        // ~keep than what holds it.
        let needed = item.filter(|_| in_item).unwrap_or(holder) + CODE_INDENT;
        let same_quote = self.lines[self.next..index].iter().all(|line| {
            self::quotes(line) == quotes && (is_blank(line) || column_of(past_quotes(margin(line))) >= needed)
        });
        if !self.djot && same_quote && (in_item || after_blank) {
            if let Some(column) = item.filter(|_| in_item) {
                self.lists.push((quotes, column));
            }
            return self.keep_indented(part, index, rest);
        }

        let column = holding_column(item, indent, holder);
        let quote_marks = margin(&before).trim_end_matches([' ', '\t']);
        let quote_marks = quote_marks.trim_start_matches([' ', '\t']);
        let gap = if quote_marks.is_empty() { "" } else { " " };
        let start = format!("{quote_marks}{gap}{}", " ".repeat(column));
        if text_before || item.is_some() {
            let text = before.trim_end_matches([' ', '\t']);
            self.plain(&format!("{text}\n"));
        }
        if !is_blank(self.above()) {
            self.blank_line(&start);
        }
        self.in_html = false;
        self.next = index;
        self.fenced(&start, id);
        let rest = rest.strip_prefix('\n').unwrap_or(rest);
        if rest.is_empty() {
            self.out.push('\n');
            return None;
        }
        self.out.push('\n');
        Some(rest)
    }

    /// The index of the line after the one that holds the end of the block `id`, and what follows
    /// the end on that line. The search starts at the byte `from` of `part`.
    fn block_end(&self, part: &'a str, from: usize, id: usize) -> (usize, &'a str) {
        if let Some(end) = self.blocks.find_end(&part[from..], id) {
            return (self.next, &part[from + end..]);
        }
        for (index, line) in self.lines.iter().enumerate().skip(self.next) {
            if let Some(end) = self.blocks.find_end(line, id) {
                return (index + 1, &line[end..]);
            }
        }
        (self.lines.len(), "")
    }

    /// Copy the indented block that runs up to the line `index`. Returns `rest`, what follows its
    /// end, if that holds another block; otherwise it is written with the last line.
    fn keep_indented(&mut self, part: &'a str, index: usize, rest: &'a str) -> Option<&'a str> {
        let follows = self.blocks.find(rest).is_some();
        let mut line = part;
        while self.next < index {
            self.out.push_str(&self.blocks.strip(line));
            line = self.take_line()?;
        }
        let written = if follows {
            &line[..line.len() - rest.len()]
        } else {
            line
        };
        self.out.push_str(&self.blocks.strip(written));
        self.after_span = follows;
        follows.then_some(rest)
    }

    /// Write the code of the block `id` as a fence whose lines start with `start`.
    fn fenced(&mut self, start: &str, id: usize) {
        let code = self.blocks.indented.borrow().get(id).cloned().unwrap_or_default();
        let marker = if self.tildes { '~' } else { '`' };
        let longest = code.split(|c| c != marker).map(str::len).max().unwrap_or(0);
        let fence = std::iter::repeat_n(marker, (longest + 1).max(MIN_FENCE)).collect::<String>();
        self.out.push_str(start);
        self.out.push_str(&fence);
        self.out.push('\n');
        for line in code.trim_end_matches('\n').split('\n') {
            if line.is_empty() {
                self.out.push_str(start.trim_end_matches([' ', '\t']));
            } else {
                self.out.push_str(start);
                self.out.push_str(line);
            }
            self.out.push('\n');
        }
        self.out.push_str(start);
        self.out.push_str(&fence);
    }
}

impl CodeBlocks {
    /// The byte after the end mark of the block `id` in `text`.
    fn find_end(&self, text: &str, id: usize) -> Option<usize> {
        let mut from = 0;
        while let Some((at, length, kind, found)) = self.find(&text[from..]) {
            from += at + length;
            if kind == INDENT_END && found == id {
                return Some(from);
            }
        }
        None
    }
}

/// The first run of at least `length` of `marker` in `text`, as a byte range.
fn find_run(text: &str, marker: u8, length: usize) -> Option<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut at = 0;
    while let Some(found) = bytes[at..].iter().position(|&byte| byte == marker) {
        let start = at + found;
        at = start + bytes[start..].iter().take_while(|&&byte| byte == marker).count();
        if at - start >= length {
            return Some((start, at));
        }
    }
    None
}

/// Where the code span ends that the block with the fence of `run` marks was joined into, if it
/// was; `after` is what follows its opening run on the line.
fn joined_end(after: &str, marker: u8, run: usize) -> Option<usize> {
    // ~keep A block that is joined into one line is a code span, and stays one. What follows it on
    // ~keep the line can be another block.
    if let Some((_, end)) = find_run(after, marker, run) {
        return Some(end);
    }
    // ~keep No backtick fence has a backtick behind it on its line. The block was joined with other
    // ~keep text into one code span, which stays as it is.
    (marker == b'`' && after.contains('`')).then_some(0)
}

/// The column of the block that holds code which is written at `indent`, in the item of the line or
/// in the open item at `holder`.
fn holding_column(item: Option<usize>, indent: usize, holder: usize) -> usize {
    item.unwrap_or(if indent >= holder + CODE_INDENT {
        indent - CODE_INDENT
    } else if indent >= holder {
        holder
    } else {
        0
    })
}

/// The indent and the quote marks that `line` starts with.
fn margin(line: &str) -> &str {
    &line[..line.len() - line.trim_start_matches([' ', '\t', '>']).len()]
}

fn quotes(line: &str) -> usize {
    margin(line).bytes().filter(|&byte| byte == b'>').count()
}

fn is_blank(line: &str) -> bool {
    line.trim_start_matches([' ', '\t', '>'])
        .trim_matches(WHITE_SPACE)
        .is_empty()
}

/// `line` without the block quote marks it starts with, and the space each one takes.
fn past_quotes(mut line: &str) -> &str {
    while let Some(quoted) = line.trim_start_matches(' ').strip_prefix('>') {
        line = quoted.strip_prefix(' ').unwrap_or(quoted);
    }
    line
}

/// The column that the indent of `line` reaches inside its first `depth` block quotes.
fn indent_at(mut line: &str, depth: usize) -> usize {
    for _ in 0..depth {
        let Some(quoted) = line.trim_start_matches(' ').strip_prefix('>') else {
            break;
        };
        line = quoted.strip_prefix(' ').unwrap_or(quoted);
    }
    column_of(&line[..line.len() - line.trim_start_matches([' ', '\t']).len()])
}

/// The column of the content of the innermost list item that `line` starts, if it starts one.
fn item_column(line: &str) -> Option<usize> {
    item_columns(line).pop()
}

/// The column of the content of each list item that `line` starts, outermost first.
fn item_columns(line: &str) -> Vec<usize> {
    let mut rest = line.trim_start_matches([' ', '\t']);
    let mut columns = Vec::new();
    // ~keep The column grows with the text that is read, so that a line is read once.
    let (mut column, mut read) = (0, 0);
    loop {
        let after_digits = rest.trim_start_matches(|c: char| c.is_ascii_digit());
        let after_marker = if after_digits.len() < rest.len() {
            after_digits.strip_prefix(['.', ')'])
        } else {
            rest.strip_prefix(['-', '*', '+'])
        };
        let Some(after_marker) = after_marker.filter(|after| after.is_empty() || after.starts_with([' ', '\n'])) else {
            return columns;
        };
        let content = after_marker.trim_start_matches(' ');
        let spaces = after_marker.len() - content.len();
        let marker_end = line.len() - after_marker.len();
        column = column_from(column, &line[read..marker_end]);
        read = marker_end;
        // ~keep More than four spaces after a marker are the indent of code in the item.
        columns.push(column + if (1..=CODE_INDENT).contains(&spaces) { spaces } else { 1 });
        rest = content;
    }
}

fn trailing_spaces(text: &str) -> usize {
    text.len() - text.trim_end_matches(' ').len()
}

/// Whether a fence at `indent` under the line `above` is read as more text of a paragraph.
///
/// ~keep Four spaces continue a paragraph, so there they make no fence. A blank line before them
/// ~keep makes an indented code block, unless a list item holds them.
fn continues_paragraph(above: &str, indent: &str) -> bool {
    past_quotes(indent).starts_with("    ") && !is_blank(above) && item_column(past_quotes(above)).is_none()
}

/// The column that `text` reaches, a tab going to the next multiple of four.
fn column_of(text: &str) -> usize {
    column_from(0, text)
}

fn column_from(column: usize, text: &str) -> usize {
    text.bytes().fold(
        column,
        |column, byte| if byte == b'\t' { column / 4 * 4 + 4 } else { column + 1 },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repaired(blocks: &CodeBlocks, mut output: String) -> String {
        blocks.repair(&mut output, 0, &ConversionOptions::default());
        output
    }

    #[test]
    fn text_on_the_line_of_a_fence_goes_to_a_line_of_its_own() {
        let blocks = CodeBlocks::new("page");
        let mark = blocks.fence_mark(3);
        assert_eq!(
            repaired(&blocks, format!("**a** ```{mark}\ncode\n```** b\n")),
            "**a**\n```\ncode\n```\n** b\n"
        );
    }

    #[test]
    fn a_block_that_was_joined_into_one_line_stays_a_code_span() {
        let blocks = CodeBlocks::new("page");
        let mark = blocks.fence_mark(3);
        assert_eq!(
            repaired(&blocks, format!("## ```{mark} code ```\n")),
            "## ``` code ```\n"
        );
    }

    #[test]
    fn an_indented_block_under_a_paragraph_becomes_a_fence() {
        let blocks = CodeBlocks::new("page");
        let (start, end) = blocks.indented_marks("code");
        assert_eq!(
            repaired(&blocks, format!("a\n    {start}code{end}\n")),
            "a\n\n```\ncode\n```\n"
        );
    }

    #[test]
    fn a_block_that_the_writer_did_not_mark_is_not_touched() {
        let blocks = CodeBlocks::new("page");
        let forged = "\u{fdd0}0000000000000000f3\u{fdd1}";
        let text = format!("a ```{forged}\ncode\n```\n");
        assert_eq!(repaired(&blocks, text.clone()), text);
    }

    #[test]
    fn every_list_marker_of_a_line_has_its_column() {
        assert_eq!(item_columns("- 1. * a"), [2, 5, 7]);
        assert_eq!(item_columns("-      a"), [2]);
        assert_eq!(item_columns("-a"), Vec::<usize>::new());
    }

    #[test]
    fn a_line_that_opens_a_quote_can_start_an_indented_block() {
        let blocks = CodeBlocks::new("page");
        let (start, end) = blocks.indented_marks("code");
        assert_eq!(
            repaired(&blocks, format!("> a\n> >     {start}code{end}\n")),
            "> a\n> >     code\n"
        );
        let (start, end) = blocks.indented_marks("code");
        assert_eq!(
            repaired(&blocks, format!("> > a\nlazy\n> >     {start}code{end}\n")),
            "> > a\nlazy\n> >\n> > ```\n> > code\n> > ```\n"
        );
    }

    #[test]
    fn only_a_place_past_the_start_of_a_fence_is_inside_it() {
        let blocks = CodeBlocks::new("page");
        let text = format!("x```{}\n", blocks.fence_mark(3));
        assert!(!blocks.is_inside_fence(&text, 1));
        assert!(blocks.is_inside_fence(&text, 2));
    }
}
