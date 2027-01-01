//! Table grid layout shared by the conversion-time collector and the standalone builder.
//!
//! Both structure paths used to place cells with their own naive column counter, so they
//! disagreed about a rowspan from an earlier row and about which cells are headers. The layout
//! here is the single answer: it reads the table's rows in the order the HTML table model
//! defines, fills `columns` around spans, clamps every span to its row group, and classifies
//! header cells.

use std::collections::{HashMap, HashSet};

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
    /// Rows the cell covers, clamped to its row group.
    pub row_span: u32,
    /// Columns the cell covers, clamped to the table.
    pub col_span: u32,
    /// `<th>`, or any cell inside `<thead>`.
    pub is_header: bool,
    /// First row of a table whose first row has no explicit header cell.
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

/// The most columns one table may have: the renderer writes no wider table, so a cell past the
/// last column shares it and a hostile `colspan` cannot size the grid.
const MAX_TABLE_COLS: u32 = 1000;

/// The most rows one cell may span, the limit HTML gives `rowspan`, so a hostile value cannot
/// reach past the table it stands in.
const MAX_ROW_SPAN: u32 = 65534;

/// The filler cells any table may be written with.
const MIN_PADDED_CELLS: usize = 10_000;

/// Past [`MIN_PADDED_CELLS`], the filler cells written for each cell of the table.
const PADDED_CELLS_PER_CELL: usize = 4;

/// Whether a table of `rows` by `cols` needs more filler cells than are written: the padding of
/// missing cells and the extra cells of a `colspan`. `covered` counts the grid positions its
/// `cells` fill.
///
/// ~keep Padding every row to the widest one writes rows times columns cells, so one wide row
/// ~keep above many short rows made the output grow with the square of the input. A `colspan`
/// ~keep writes up to 1000 cells for one.
pub fn has_too_many_missing_cells(rows: usize, cols: usize, cells: usize, covered: usize) -> bool {
    let missing = rows.saturating_mul(cols).saturating_sub(covered);
    let filler = missing.saturating_add(covered.saturating_sub(cells));
    filler > MIN_PADDED_CELLS.max(cells.saturating_mul(PADDED_CELLS_PER_CELL))
}

/// A row, and the row group it belongs to.
struct TableRow {
    handle: NodeHandle,
    /// Rows cannot span across a group boundary: an explicit `<thead>`/`<tbody>`/`<tfoot>`, or
    /// the run of rows that are direct children of the table.
    group: u32,
    /// Whether the row is inside `<thead>`.
    in_thead: bool,
}

/// Place every cell of a table and report its caption.
///
/// `excluded` holds the node ids `exclude_selectors` removed; a table laid out for a conversion
/// passes the conversion's set, and the standalone builder passes none.
#[allow(clippy::trivially_copy_pass_by_ref)]
pub fn layout(tag: &HTMLTag<'_>, parser: &Parser<'_>, excluded: Option<&HashSet<u32>>) -> Option<TableLayout> {
    let rows = collect_rows(tag, parser, excluded);
    let caption = caption(tag, parser, excluded);
    // ~keep A table with a caption but no rows is still a table worth reporting: the caption is
    // ~keep part of the document, and Markdown writes it.
    if rows.is_empty() && caption.is_none() {
        return None;
    }
    let mut cells = Vec::new();
    let cols = place_rows(&rows, parser, excluded, |placed| {
        let is_header = rows[placed.row].in_thead || tag_name(placed.handle, parser) == "th";
        cells.push(PositionedCell {
            handle: placed.handle,
            row: placed.row as u32,
            col: placed.col,
            row_span: placed.row_span,
            col_span: placed.col_span,
            is_header,
            inferred_header: false,
        });
    });

    let rows_count = rows.len() as u32;
    // ~keep The Markdown renderer writes a separator after the first row unless a header cell
    // ~keep gave it one earlier, so "inferred" means the first row and no header cell in it.
    let first_row_has_header = cells.iter().any(|cell| cell.row == 0 && cell.is_header);
    for cell in &mut cells {
        cell.col_span = cell.col_span.min(cols.saturating_sub(cell.col)).max(1);
        cell.inferred_header = cell.row == 0 && !first_row_has_header;
    }

    Some(TableLayout {
        rows: rows_count,
        cols,
        cells,
        caption,
    })
}

/// Where one cell lands, before header classification.
struct Placement {
    handle: NodeHandle,
    row: usize,
    col: u32,
    row_span: u32,
    col_span: u32,
    /// The column after the previous cell of the same row.
    previous_end: u32,
}

/// Place the cells of `rows`, report each to `place`, and return the number of columns.
fn place_rows(
    rows: &[TableRow],
    parser: &Parser<'_>,
    excluded: Option<&HashSet<u32>>,
    mut place: impl FnMut(Placement),
) -> u32 {
    let group_ends = row_group_ends(rows);
    // ~keep `columns[col]` is the first row after which `col` is free again. A new row group
    // ~keep resets it: a cell cannot span the boundary, so the group after it starts clean.
    let mut columns: Vec<u32> = Vec::new();
    let mut cols = 0u32;
    let mut current_group = rows.first().map_or(0, |row| row.group);

    for (row_index, row) in rows.iter().enumerate() {
        let row_number = row_index as u32;
        if row.group != current_group {
            columns.clear();
            current_group = row.group;
        }
        let mut col = 0u32;
        for cell_handle in row_cells(row.handle, parser, excluded) {
            let previous_end = col;
            let (col_span, raw_row_span) = spans(cell_handle, parser);
            // ~keep The table stays within MAX_TABLE_COLS columns: a cell past the last one shares
            // ~keep it instead of growing `columns` to whatever the source asks for.
            col = first_free_column(&columns, col, col_span, row_number).min(MAX_TABLE_COLS - 1);
            let row_span = resolve_row_span(group_ends[row_index], row_index, raw_row_span);
            place(Placement {
                handle: cell_handle,
                row: row_index,
                col,
                row_span,
                col_span,
                previous_end,
            });
            // ~keep A cell of one row blocks nothing: the next cell of its row starts after it.
            if row_span > 1 {
                cover(&mut columns, col, col_span, row_number.saturating_add(row_span));
            }
            col = col.saturating_add(col_span).min(MAX_TABLE_COLS);
        }
        cols = cols.max(col);
    }
    cols
}

/// Mark the columns of a cell as occupied until row `covered_until`, keeping a longer cover.
fn cover(columns: &mut Vec<u32>, col: u32, col_span: u32, covered_until: u32) {
    let start = col as usize;
    let end = col.saturating_add(col_span).min(MAX_TABLE_COLS) as usize;
    if columns.len() < end {
        columns.resize(end, 0);
    }
    for column in &mut columns[start..end] {
        *column = (*column).max(covered_until);
    }
}

/// The columns the Markdown renderer writes a table's cells in: the positions [`layout`] reports.
pub struct RenderColumns {
    /// Number of columns, at most [`MAX_TABLE_COLS`].
    pub cols: u32,
    /// Whether the table needs too many filler cells: each cell is then written once, whatever
    /// its `colspan`, and the rows after the first are not padded.
    pub skips_padding: bool,
    /// The column of each cell, by node id, that does not directly follow the cell before it.
    shifted: HashMap<u32, u32>,
}

impl RenderColumns {
    /// The column of `cell`, when the cell before it in its row ends at column `next`.
    pub fn column_of(&self, cell: NodeHandle, next: usize) -> usize {
        self.shifted
            .get(&cell.get_inner())
            .map_or(next, |col| next.max(*col as usize))
    }
}

/// Place the cells the renderer writes.
///
/// `keeps_inert` names the `<template>` and `<noscript>` elements whose rows the renderer writes
/// although [`layout`] does not report them. Each is placed on its own, so that its spans stay
/// inside it and the rows around it keep the positions [`layout`] gives them.
pub fn render_columns(
    tag: &HTMLTag<'_>,
    parser: &Parser<'_>,
    excluded: &HashSet<u32>,
    keeps_inert: impl Fn(NodeHandle) -> bool,
) -> RenderColumns {
    let excluded = Some(excluded);
    let mut columns = RenderColumns {
        cols: 0,
        skips_padding: false,
        shifted: HashMap::new(),
    };
    let (mut row_count, mut cell_count, mut covered) = (0usize, 0usize, 0usize);
    let mut pending = vec![tag];
    while let Some(container) = pending.pop() {
        let rows = collect_rows(container, parser, excluded);
        row_count += rows.len();
        let cols = place_rows(&rows, parser, excluded, |placed| {
            cell_count += 1;
            covered += placed.col_span as usize;
            if placed.col > placed.previous_end {
                columns.shifted.insert(placed.handle.get_inner(), placed.col);
            }
        });
        columns.cols = columns.cols.max(cols);
        pending.extend(inert_children(container, parser, excluded, &keeps_inert));
    }
    columns.skips_padding = has_too_many_missing_cells(row_count, columns.cols as usize, cell_count, covered);
    columns
}

/// The kept inert elements among the children of `tag` and of its row groups.
fn inert_children<'a>(
    tag: &HTMLTag<'_>,
    parser: &'a Parser<'a>,
    excluded: Option<&HashSet<u32>>,
    keeps_inert: &impl Fn(NodeHandle) -> bool,
) -> Vec<&'a HTMLTag<'a>> {
    let mut found = Vec::new();
    let mut pending: Vec<NodeHandle> = tag.children().top().iter().copied().collect();
    while let Some(handle) = pending.pop() {
        if is_excluded(excluded, &handle) {
            continue;
        }
        let Some(Node::Tag(child)) = handle.get(parser) else {
            continue;
        };
        match tag_name(handle, parser).as_str() {
            "thead" | "tbody" | "tfoot" => pending.extend(child.children().top().iter().copied()),
            "template" | "noscript" if keeps_inert(handle) => found.push(child),
            _ => {}
        }
    }
    found
}

/// Whether the table is worth a node: it has rows, or a caption without rows.
pub fn reports_table(tag: &HTMLTag<'_>, parser: &Parser<'_>, excluded: Option<&HashSet<u32>>) -> bool {
    !collect_rows(tag, parser, excluded).is_empty() || caption(tag, parser, excluded).is_some()
}

/// The first column at or after `start` where all `span` columns are free at `row`.
fn first_free_column(columns: &[u32], start: u32, span: u32, row: u32) -> u32 {
    let mut col = start;
    loop {
        let end = (col.saturating_add(span) as usize).min(columns.len());
        let occupied = (col as usize..end).find(|&column| columns[column] > row);
        // ~keep No window that holds an occupied column is free, so the search resumes after it
        // ~keep and reads each column once.
        match occupied {
            Some(column) => col = column as u32 + 1,
            None => return col,
        }
    }
}

/// For each row, one past the last row of the run that shares its group.
///
/// The scan runs once per group rather than once per cell, so a tall table stays linear.
fn row_group_ends(rows: &[TableRow]) -> Vec<usize> {
    let mut ends = vec![0; rows.len()];
    let mut start = 0;
    while start < rows.len() {
        let group = rows[start].group;
        let mut end = start + 1;
        while end < rows.len() && rows[end].group == group {
            end += 1;
        }
        ends[start..end].fill(end);
        start = end;
    }
    ends
}

/// The rows a cell starting at `row_index` covers.
///
/// `rowspan="0"` means the rest of the cell's row group; any other value is clamped to the rows
/// that remain in that group, because a cell cannot span a group boundary.
fn resolve_row_span(group_end: usize, row_index: usize, raw_row_span: u32) -> u32 {
    let remaining_in_group = (group_end - row_index) as u32;
    if raw_row_span == 0 {
        remaining_in_group
    } else {
        raw_row_span.min(remaining_in_group).max(1)
    }
}

/// The table's rows in the order the HTML table model defines: each section in source order,
/// with `<thead>` first and `<tfoot>` last. Each row carries its group and whether it is in
/// `<thead>`.
fn collect_rows(tag: &HTMLTag<'_>, parser: &Parser<'_>, excluded: Option<&HashSet<u32>>) -> Vec<TableRow> {
    let mut rows = Vec::new();
    let mut next_group = 0u32;
    // ~keep Rows that are direct children of the table form one implicit group.
    let mut implicit_group = None;
    for child in crate::converter::utility::siblings::table_children(tag, parser) {
        if is_excluded(excluded, &child) {
            continue;
        }
        if !matches!(child.get(parser), Some(Node::Tag(_))) {
            continue;
        }
        let name = tag_name(child, parser);
        match name.as_str() {
            "thead" | "tbody" | "tfoot" => {
                let in_thead = name == "thead";
                let group = next_group;
                next_group += 1;
                let Some(Node::Tag(child_tag)) = child.get(parser) else {
                    continue;
                };
                for row_handle in child_tag.children().top() {
                    if is_excluded(excluded, row_handle) {
                        continue;
                    }
                    if tag_name(*row_handle, parser) == "tr" {
                        rows.push(TableRow {
                            handle: *row_handle,
                            group,
                            in_thead,
                        });
                    }
                }
            }
            "tr" | "row" => {
                let group = *implicit_group.get_or_insert_with(|| {
                    next_group += 1;
                    next_group - 1
                });
                rows.push(TableRow {
                    handle: child,
                    group,
                    in_thead: false,
                });
            }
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

/// The cell's `(colspan, rowspan)`.
///
/// `colspan` is at least 1 and at most [`MAX_TABLE_COLS`]; `rowspan` keeps the HTML `0` meaning
/// "the rest of the row group" and is otherwise clamped to [`MAX_ROW_SPAN`].
fn spans(cell_handle: NodeHandle, parser: &Parser<'_>) -> (u32, u32) {
    let Some(Node::Tag(cell)) = cell_handle.get(parser) else {
        return (1, 1);
    };
    let span = |name: &str, zero_means_rest: bool, max: u32| {
        cell.attributes()
            .get(name)
            .flatten()
            .and_then(|value| value.as_utf8_str().parse::<u64>().ok())
            .map_or(1, |value| {
                if zero_means_rest && value == 0 {
                    0
                } else {
                    value.clamp(1, u64::from(max)) as u32
                }
            })
    };
    (
        span("colspan", false, MAX_TABLE_COLS),
        span("rowspan", true, MAX_ROW_SPAN),
    )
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
