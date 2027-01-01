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
