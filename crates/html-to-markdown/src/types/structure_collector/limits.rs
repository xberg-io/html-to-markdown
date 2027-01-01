//! The limits on what nested elements add to the document structure.

use super::{StructureCollector, TextCaptureKind};

impl StructureCollector {
    /// Whether one more heading inside the open ones is still listed.
    pub(crate) fn can_list_a_nested_heading(&self) -> bool {
        let open = self
            .text_captures
            .iter()
            .filter(|capture| matches!(capture.kind, TextCaptureKind::Heading))
            .count();
        open < crate::options::conversion::MAX_NESTED_HEADINGS
    }

    /// Whether one more element inside the open ones still adds an annotation.
    pub(super) fn can_annotate_a_nested_element(&self) -> bool {
        let limit = crate::options::conversion::MAX_NESTED_ANNOTATIONS;
        self.element_captures.len() < limit
            || self
                .element_captures
                .iter()
                .filter(|element| element.annotation.is_some())
                .count()
                < limit
    }
}
