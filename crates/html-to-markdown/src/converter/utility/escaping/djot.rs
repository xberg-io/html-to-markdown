//! The one Djot pass that reads finished output.

/// What stands between a code span and an escape or a `{=` after it: an attribute set that says
/// nothing.
const EMPTY_ATTRIBUTES: &str = "{}";

/// Keep every backslash escape and every `{=` apart from a code span that stands before it.
///
/// ~keep jotdown ignores a backslash that follows a code span, so `` `a`\<javascript:x> `` is a
/// ~keep link there, and `` `a`{=html=} `` can name a raw format. The pass runs on the finished
/// ~keep text, after all trimming, joining and wrapping. Page text holds no unescaped backtick, so
/// ~keep every run it pairs is one the converter wrote.
pub fn separate_djot_code_spans(output: &mut String) {
    let seams = seams(output);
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

/// Where a code span closes right before an escape or a `{=`, in output order.
fn seams(output: &str) -> Vec<usize> {
    let mut seams = Vec::new();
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
        } else if open.is_none() && run >= 3 && !content[run..].contains('`') {
            fence = marker.map(|marker| (marker, run));
        } else if content.is_empty() {
            open = None;
        } else {
            line_seams(line, offset, &mut open, &mut seams);
        }
        offset += line.len();
    }
    seams
}

/// `line` without the quote marks, list markers and indent before its content.
fn without_containers(mut line: &str) -> &str {
    loop {
        let trimmed = line.trim_start_matches([' ', '\t']);
        let digits = trimmed.bytes().take_while(u8::is_ascii_digit).count();
        let rest = trimmed
            .strip_prefix('>')
            .or_else(|| {
                ["- ", "* ", "+ "]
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

/// Add the seams of one line of running text. `open` is the length of the run of backticks that a
/// code span is waiting for.
fn line_seams(line: &str, offset: usize, open: &mut Option<usize>, seams: &mut Vec<usize>) {
    let bytes = line.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        if open.is_none() && bytes[at] == b'\\' {
            at += 2;
            continue;
        }
        let run = bytes[at..].iter().take_while(|&&byte| byte == b'`').count();
        if run == 0 {
            at += 1;
            continue;
        }
        at += run;
        match *open {
            None => *open = Some(run),
            Some(length) if length == run => {
                *open = None;
                let rest = &bytes[at..];
                let escape = rest.first() == Some(&b'\\') && !matches!(rest.get(1), None | Some(b'\n' | b'\r'));
                if escape || rest.starts_with(b"{=") {
                    seams.push(offset + at);
                }
            }
            Some(_) => {}
        }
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
        ] {
            let mut output = input.to_owned();
            separate_djot_code_spans(&mut output);
            assert_eq!(output, expected, "{input}");
        }
    }
}
