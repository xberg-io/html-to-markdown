//! The Djot pass that keeps finished output from reading as other syntax.

/// What stands between a code span and an escape or a `{=` after it: an attribute set that says
/// nothing.
const EMPTY_ATTRIBUTES: &str = "{}";

/// Also keep a `[` apart from a `^` after it, which would start a footnote reference, and keep a
/// line of tildes that the converter did not write as a fence from being one.
///
/// Keep every backslash escape and every `{=` apart from a code span that stands before it.
///
/// ~keep jotdown ignores a backslash that follows a code span, so `` `a`\<javascript:x> `` is a
/// ~keep link there, and `` `a`{=html=} `` can name a raw format. The pass runs on the finished
/// ~keep text, after all trimming, joining and wrapping. Page text holds no unescaped backtick, so
/// ~keep every run it pairs is one the converter wrote.
pub fn separate_djot_code_spans(output: &mut String) {
    let seams = read(output).seams;
    let Some(&first) = seams.first() else {
        return;
    };
    // ~keep One rewrite of the tail: an insert for each seam would be quadratic.
    let tail = output.split_off(first);
    let mut copied = 0;
    for seam in seams {
        output.push_str(&tail[copied..seam - first]);
        output.push_str(EMPTY_ATTRIBUTES);
        copied = seam - first;
    }
    output.push_str(&tail[copied..]);
}

/// The first of the characters that can stand in for the white space of a code span while
/// wrapping: the private use area and all that follows it, none of which is white space.
const FIRST_STAND_IN: char = '\u{e000}';

/// Two characters that `output` does not hold.
fn stand_ins(output: &str) -> Option<[char; 2]> {
    let used: std::collections::HashSet<char> = output.chars().filter(|&c| c >= FIRST_STAND_IN).collect();
    let mut unused = (FIRST_STAND_IN..=char::MAX).filter(|c| !c.is_whitespace() && !used.contains(c));
    Some([unused.next()?, unused.next()?])
}

/// `output` with the spaces and tabs of its code spans replaced, so that wrapping breaks no line
/// inside one, and the characters that replace them.
///
/// ~keep jotdown reads a backslash at the start of a continuation line as an escape even inside a
/// ~keep code span, so a span that wrapping breaks can end early and leave its code as markup.
pub fn hold_djot_code_spans(output: &str) -> Option<(String, [char; 2])> {
    let spans = read(output).spans;
    if spans.is_empty() {
        return None;
    }
    let stand_ins = stand_ins(output)?;
    let mut held = String::with_capacity(output.len());
    let mut copied = 0;
    for (start, end) in spans {
        held.push_str(&output[copied..start]);
        held.extend(output[start..end].chars().map(|c| match c {
            ' ' => stand_ins[0],
            '\t' => stand_ins[1],
            other => other,
        }));
        copied = end;
    }
    held.push_str(&output[copied..]);
    Some((held, stand_ins))
}

/// What one reading of finished Djot finds.
#[derive(Default)]
struct Reading {
    /// Where a code span closes right before an escape or a `{=`, and the other places that need
    /// the empty attribute set, in output order.
    seams: Vec<usize>,
    /// The byte ranges inside code spans, one for each line of each span.
    spans: Vec<(usize, usize)>,
}

fn read(output: &str) -> Reading {
    let mut found = Reading::default();
    let mut fence: Option<(u8, usize)> = None;
    let mut open = None;
    let mut offset = 0;
    for line in output.split_inclusive('\n') {
        let content = without_containers(line.trim_end_matches(['\n', '\r']));
        let marker = content.bytes().next().filter(|&byte| matches!(byte, b'`' | b'~'));
        let run = marker.map_or(0, |marker| content.bytes().take_while(|&byte| byte == marker).count());
        if let Some((closing, length)) = fence {
            if marker == Some(closing) && run >= length && content[run..].trim().is_empty() {
                fence = None;
            }
        } else if open.is_none() && run >= 3 && is_fence_info(content[run..].trim(), marker) {
            fence = marker.map(|marker| (marker, run));
        } else if content.is_empty() {
            open = None;
        } else if open.is_none() && is_reference_definition(content) {
            // ~keep The definition is a destination: nothing in it is syntax.
        } else {
            // ~keep jotdown reads `~~~x~~~` as a fence; nested subscript marks can write it.
            let info = content.get(run..).map_or("", str::trim);
            if open.is_none() && run >= 3 && marker == Some(b'~') && info.contains('~') && !info.contains(' ') {
                found
                    .seams
                    .push(offset + line.trim_end_matches(['\n', '\r']).len() - content.len());
            }
            line_seams(line, offset, &mut open, &mut found);
        }
        offset += line.len();
    }
    found
}

/// Whether `line` is a reference definition: `[`, a number and `]: `.
fn is_reference_definition(line: &str) -> bool {
    line.strip_prefix('[').is_some_and(|rest| {
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        digits > 0 && rest[digits..].starts_with("]: ")
    })
}

/// The byte after the destination that starts at `at`, or `at` where the line holds no end of it.
const fn after_destination(bytes: &[u8], mut at: usize) -> usize {
    let start = at;
    let mut depth = 0usize;
    let mut quoted = false;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 1,
            // ~keep A title can hold a parenthesis.
            b'"' => quoted = !quoted,
            b'(' if !quoted => depth += 1,
            b')' if !quoted && depth == 0 => return at + 1,
            b')' if !quoted => depth -= 1,
            _ => {}
        }
        at += 1;
    }
    start
}

/// Whether `info` can stand behind a run of `marker` that opens a fence: one word without it.
fn is_fence_info(info: &str, marker: Option<u8>) -> bool {
    marker.is_some_and(|marker| !info.bytes().any(|byte| byte == marker || byte.is_ascii_whitespace()))
}

/// `line` without the quote marks, list markers and indent before its content.
pub(super) fn without_containers(mut line: &str) -> &str {
    loop {
        let trimmed = line.trim_start_matches([' ', '\t']);
        let digits = trimmed.bytes().take_while(u8::is_ascii_digit).count();
        let rest = trimmed
            .strip_prefix('>')
            .or_else(|| {
                // ~keep A task box holds no text either: page text has its brackets escaped.
                ["- ", "* ", "+ ", "[ ] ", "[x] "]
                    .iter()
                    .find_map(|marker| trimmed.strip_prefix(marker))
            })
            .or_else(|| {
                let after = &trimmed[digits..];
                (digits > 0)
                    .then(|| after.strip_prefix(". ").or_else(|| after.strip_prefix(") ")))
                    .flatten()
            });
        match rest {
            Some(rest) => line = rest,
            None => return trimmed,
        }
    }
}

/// Add the seams and the code spans of one line of running text. `open` is the length of the run of backticks that a
/// code span is waiting for.
fn line_seams(line: &str, offset: usize, open: &mut Option<usize>, found: &mut Reading) {
    let bytes = line.as_bytes();
    let mut at = 0;
    let mut inside = 0;
    while at < bytes.len() {
        if open.is_none() && bytes[at] == b'\\' {
            at += 2;
            continue;
        }
        // ~keep A destination holds no syntax. Page brackets are escaped, so `](` is the
        // ~keep converter's own, and its backticks are percent-encoded.
        if open.is_none() && bytes[at..].starts_with(b"](") {
            at = after_destination(bytes, at + 2);
            continue;
        }
        if open.is_none() && bytes[at..].starts_with(b"[^") {
            found.seams.push(offset + at + 1);
        }
        let run = bytes[at..].iter().take_while(|&&byte| byte == b'`').count();
        if run == 0 {
            at += 1;
            continue;
        }
        at += run;
        match *open {
            None => {
                *open = Some(run);
                inside = at;
            }
            Some(length) if length == run => {
                *open = None;
                found.spans.push((offset + inside, offset + at - run));
                let rest = &bytes[at..];
                let escape = rest.first() == Some(&b'\\') && !matches!(rest.get(1), None | Some(b'\n' | b'\r'));
                if escape || rest.starts_with(b"{=") {
                    found.seams.push(offset + at);
                }
            }
            Some(_) => {}
        }
    }
    if open.is_some() {
        found.spans.push((offset + inside, offset + bytes.len()));
    }
}

#[cfg(test)]
mod tests {
    use super::separate_djot_code_spans;

    #[test]
    fn a_seam_is_kept_apart_outside_fences_only() {
        for (input, expected) in [
            (r"`a`\<b", r"`a`{}\<b"),
            (r"``a`b``\{c", r"``a`b``{}\{c"),
            ("> - `a`{=b=}", "> - `a`{}{=b=}"),
            (r"\``a`\[", r"\``a`{}\["),
            ("```\n`a`\\<b\n```\n`c`\\[\n", "```\n`a`\\<b\n```\n`c`{}\\[\n"),
            ("`a`\\\nb", "`a`\\\nb"),
            ("[^a^](u)", "[{}^a^](u)"),
            ("[t](/x[^1])", "[t](/x[^1])"),
            ("![](/x[^1] \"a)\") `a`\\<b", "![](/x[^1] \"a)\") `a`{}\\<b"),
            ("[1]: /x[^1]\n", "[1]: /x[^1]\n"),
            ("~~~a b~~~\n\n`c`\\<d", "~~~a b~~~\n\n`c`{}\\<d"),
            ("~~~ab~~~\n`c`\\<d", "{}~~~ab~~~\n`c`{}\\<d"),
        ] {
            let mut output = input.to_owned();
            separate_djot_code_spans(&mut output);
            assert_eq!(output, expected, "{input}");
        }
    }
}
