//! Markdown table cells sit in the columns `result.tables` gives them (#1019). ~keep

use html_to_markdown_rs::{ConversionOptions, OutputFormat, convert};

fn compact(html: &str) -> String {
    let options = ConversionOptions {
        compact_tables: true,
        ..Default::default()
    };
    convert(html, Some(options)).unwrap().content.unwrap_or_default()
}

fn assert_compact(html: &str, expected: &str) {
    assert_eq!(compact(html), expected, "{html}");
}

/// Assert the Markdown, the Djot and the column count of `result.tables` together.
fn assert_all_outputs(html: &str, expected: &str, cols: u32) {
    for output_format in [OutputFormat::Markdown, OutputFormat::Djot] {
        let options = ConversionOptions {
            compact_tables: true,
            output_format,
            ..Default::default()
        };
        // ~keep Djot writes the separator row without the spaces.
        let expected = match output_format {
            OutputFormat::Djot => expected.replace(" --- ", "---"),
            _ => expected.to_owned(),
        };
        let result = convert(html, Some(options)).unwrap();
        assert_eq!(result.content.unwrap_or_default(), expected, "{output_format:?} {html}");
        assert_eq!(result.tables[0].grid.cols, cols, "{output_format:?} {html}");
    }
}

#[test]
fn should_count_columns_in_render_order_when_thead_follows_tbody() {
    assert_compact(
        "<table><tbody><tr><td>a</td><td>b</td></tr></tbody>\
         <thead><tr><th colspan=2 rowspan=2>H</th></tr></thead></table>",
        "| H | |\n| --- | --- |\n| a | b |\n",
    );
}

#[test]
fn should_count_columns_in_render_order_when_tfoot_precedes_tbody() {
    assert_compact(
        "<table><tfoot><tr><td colspan=2 rowspan=2>F</td></tr></tfoot>\
         <tbody><tr><td>a</td><td>b</td></tr></tbody></table>",
        "| a | b |\n| --- | --- |\n| F | |\n",
    );
}

#[test]
fn should_let_an_empty_row_consume_a_rowspan() {
    assert_compact(
        "<table><tr><th rowspan=2>A</th><th>B</th></tr><tr></tr><tr><td>c</td><td>d</td></tr></table>",
        "| A | B |\n| --- | --- |\n| c | d |\n",
    );
}

#[test]
fn should_end_a_rowspan_on_every_covered_column_below_a_short_row() {
    assert_compact(
        "<table><tr><th>A</th><th>B</th><th rowspan=2 colspan=2>C</th></tr><tr><td>D</td></tr>\
         <tr><td>E</td><td>F</td><td>G</td><td>H</td></tr></table>",
        "| A | B | C | |\n| --- | --- | --- | --- |\n| D |  |  |  |\n| E | F | G | H |\n",
    );
}

#[test]
fn should_keep_the_longer_rowspan_when_a_later_cell_would_overlap_it() {
    assert_compact(
        "<table><tr><td>a</td><td rowspan=3>b</td></tr><tr><td colspan=2 rowspan=2>x</td></tr>\
         <tr><td>y</td><td>z</td></tr></table>",
        "| a | b |  |  |  |\n| --- | --- | --- | --- | --- |\n|  |  | x | |  |\n| y |  |  |  | z |\n",
    );
}

#[cfg(feature = "visitor")]
mod visited_tables {
    use html_to_markdown_rs::visitor::{HtmlVisitor, NodeContext, VisitResult};
    use html_to_markdown_rs::{ConversionOptions, HiddenContent, convert};
    use std::sync::{Arc, Mutex};

    #[derive(Debug)]
    struct SkipRow(&'static str);

    impl HtmlVisitor for SkipRow {
        fn visit_table_row(&mut self, _ctx: &NodeContext, cells: &[String], _is_header: bool) -> VisitResult {
            if cells.first().is_some_and(|cell| cell == self.0) {
                VisitResult::Skip
            } else {
                VisitResult::Continue
            }
        }
    }

    fn visited(html: &str, skip: &'static str) -> String {
        let options = ConversionOptions {
            compact_tables: true,
            hidden_content: HiddenContent::All,
            visitor: Some(Arc::new(Mutex::new(SkipRow(skip)))),
            ..Default::default()
        };
        convert(html, Some(options)).unwrap().content.unwrap_or_default()
    }

    #[test]
    fn should_apply_the_spans_of_a_row_the_visitor_skips() {
        let html = "<table><tr><th>A</th><th>B</th><th>C</th></tr>\
                    <tr><td rowspan=2 colspan=2>skipped</td><td>1</td></tr><tr><td>2</td></tr></table>";
        assert_eq!(
            visited(html, "skipped"),
            "| A | B | C |\n| --- | --- | --- |\n|  |  | 2 |\n"
        );
    }

    #[test]
    fn should_keep_a_template_rowspan_out_of_the_rows_after_it() {
        let html = "<table><tr><th>H1</th><th>H2</th><th>H3</th></tr>\
                    <template><tr><td colspan=2 rowspan=2>A</td></tr></template>\
                    <tr><td>B</td><td>C</td></tr></table>";
        assert_eq!(
            visited(html, "none"),
            "| H1 | H2 | H3 |\n| --- | --- | --- |\n| A | |  |\n| B | C |  |\n"
        );
    }

    #[test]
    fn should_count_the_spans_of_kept_template_rows() {
        let html = "<table><tr><th>A</th></tr><template><tr><td rowspan=2 colspan=2>t</td></tr>\
                    <tr><td>u</td><td>v</td></tr></template></table>";
        assert_eq!(
            visited(html, "none"),
            "| A |  |  |  |\n| --- | --- | --- | --- |\n| t | |  |  |\n|  |  | u | v |\n"
        );
    }
}

#[test]
fn should_let_a_zero_rowspan_cover_the_rest_of_its_row_group() {
    assert_compact(
        "<table><tr><td rowspan=0>a</td><td>b</td></tr><tr><td>c</td></tr><tr><td>d</td></tr></table>",
        "| a | b |\n| --- | --- |\n|  | c |\n|  | d |\n",
    );
}

#[test]
fn should_stop_a_rowspan_at_the_end_of_its_row_group() {
    assert_compact(
        "<table><thead><tr><th rowspan=2>H</th><th>I</th></tr></thead>\
         <tbody><tr><td>a</td><td>b</td></tr></tbody></table>",
        "| H | I |\n| --- | --- |\n| a | b |\n",
    );
}

#[test]
fn should_not_carry_a_thead_colspan_and_rowspan_into_tbody() {
    assert_all_outputs(
        "<table><thead><tr><th rowspan=2 colspan=2>A</th></tr></thead>\
         <tbody><tr><td>B</td><td>C</td></tr></tbody></table>",
        "| A | |\n| --- | --- |\n| B | C |\n",
        2,
    );
}

#[test]
fn should_not_widen_the_table_after_a_rowspan_behind_a_gap() {
    assert_all_outputs(
        "<table><tr><td>A</td><td>B</td><td rowspan=2>C</td></tr><tr><td>D</td></tr>\
         <tr><td>E</td><td>F</td><td>G</td></tr></table>",
        "| A | B | C |\n| --- | --- | --- |\n| D |  |  |\n| E | F | G |\n",
        3,
    );
}

#[test]
fn should_keep_the_column_of_a_long_rowspan_after_an_overlapping_colspan() {
    assert_all_outputs(
        "<table><tr><td>A</td><td rowspan=5>X</td></tr><tr><td rowspan=2 colspan=2>B</td></tr>\
         <tr><td>C</td><td>D</td></tr><tr><td>E</td><td>F</td></tr></table>",
        "| A | X |  |  |  |\n| --- | --- | --- | --- | --- |\n|  |  | B | |  |\n\
         | C |  |  |  | D |\n| E |  | F |  |  |\n",
        5,
    );
}

#[test]
fn should_let_a_zero_rowspan_push_the_next_cell_in_an_explicit_tbody() {
    assert_all_outputs(
        "<table><tbody><tr><td rowspan=0>A</td><td>B</td></tr><tr><td>C</td></tr></tbody>\
         <tbody><tr><td>D</td><td>E</td></tr></tbody></table>",
        "| A | B |\n| --- | --- |\n|  | C |\n| D | E |\n",
        2,
    );
}

#[test]
fn should_clamp_a_huge_rowspan_to_its_row_group() {
    assert_all_outputs(
        "<table><tbody><tr><td rowspan=4294967295>a</td><td>b</td></tr><tr><td>c</td></tr></tbody>\
         <tbody><tr><td>d</td><td>e</td></tr></tbody></table>",
        "| a | b |\n| --- | --- |\n|  | c |\n| d | e |\n",
        2,
    );
}
