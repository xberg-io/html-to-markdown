#![allow(missing_docs)]

use html_to_markdown_rs::{ConversionOptions, ConversionResult, OutputFormat, TierStrategy, WarningKind, convert};

const ROWS: usize = 2_000;

fn wide_then_short() -> String {
    format!(
        "<table><tr>{}</tr>{}</table>",
        "<td>a</td>".repeat(ROWS),
        "<tr><td>x</td></tr>".repeat(ROWS)
    )
}

fn spanning_then_short() -> String {
    format!(
        "<table><tr>{}</tr>{}</table>",
        r#"<td rowspan="1000">a</td>"#.repeat(ROWS),
        "<tr><td>x</td></tr>".repeat(ROWS)
    )
}

fn convert_with(html: &str, output_format: OutputFormat, tier_strategy: TierStrategy) -> ConversionResult {
    let options = ConversionOptions {
        output_format,
        tier_strategy,
        ..Default::default()
    };
    convert(html, Some(options)).expect("conversion succeeds")
}

fn warns_about_padding(result: &ConversionResult) -> bool {
    result
        .warnings
        .iter()
        .any(|warning| warning.kind == WarningKind::MalformedHtml && warning.message.contains("filler cells"))
}

#[test]
fn should_stop_padding_the_rows_of_a_table_with_too_many_missing_cells() {
    for html in [wide_then_short(), spanning_then_short()] {
        for format in [OutputFormat::Markdown, OutputFormat::Djot] {
            for tier in [TierStrategy::Auto, TierStrategy::Tier2] {
                let result = convert_with(&html, format, tier);

                let content = result.content.as_deref().unwrap_or_default();
                assert!(
                    content.len() < 2 * html.len(),
                    "{} bytes from {}",
                    content.len(),
                    html.len()
                );
                assert_eq!(content.matches('a').count(), ROWS);
                assert_eq!(content.matches('x').count(), ROWS);
                assert!(content.contains("\n| x |\n"));
                assert!(warns_about_padding(&result));
            }
        }
    }
}

#[test]
fn should_pad_the_short_rows_of_an_ordinary_table() {
    let html = "<table><tr><th>a</th><th>b</th><th>c</th></tr><tr><td>x</td></tr></table>";

    for tier in [TierStrategy::Auto, TierStrategy::Tier2] {
        let result = convert_with(html, OutputFormat::Markdown, tier);

        assert_eq!(
            result.content.as_deref(),
            Some("| a | b | c |\n| --- | --- | --- |\n| x |   |   |\n")
        );
        assert!(result.warnings.is_empty());
    }
}

#[test]
fn should_write_each_cell_once_in_a_table_with_too_many_spanned_cells() {
    let html = format!(
        "<table><tr>{}</tr>{}</table>",
        r#"<td colspan="1000">a</td>"#.repeat(ROWS),
        "<tr><td>x</td></tr>".repeat(ROWS)
    );

    for tier in [TierStrategy::Auto, TierStrategy::Tier2] {
        let result = convert_with(&html, OutputFormat::Markdown, tier);

        let content = result.content.as_deref().unwrap_or_default();
        assert!(
            content.len() < 2 * html.len(),
            "{} bytes from {}",
            content.len(),
            html.len()
        );
        assert_eq!(content.matches('a').count(), ROWS);
        assert!(warns_about_padding(&result));
    }
}

#[test]
fn should_limit_the_padding_of_a_table_whose_tag_name_ends_in_any_byte() {
    for end in ["\u{c}", "\u{b}", ":x"] {
        let html = wide_then_short().replacen("<table>", &format!("<table{end}>"), 1);

        let result = convert_with(&html, OutputFormat::Markdown, TierStrategy::Auto);

        let length = result.content.as_deref().unwrap_or_default().len();
        assert!(length < 2 * html.len(), "{end:?}: {length} bytes from {}", html.len());
    }
}

/// The cells of each row of the Markdown table, without the separator row.
fn rows(result: &ConversionResult) -> Vec<Vec<String>> {
    let content = result.content.as_deref().unwrap_or_default();
    content
        .lines()
        .filter(|line| line.starts_with('|') && !line.contains("---"))
        .map(|line| {
            line.trim_matches('|')
                .split('|')
                .map(|cell| cell.trim().to_owned())
                .collect()
        })
        .collect()
}

fn column_of(rows: &[Vec<String>], value: &str) -> usize {
    rows.iter()
        .find_map(|row| row.iter().position(|cell| cell == value))
        .unwrap_or_else(|| panic!("{value} is written"))
}

#[test]
fn should_keep_the_columns_of_a_table_with_one_oversized_colspan() {
    let body: String = (0..200)
        .flat_map(|row| {
            let cells = ["a", "b", "c", "d", "e"].map(|column| format!("<td>{column}{row}</td>"));
            ["<tr>".to_owned(), cells.concat(), "</tr>".to_owned()]
        })
        .collect();
    let html = format!(
        "<table><tr><th colspan=\"2\">AB</th><th>C</th><th>D</th><th>E</th></tr>\
         <tr><td colspan=\"100\">title</td></tr>\
         <tr><td rowspan=\"2\">span</td><td>f</td><td>g</td><td>h</td><td>i</td></tr>\
         <tr><td>j</td><td>k</td><td>l</td><td>m</td></tr>{body}</table>"
    );

    let result = convert_with(&html, OutputFormat::Markdown, TierStrategy::Auto);

    let rows = rows(&result);
    assert!(rows.iter().all(|row| row.len() == 5), "five columns");
    let columns = ["C", "D", "E", "title", "span", "j", "m", "a199", "e199"].map(|value| column_of(&rows, value));
    assert_eq!(columns, [2, 3, 4, 0, 0, 1, 4, 0, 4]);
}

#[test]
fn should_keep_the_columns_of_the_cells_after_a_span_when_rows_are_left_short() {
    let short = "<tr><td>x</td></tr>".repeat(300);
    let html = format!(
        "<table><tr><th colspan=\"2\">AB</th><th>C</th></tr>\
         <tr><td rowspan=\"2\">span</td><td>f</td><td>g</td></tr>\
         <tr><td>j</td><td>k</td></tr>\
         <tr><td colspan=\"2\">wide</td><td>n</td></tr>\
         <tr>{}</tr>{short}</table>",
        "<td>a</td>".repeat(100)
    );

    for tier in [TierStrategy::Auto, TierStrategy::Tier2] {
        let result = convert_with(&html, OutputFormat::Markdown, tier);

        let rows = rows(&result);
        let columns = ["C", "j", "k", "n"].map(|value| column_of(&rows, value));
        assert_eq!(columns, [2, 1, 2, 2]);
        assert_eq!(rows.last().map(Vec::len), Some(1), "a short row is left short");
        assert!(warns_about_padding(&result));
    }
}
