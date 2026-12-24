//! The one pass that puts every fence of a finished document on lines of its own.
//!
//! ~keep A handler around a `<pre>` can write a mark, a tag or text on the line of its fence, or
//! ~keep take the line break away. Such a fence is no fence, and the code is read as markup
//! ~keep (GHSA-cj6q-7rch-8p8w). The fences are repaired here, once, instead of in each handler.
//! ~keep Page backticks are escaped, so an unescaped run of three or more that no other run on its
//! ~keep line pairs with is a fence of the converter. The same holds for tildes with tilde fences.

use super::djot::without_containers;
use crate::options::{CodeBlockStyle, ConversionOptions, OutputFormat};

const MIN_FENCE: usize = 3;

/// What [`is_fence_language`](crate::converter::handlers::code_block::is_fence_language) drops.
const NOT_IN_A_LANGUAGE: [char; 9] = ['`', '<', '>', '[', ']', '{', '}', '"', ')'];

struct Rules {
    djot: bool,
    tildes: bool,
    indented: bool,
}

#[derive(Clone, Copy)]
struct Fence {
    marker: u8,
    length: usize,
    quotes: usize,
}

/// Repair the fences of `output` from the byte `from` on.
pub fn keep_fences_on_their_lines(output: &mut String, from: usize, options: &ConversionOptions) {
    let rules = Rules {
        djot: options.output_format == OutputFormat::Djot,
        tildes: options.code_block_style == CodeBlockStyle::Tildes,
        indented: options.code_block_style == CodeBlockStyle::Indented,
    };
    if !(output[from..].contains("```") || rules.tildes && output[from..].contains("~~~")) {
        return;
    }
    let tail = output.split_off(from);
    let lines: Vec<&str> = tail.split_inclusive('\n').collect();
    let mut open: Option<Fence> = None;
    for (index, line) in lines.iter().enumerate() {
        let text = line.strip_suffix('\n').unwrap_or(line);
        let mut rest = Some(text);
        // ~keep A closer with an opener right behind it is two lines; each part is read on its own.
        while let Some(part) = rest.take() {
            rest = match open {
                Some(fence) if part.trim().is_empty() || quotes(part) >= fence.quotes => {
                    inside_fence(output, part, fence, &mut open)
                }
                _ => {
                    open = None;
                    outside_fence(output, part, &lines[index + 1..], &rules, &mut open)
                }
            };
            if rest.is_some() {
                output.push('\n');
                output.push_str(margin(text));
            }
        }
        if line.ends_with('\n') {
            output.push('\n');
        }
    }
}

/// The indent and the quote marks that `line` starts with.
fn margin(line: &str) -> &str {
    &line[..line.len() - line.trim_start_matches([' ', '\t', '>']).len()]
}

fn quotes(line: &str) -> usize {
    margin(line).bytes().filter(|&byte| byte == b'>').count()
}

/// The unescaped runs of `marker` in `text` as byte ranges.
fn runs(text: &str, marker: u8) -> impl Iterator<Item = (usize, usize)> + '_ {
    let bytes = text.as_bytes();
    let mut at = 0;
    std::iter::from_fn(move || {
        while at < bytes.len() {
            if bytes[at] == b'\\' && bytes.get(at + 1).is_some_and(u8::is_ascii_punctuation) {
                at += 2;
                continue;
            }
            let start = at;
            at += bytes[at..].iter().take_while(|&&byte| byte == marker).count().max(1);
            if bytes[start] == marker {
                return Some((start, at));
            }
        }
        None
    })
}

/// Write one line of code, with the closing fence on a line of its own. Returns what stands after
/// the closing fence.
fn inside_fence<'line>(
    output: &mut String,
    line: &'line str,
    fence: Fence,
    open: &mut Option<Fence>,
) -> Option<&'line str> {
    // ~keep A fence is longer than every run in its content, so a run this long is its closer. A
    // ~keep backslash in code escapes nothing.
    let bytes = line.as_bytes();
    let mut at = 0;
    let closer = loop {
        let Some(found) = bytes[at..].iter().position(|&byte| byte == fence.marker) else {
            break None;
        };
        let start = at + found;
        at = start + bytes[start..].iter().take_while(|&&byte| byte == fence.marker).count();
        if at - start >= fence.length {
            break Some((start, at));
        }
    };
    let Some((start, end)) = closer else {
        output.push_str(line);
        return None;
    };
    *open = None;
    let margin = margin(line);
    let before = &line[..start];
    output.push_str(before);
    if before.len() > margin.len() {
        output.push('\n');
        output.push_str(margin);
    }
    // ~keep A longer run is the fence with a tilde mark right behind it.
    let end = end.min(start + fence.length);
    output.push_str(&line[start..end]);
    let after = &line[end..];
    if after.trim().is_empty() {
        output.push_str(after);
        return None;
    }
    Some(after)
}

/// The run of `line` that opens a fence, if one does.
fn opener(line: &str, rules: &Rules) -> Option<(usize, usize, u8)> {
    let markers: &[u8] = if rules.tildes { b"`~" } else { b"`" };
    markers.iter().find_map(|&marker| {
        // ~keep A run closes a code span that an equal run before it opened; the run that is left
        // ~keep over opens the fence.
        // ~keep Tildes make no code spans, so the last long run is the one.
        let mut open: Option<(usize, usize)> = None;
        for (start, end) in runs(line, marker) {
            match open {
                _ if marker == b'~' => open = (end - start >= MIN_FENCE).then_some((start, end)).or(open),
                None => open = Some((start, end)),
                Some((from, to)) if to - from == end - start => open = None,
                Some(_) => {}
            }
        }
        let (start, end) = open.filter(|(start, end)| end - start >= MIN_FENCE)?;
        let after = &line[end..];
        // ~keep A run that something other than a language follows stands in a destination, a title
        // ~keep or a preserved tag. Reading it as a fence would take the next real fence for its end.
        let named = after.contains(|c: char| c == char::from(marker) || NOT_IN_A_LANGUAGE.contains(&c))
            || (rules.djot && after.trim().contains(' '));
        (!named && !in_a_tag(&line[..start])).then_some((start, end, marker))
    })
}

/// Whether a fence at `indent` under the line `above` is read as more text of a paragraph.
///
/// ~keep Four spaces continue a paragraph, so there they make no fence. A blank line before them
/// ~keep makes an indented code block, unless a list item holds them.
fn continues_paragraph(above: &str, indent: &str) -> bool {
    let has_text = !above.trim_start_matches([' ', '\t', '>']).trim().is_empty();
    past_quotes(indent).starts_with("    ") && has_text && !is_list_item(above)
}

/// `line` without the block quote marks it starts with, and the space each one takes.
fn past_quotes(mut line: &str) -> &str {
    while let Some(quoted) = line.strip_prefix('>') {
        line = quoted.strip_prefix(' ').unwrap_or(quoted);
    }
    line
}

fn is_list_item(line: &str) -> bool {
    let text = line.trim_start_matches([' ', '\t', '>']);
    let marker = text.trim_start_matches(|c: char| c.is_ascii_digit());
    let ordered = marker.len() < text.len() && marker.starts_with(['.', ')']);
    ordered || matches!(text.split(' ').next(), Some("-" | "*" | "+"))
}

/// Whether `text` ends inside a tag. Page `<` is escaped, so an unescaped one is the converter's.
fn in_a_tag(text: &str) -> bool {
    let open = runs(text, b'<').last().map(|(_, end)| end);
    open.is_some_and(|open| !text[open..].contains('>'))
}

/// The column that `text` reaches, a tab going to the next multiple of four.
fn column_of(text: &str) -> usize {
    text.bytes().fold(
        0,
        |column, byte| if byte == b'\t' { column / 4 * 4 + 4 } else { column + 1 },
    )
}

/// Write one line of running text, with an opening fence on a line of its own.
fn outside_fence<'line>(
    output: &mut String,
    line: &'line str,
    following: &[&str],
    rules: &Rules,
    open: &mut Option<Fence>,
) -> Option<&'line str> {
    let Some((start, end, marker)) = opener(line, rules) else {
        output.push_str(line);
        return None;
    };
    let before = &line[..start];
    let length = end - start;
    // ~keep The closing fence stands at the column of the block that holds the code.
    let column = following
        .iter()
        .find(|next| {
            let bytes = next.as_bytes();
            bytes
                .windows(length)
                .any(|window| window.iter().all(|&byte| byte == marker))
        })
        .map_or("", |next| margin(next));
    // ~keep A list marker holds the code only when its closing fence stands in the item.
    let block = without_containers(before).trim_start_matches(": ").is_empty() || before.trim() == ":";
    let outside_item = before.len() > margin(before).len() && column_of(column) < column_of(before);
    let splits_line = !block || outside_item;
    // ~keep Four spaces can be the indent of an indented code block that shows a fence.
    if rules.indented && before.starts_with("    ") {
        output.push_str(line);
        return None;
    }
    let previous = output
        .strip_suffix('\n')
        .map_or("", |text| text.rsplit('\n').next().unwrap_or(""));
    let previous_text = without_containers(previous);
    // ~keep A tag alone on a line starts an HTML block, which only a blank line ends. A Djot fence
    // ~keep does not interrupt a paragraph. Page `<` is escaped, so a tag is the converter's own.
    let after_html = previous_text.starts_with('<') || (splits_line && before.trim_end().ends_with('>'));
    let in_paragraph = rules.djot && !previous_text.is_empty() && !previous_text.starts_with("```");
    let after_html = after_html
        || if splits_line {
            continues_paragraph(before, column)
        } else {
            continues_paragraph(previous, before)
        };
    if splits_line {
        output.push_str(before.trim_end_matches([' ', '\t']));
        output.push('\n');
    }
    if after_html || (rules.djot && (splits_line || (in_paragraph && before == margin(before)))) {
        output.push_str(column.trim_end_matches([' ', '\t']));
        output.push('\n');
    }
    output.push_str(if splits_line { column } else { before });
    output.push_str(&line[start..]);
    *open = Some(Fence {
        marker,
        length,
        quotes: quotes(if splits_line { column } else { before }),
    });
    None
}

#[cfg(test)]
mod tests {
    use super::keep_fences_on_their_lines;
    use crate::options::{ConversionOptions, OutputFormat};

    fn repaired(input: &str, output_format: OutputFormat) -> String {
        let options = ConversionOptions {
            output_format,
            ..Default::default()
        };
        let mut output = input.to_owned();
        keep_fences_on_their_lines(&mut output, 0, &options);
        output
    }

    #[test]
    fn a_fence_gets_lines_of_its_own() {
        for (input, expected) in [
            ("x```\n<a>\n```y\n", "x\n```\n<a>\n```\ny\n"),
            ("**```\n<a>\n```**\n", "**\n```\n<a>\n```\n**\n"),
            ("<mark>\n```\n<a>\n```\n", "<mark>\n\n```\n<a>\n```\n"),
            ("> q```\n> <a>\n> ```\n", "> q\n> ```\n> <a>\n> ```\n"),
            ("- x```\n  <a>\n  ```\n", "- x\n  ```\n  <a>\n  ```\n"),
            ("- ```\n  <a>```\n", "- ```\n  <a>\n  ```\n"),
        ] {
            assert_eq!(repaired(input, OutputFormat::Markdown), expected, "{input:?}");
        }
    }

    #[test]
    fn a_whole_fence_and_a_code_span_stay() {
        for input in [
            "```\n``x\n```\n",
            "a ```b ``c``` d\n",
            "[``` <a> ```](x)\n",
            "- - ```rust\n    x\n    ```\n",
            "a\\```\n",
            "1. ```\n   x\n   ```\n",
        ] {
            assert_eq!(repaired(input, OutputFormat::Markdown), input);
        }
    }
}
