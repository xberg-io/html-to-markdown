//! The limits on what nested elements add to the document structure.

use super::StructureCollector;

impl StructureCollector {
    /// Whether one more heading, paragraph or list item inside the open ones is still listed.
    ///
    /// ~keep A suspended capture, the item around a nested list, gets no text and is not counted.
    pub(crate) fn can_list_a_nested_block(&self) -> bool {
        let open = self.text_captures.iter().filter(|capture| !capture.suspended).count();
        open < crate::options::conversion::MAX_NESTED_TEXT_BLOCKS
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
