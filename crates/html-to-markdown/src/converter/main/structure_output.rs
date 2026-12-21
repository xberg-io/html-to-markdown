//! Finishing the structure collector into the document tree the caller requested.

use crate::types::TableCollectorHandle;
use crate::types::structure_collector::StructureCollectorHandle;

/// Consume the structure collector and return the collected document tree and extracted
/// `TableData` entries. Returns an empty tree and `vec![]` when no collector was provided.
pub(super) fn finish_structure_collector(
    sc: Option<StructureCollectorHandle>,
    compact: bool,
) -> (crate::types::CollectedDocument, Vec<crate::types::TableData>) {
    let Some(collector) = sc.and_then(|rc| std::rc::Rc::try_unwrap(rc).ok()) else {
        let document = if compact {
            crate::types::CollectedDocument::Compact(None)
        } else {
            crate::types::CollectedDocument::Full(None)
        };
        return (document, Vec::new());
    };
    let collector = collector.into_inner();
    if compact {
        let (doc, tables) = collector.finish_compact();
        (crate::types::CollectedDocument::Compact(Some(doc)), tables)
    } else {
        let (doc, tables) = collector.finish();
        (crate::types::CollectedDocument::Full(Some(doc)), tables)
    }
}

/// Consume the tables-only collector when no structure collector collected tables.
pub(super) fn finish_table_collector(
    tc: Option<TableCollectorHandle>,
    structure_tables: Vec<crate::types::TableData>,
) -> Vec<crate::types::TableData> {
    let Some(collector) = tc.and_then(|rc| std::rc::Rc::try_unwrap(rc).ok()) else {
        return structure_tables;
    };
    collector.into_inner().finish()
}
