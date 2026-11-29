//! Table grid layout shared by the conversion-time collector and the standalone builder.
//!
//! Both structure paths used to place cells with their own naive column counter, so they
//! disagreed about a rowspan from an earlier row and about which cells are headers. The layout
//! here is the single answer: it reads the table's rows in the order the HTML table model
//! defines, fills `columns` around spans, clamps every span to the table, and classifies header
//! cells.

use std::collections::HashSet;

use crate::dom::{HTMLTag, Node, NodeHandle, Parser};

/// A cell placed in the table grid, before its content is rendered.
#[derive(Debug, Clone)]
pub struct PositionedCell {
    /// The cell element.
    pub handle: NodeHandle,
    /// 0-indexed row, in the table's row order.
    pub row: u32,
    /// 0-indexed column of the cell's top-left corner.
    pub col: u32,
    /// Rows the cell covers, clamped to the table.
    pub row_span: u32,
    /// Columns the cell covers, clamped to the table.
    pub col_span: u32,
    /// `<th>`, or any cell inside `<thead>`.
    pub is_header: bool,
    /// First row of a table without an explicit header cell.
    pub inferred_header: bool,
}

/// Where each cell of a table sits, plus the table's caption.
#[derive(Debug)]
pub struct TableLayout {
    /// Number of rows.
    pub rows: u32,
    /// Number of columns.
    pub cols: u32,
    /// Placed cells in document order.
    pub cells: Vec<PositionedCell>,
    /// The table's `<caption>`, when it has one.
    pub caption: Option<NodeHandle>,
}

/// Spans larger than this are clamped, as the table renderer does, so a hostile
/// `rowspan="4294967295"` cannot size the grid.
const MAX_TABLE_COLS: u32 = 1000;

/// Place every cell of a table and report its caption.
///
/// `excluded` holds the node ids `exclude_selectors` removed; a table laid out for a conversion
/// passes the conversion's set, and the standalone builder passes none.
#[allow(clippy::trivially_copy_pass_by_ref)]
pub fn layout(tag: &HTMLTag<'_>, parser: &Parser<'_>, excluded: Option<&HashSet<u32>>) -> Option<TableLayout> {
    let rows = collect_rows(tag, parser, excluded);
    if rows.is_empty() {
        return None;
    }

    let mut cells = Vec::new();
    let mut columns: Vec<u32> = Vec::new();
    let mut cols = 0u32;

    for (row_index, (row_handle, in_thead)) in rows.iter().enumerate() {
        let row = row_index as u32;
        let mut col = 0u32;
        for cell_handle in row_cells(*row_handle, parser, excluded) {
            while columns
                .get(col as usize)
                .is_some_and(|covered_until| *covered_until > row)
            {
                col += 1;
            }
            let (col_span, row_span) = spans(cell_handle, parser);
            let is_header = *in_thead || tag_name(cell_handle, parser) == "th";
            cells.push(PositionedCell {
                handle: cell_handle,
                row,
                col,
                row_span,
                col_span,
                is_header,
                inferred_header: false,
            });
            let covered_until = row.saturating_add(row_span);
            for column in col..col.saturating_add(col_span) {
                let index = column as usize;
                if columns.len() <= index {
                    columns.resize(index + 1, 0);
                }
                columns[index] = columns[index].max(covered_until);
            }
            col = col.saturating_add(col_span);
        }
        cols = cols.max(col);
    }

    let rows_count = rows.len() as u32;
    // ~keep The Markdown renderer writes a separator after the first row unless a header cell
    // ~keep gave it one earlier, so "inferred" means the first row and no header cell in it.
    let first_row_has_header = cells.iter().any(|cell| cell.row == 0 && cell.is_header);
    for cell in &mut cells {
        cell.row_span = cell.row_span.min(rows_count.saturating_sub(cell.row)).max(1);
        cell.col_span = cell.col_span.min(cols.saturating_sub(cell.col)).max(1);
        cell.inferred_header = cell.row == 0 && !first_row_has_header;
    }

    Some(TableLayout {
        rows: rows_count,
        cols,
        cells,
        caption: caption(tag, parser, excluded),
    })
}

/// Whether the table has any row, using the same row discovery as [`layout`].
pub fn has_rows(tag: &HTMLTag<'_>, parser: &Parser<'_>, excluded: Option<&HashSet<u32>>) -> bool {
    !collect_rows(tag, parser, excluded).is_empty()
}

/// The table's rows in the order the HTML table model defines: each section in source order,
/// with `<thead>` first and `<tfoot>` last. Each row carries whether it belongs to `<thead>`.
fn collect_rows(tag: &HTMLTag<'_>, parser: &Parser<'_>, excluded: Option<&HashSet<u32>>) -> Vec<(NodeHandle, bool)> {
    let mut rows = Vec::new();
    for child in crate::converter::utility::siblings::table_children(tag, parser) {
        if is_excluded(excluded, &child) {
            continue;
        }
        let Some(Node::Tag(child_tag)) = child.get(parser) else {
            continue;
        };
        let name = tag_name(child, parser);
        match name.as_str() {
            "thead" | "tbody" | "tfoot" => {
                let in_thead = name == "thead";
                for row_handle in child_tag.children().top() {
                    if is_excluded(excluded, row_handle) {
                        continue;
                    }
                    if tag_name(*row_handle, parser) == "tr" {
                        rows.push((*row_handle, in_thead));
                    }
                }
            }
            "tr" | "row" => rows.push((child, false)),
            _ => {}
        }
    }
    rows
}

/// The `td`/`th` children of a row, in source order.
fn row_cells(row_handle: NodeHandle, parser: &Parser<'_>, excluded: Option<&HashSet<u32>>) -> Vec<NodeHandle> {
    let Some(Node::Tag(row)) = row_handle.get(parser) else {
        return Vec::new();
    };
    row.children()
        .top()
        .iter()
        .filter(|handle| !is_excluded(excluded, handle))
        .filter(|handle| matches!(tag_name(**handle, parser).as_str(), "td" | "th" | "cell"))
        .copied()
        .collect()
}

/// The table's `<caption>`, when present and not excluded.
fn caption(tag: &HTMLTag<'_>, parser: &Parser<'_>, excluded: Option<&HashSet<u32>>) -> Option<NodeHandle> {
    tag.children()
        .top()
        .iter()
        .find(|handle| !is_excluded(excluded, handle) && tag_name(**handle, parser) == "caption")
        .copied()
}

/// The cell's `(colspan, rowspan)`, each at least 1 and at most [`MAX_TABLE_COLS`].
fn spans(cell_handle: NodeHandle, parser: &Parser<'_>) -> (u32, u32) {
    let Some(Node::Tag(cell)) = cell_handle.get(parser) else {
        return (1, 1);
    };
    let span = |name: &str| {
        cell.attributes()
            .get(name)
            .flatten()
            .and_then(|value| value.as_utf8_str().parse::<u32>().ok())
            .map_or(1, |value| value.clamp(1, MAX_TABLE_COLS))
    };
    (span("colspan"), span("rowspan"))
}

fn tag_name(handle: NodeHandle, parser: &Parser<'_>) -> String {
    match handle.get(parser) {
        Some(Node::Tag(tag)) => tag.name().as_utf8_str().to_ascii_lowercase(),
        _ => String::new(),
    }
}

fn is_excluded(excluded: Option<&HashSet<u32>>, handle: &NodeHandle) -> bool {
    excluded.is_some_and(|excluded| excluded.contains(&handle.get_inner()))
}
