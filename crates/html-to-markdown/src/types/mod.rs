//! Core types for structured HTML extraction results.
//!
//! These types are aligned with Xberg's `DocumentStructure` model for seamless integration.

mod compact;
mod document;
mod result;
pub mod structure_builder;
pub mod structure_collector;
pub(crate) mod structure_pending;
pub(crate) mod structure_text;
pub(crate) mod table_grid;
mod tables;
mod warnings;

pub(crate) use compact::CollectedDocument;
pub use compact::{CompactConversion, CompactDocumentStructure, CompactNode};
pub use document::{
    AnnotationKind, DocumentNode, DocumentStructure, ImageDimensions, MetadataEntry, NodeContent, TextAnnotation,
};
pub use result::ConversionResult;
pub use structure_builder::build_document_structure;
pub use structure_collector::{StructureCollector, StructureCollectorHandle};
pub use tables::{GridCell, TableData, TableGrid};
pub(crate) use tables::{TableCollector, TableCollectorHandle};
pub use warnings::{ProcessingWarning, WarningKind};

/// Whether `annotations` holds a formula at a zero-length range.
///
/// A paragraph whose only content is a textless formula has no text but still has its MathML,
/// so the callers that drop empty blocks ask this first.
pub(crate) fn carries_a_textless_formula(annotations: &[TextAnnotation]) -> bool {
    annotations
        .iter()
        .any(|annotation| matches!(annotation.kind, AnnotationKind::Formula { .. }))
}
