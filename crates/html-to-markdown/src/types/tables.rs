//! Structured table types aligned with Xberg's `TableGrid`.

use super::document::TextAnnotation;

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

/// A structured table grid with cell-level data including spans.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct TableGrid {
    /// Number of rows.
    #[cfg_attr(feature = "serde", serde(default))]
    pub rows: u32,
    /// Number of columns.
    #[cfg_attr(feature = "serde", serde(default))]
    pub cols: u32,
    /// All cells in the table as a flat, sparse list.
    ///
    /// The list is ordered by `(row, col)` but is **not** a dense `rows × cols` matrix: cells
    /// that are covered by a spanning cell (via `row_span > 1` or `col_span > 1`) do not appear
    /// in the list. Only the top-left "origin" cell of a span is present, with its `row_span`
    /// and `col_span` fields set accordingly.
    ///
    /// To reconstruct the full visual grid, iterate over all cells and mark the rectangular
    /// region `[row .. row+row_span, col .. col+col_span]` as occupied by that cell. Any
    /// `(row, col)` position that is not the origin of any cell is covered by a span from an
    /// earlier cell.
    ///
    /// The length of this vec is `≤ rows * cols`. An empty table (`rows == 0 || cols == 0`)
    /// produces an empty vec.
    #[cfg_attr(feature = "serde", serde(default))]
    pub cells: Vec<GridCell>,
    /// The table's `<caption>` text, with the inline markup rendered away.
    ///
    /// `None` when the table has no caption, or when the caption is empty.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "Option::is_none"))]
    pub caption: Option<String>,
    /// Inline annotations within [`Self::caption`], as byte offsets into that text.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "Vec::is_empty"))]
    pub caption_annotations: Vec<TextAnnotation>,
}

/// A single cell in a table grid.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct GridCell {
    /// The cell's rendered content, in the conversion's [`crate::OutputFormat`].
    ///
    /// Markdown and Djot output render the cell as that format and flatten a nested table's rows
    /// here, because a table cell cannot nest a table. Plain output renders the plain text, so a
    /// nested table's text is absent from it, as it is from [`Self::text`].
    pub content: String,
    /// 0-indexed row position.
    pub row: u32,
    /// 0-indexed column position.
    pub col: u32,
    /// Number of rows this cell spans (default 1), clamped to the table.
    #[cfg_attr(feature = "serde", serde(default = "default_span"))]
    pub row_span: u32,
    /// Number of columns this cell spans (default 1), clamped to the table.
    #[cfg_attr(feature = "serde", serde(default = "default_span"))]
    pub col_span: u32,
    /// Whether this is a header cell: a `<th>`, or a cell inside `<thead>`.
    #[cfg_attr(feature = "serde", serde(default))]
    pub is_header: bool,
    /// Whether the Markdown rendering uses this cell's row as the table's header row without an
    /// explicit header cell in it.
    ///
    /// A first row with no `<th>` still renders as the Markdown header row even when a later row
    /// holds one; this is that inference, reported separately from [`Self::is_header`], which
    /// stays false for a `<td>`.
    #[cfg_attr(feature = "serde", serde(default))]
    pub inferred_header: bool,
    /// The cell's plain text, with the inline markup rendered away.
    ///
    /// A `<br>` is a `\n`. Only the cell's own text appears: a nested table's text belongs to
    /// that table's grid, not to the cell that holds it.
    #[cfg_attr(feature = "serde", serde(default))]
    pub text: String,
    /// Inline annotations within [`Self::text`], as byte offsets into that text.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "Vec::is_empty"))]
    pub annotations: Vec<TextAnnotation>,
}

#[cfg(feature = "serde")]
const fn default_span() -> u32 {
    1
}

/// A top-level extracted table with both structured data and markdown representation.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct TableData {
    /// The structured table grid.
    pub grid: TableGrid,
    /// The markdown rendering of this table.
    pub markdown: String,
}
