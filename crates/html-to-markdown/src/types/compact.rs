//! Compact arena-backed document structure returned by [`crate::convert_compact`].
//!
//! The structure keeps the layout the collector's walk builds: node text lives inline, rare
//! payloads and attributes sit in side tables, annotations are boxed slices, and a node stores
//! only its parent link rather than an id string, a child vector or an attribute map. Ids and
//! child lists are derived from the indexes and content, so the serialized shape matches
//! [`DocumentStructure`] byte for byte while a paragraph costs a fraction of the public node.

use std::collections::HashMap;

use super::document::{DocumentStructure, TextAnnotation};
use super::structure_pending::PendingPayloads;

#[cfg(feature = "serde")]
use serde::Serialize;

pub use super::structure_pending::CompactNode;

use super::tables::TableData;
use super::warnings::ProcessingWarning;

/// The document tree a conversion collected, in the shape the caller asked for.
pub enum CollectedDocument {
    /// The materialized public tree.
    Full(Option<DocumentStructure>),
    /// The compact arena tree.
    Compact(Option<CompactDocumentStructure>),
}

impl CompactNode {
    /// The index of the parent node, or `None` for a root node.
    #[must_use]
    pub const fn parent(&self) -> Option<u32> {
        self.parent
    }

    /// Inline formatting annotations on this node.
    #[must_use]
    pub fn annotations(&self) -> &[TextAnnotation] {
        self.annotations.as_deref().unwrap_or(&[])
    }
}

/// A document tree in compact arena form.
///
/// Unlike [`DocumentStructure`], nodes do not own an id string, a child vector or an attribute
/// map. [`Self::into_document_structure`] materializes the public tree, and the `Serialize`
/// implementation writes the same JSON shape directly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompactDocumentStructure {
    pub(super) nodes: Vec<CompactNode>,
    pub(super) sides: PendingPayloads,
    pub(super) id_hashes: Vec<u64>,
    pub(super) source_format: Option<String>,
}

impl CompactDocumentStructure {
    /// Build a compact structure from the collector's pending nodes and payload tables.
    pub(super) fn from_parts(nodes: Vec<CompactNode>, sides: PendingPayloads, id_hashes: Vec<u64>) -> Self {
        Self {
            nodes,
            sides,
            id_hashes,
            source_format: Some("html".to_string()),
        }
    }

    /// All nodes in document reading order.
    #[must_use]
    pub fn nodes(&self) -> &[CompactNode] {
        &self.nodes
    }

    /// The number of nodes in the tree.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Whether the tree has no nodes.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// The node at `index`, when in range.
    #[must_use]
    pub fn node(&self, index: u32) -> Option<&CompactNode> {
        self.nodes.get(index as usize)
    }

    /// The indices of `index`'s children in reading order.
    ///
    /// Returns an empty list when `index` is out of range or has no children.
    #[must_use]
    pub fn children(&self, index: u32) -> Vec<u32> {
        if self.node(index).is_none() {
            return Vec::new();
        }
        self.nodes
            .iter()
            .enumerate()
            .filter_map(|(child, node)| (node.parent == Some(index)).then_some(child as u32))
            .collect()
    }

    /// The deterministic id of the node at `index`, when in range.
    #[must_use]
    pub fn node_id(&self, index: u32) -> Option<String> {
        let node = self.node(index)?;
        let digest = *self.id_hashes.get(index as usize)?;
        Some(super::structure_pending::format_id(node.content.id_type(), digest))
    }

    /// The source format of the document, always `Some("html")` for a converted tree.
    #[must_use]
    pub fn source_format(&self) -> Option<&str> {
        self.source_format.as_deref()
    }

    /// The source attributes of the node at `index`, when present.
    #[must_use]
    pub fn attributes(&self, index: u32) -> Option<&HashMap<String, String>> {
        let node = self.node(index)?;
        self.sides.attribute_map(node.attributes?)
    }

    /// Materialize the public [`DocumentStructure`] tree.
    #[must_use]
    pub fn into_document_structure(self) -> DocumentStructure {
        let Self {
            nodes,
            sides,
            id_hashes,
            source_format,
        } = self;
        DocumentStructure {
            nodes: sides.materialize_hashed(nodes, id_hashes),
            source_format,
        }
    }
}

/// The result of [`crate::convert_compact`], carrying the same fields as
/// [`crate::ConversionResult`] with a compact document tree.
#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(Serialize))]
pub struct CompactConversion {
    /// Converted text output in the selected format: Markdown, Djot, or plain text.
    pub content: Option<String>,

    /// Compact structured document tree, populated when
    /// [`crate::ConversionOptions::include_document_structure`] is `true`.
    pub document: Option<CompactDocumentStructure>,

    /// Extracted HTML metadata (title, OG, links, images, structured data).
    #[cfg(feature = "metadata")]
    pub metadata: crate::metadata::HtmlMetadata,

    /// Extracted tables with structured cell data and markdown representation.
    pub tables: Vec<TableData>,

    /// Extracted inline images from data URIs and SVGs.
    #[cfg(feature = "inline-images")]
    #[cfg_attr(feature = "serde", serde(skip))]
    pub images: Vec<crate::inline_images::InlineImage>,

    /// Non-fatal processing warnings.
    pub warnings: Vec<ProcessingWarning>,
}

#[cfg(feature = "serde")]
mod serialize {
    use std::fmt;

    use serde::ser::{Serialize, SerializeSeq, SerializeStruct, Serializer};

    use super::{CompactDocumentStructure, CompactNode, TextAnnotation};
    use crate::types::structure_pending::{PendingContent, PendingPayloads};

    impl Serialize for CompactDocumentStructure {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            let children = ChildrenIndex::new(&self.nodes);
            let field_count = 1 + usize::from(self.source_format.is_some());
            let mut state = serializer.serialize_struct("DocumentStructure", field_count)?;
            state.serialize_field(
                "nodes",
                &NodesView {
                    document: self,
                    children: &children,
                },
            )?;
            if let Some(source_format) = &self.source_format {
                state.serialize_field("source_format", source_format)?;
            }
            state.end()
        }
    }

    struct NodesView<'a> {
        document: &'a CompactDocumentStructure,
        children: &'a ChildrenIndex,
    }

    impl Serialize for NodesView<'_> {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            let mut sequence = serializer.serialize_seq(Some(self.document.nodes.len()))?;
            for index in 0..self.document.nodes.len() {
                sequence.serialize_element(&NodeView {
                    document: self.document,
                    children: self.children,
                    index,
                })?;
            }
            sequence.end()
        }
    }

    struct NodeView<'a> {
        document: &'a CompactDocumentStructure,
        children: &'a ChildrenIndex,
        index: usize,
    }

    impl Serialize for NodeView<'_> {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            let node = &self.document.nodes[self.index];
            let children = self.children.get(self.index);
            let annotations: &[TextAnnotation] = node.annotations();
            let attributes = node
                .attributes
                .and_then(|index| self.document.sides.attribute_map(index));
            let field_count = 2
                + usize::from(node.parent.is_some())
                + usize::from(!children.is_empty())
                + usize::from(!annotations.is_empty())
                + usize::from(attributes.is_some());
            let mut state = serializer.serialize_struct("DocumentNode", field_count)?;
            state.serialize_field(
                "id",
                &NodeId {
                    node_type: node.content.id_type(),
                    digest: self.document.id_hashes[self.index],
                },
            )?;
            state.serialize_field(
                "content",
                &ContentView {
                    content: &node.content,
                    sides: &self.document.sides,
                },
            )?;
            if let Some(parent) = node.parent {
                state.serialize_field("parent", &parent)?;
            }
            if !children.is_empty() {
                state.serialize_field("children", children)?;
            }
            if !annotations.is_empty() {
                state.serialize_field("annotations", annotations)?;
            }
            if let Some(attributes) = attributes {
                state.serialize_field("attributes", attributes)?;
            }
            state.end()
        }
    }

    struct NodeId {
        node_type: &'static str,
        digest: u64,
    }

    impl fmt::Display for NodeId {
        fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(formatter, "{}-{:016x}", self.node_type, self.digest)
        }
    }

    impl Serialize for NodeId {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            serializer.collect_str(self)
        }
    }

    struct ContentView<'a> {
        content: &'a PendingContent,
        sides: &'a PendingPayloads,
    }

    impl Serialize for ContentView<'_> {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            match self.content {
                PendingContent::Group { level, text } => {
                    let mut state = serializer.serialize_struct("NodeContent", 4)?;
                    state.serialize_field("node_type", "group")?;
                    state.serialize_field("label", text)?;
                    state.serialize_field("heading_level", level)?;
                    state.serialize_field("heading_text", text)?;
                    state.end()
                }
                PendingContent::Heading { level, text } => {
                    let mut state = serializer.serialize_struct("NodeContent", 3)?;
                    state.serialize_field("node_type", "heading")?;
                    state.serialize_field("level", level)?;
                    state.serialize_field("text", text)?;
                    state.end()
                }
                PendingContent::Paragraph { text } => {
                    let mut state = serializer.serialize_struct("NodeContent", 2)?;
                    state.serialize_field("node_type", "paragraph")?;
                    state.serialize_field("text", text)?;
                    state.end()
                }
                PendingContent::List { ordered } => {
                    let mut state = serializer.serialize_struct("NodeContent", 2)?;
                    state.serialize_field("node_type", "list")?;
                    state.serialize_field("ordered", ordered)?;
                    state.end()
                }
                PendingContent::ListItem { text } => {
                    let mut state = serializer.serialize_struct("NodeContent", 2)?;
                    state.serialize_field("node_type", "list_item")?;
                    state.serialize_field("text", text)?;
                    state.end()
                }
                PendingContent::Table { grid, .. } => {
                    let mut state = serializer.serialize_struct("NodeContent", 2)?;
                    state.serialize_field("node_type", "table")?;
                    state.serialize_field("grid", self.sides.grid(*grid))?;
                    state.end()
                }
                PendingContent::Image {
                    description,
                    src,
                    image_index,
                } => serialize_image(serializer, self.sides, *description, *src, *image_index),
                PendingContent::Code { text, language } => serialize_code(serializer, self.sides, text, *language),
                PendingContent::Quote => {
                    let mut state = serializer.serialize_struct("NodeContent", 1)?;
                    state.serialize_field("node_type", "quote")?;
                    state.end()
                }
                PendingContent::Formula { mathml, text, display } => {
                    let mut state = serializer.serialize_struct("NodeContent", 4)?;
                    state.serialize_field("node_type", "formula")?;
                    state.serialize_field("mathml", self.sides.string(*mathml))?;
                    state.serialize_field("text", text)?;
                    state.serialize_field("display", display)?;
                    state.end()
                }
                PendingContent::RawBlock { format, content } => {
                    let mut state = serializer.serialize_struct("NodeContent", 3)?;
                    state.serialize_field("node_type", "raw_block")?;
                    state.serialize_field("format", self.sides.string(*format))?;
                    state.serialize_field("content", self.sides.string(*content))?;
                    state.end()
                }
            }
        }
    }

    fn serialize_image<S: Serializer>(
        serializer: S,
        sides: &PendingPayloads,
        description: Option<u32>,
        src: Option<u32>,
        image_index: Option<u32>,
    ) -> Result<S::Ok, S::Error> {
        let description = description.map(|index| sides.string(index));
        let src = src.map(|index| sides.string(index));
        let field_count =
            1 + usize::from(description.is_some()) + usize::from(src.is_some()) + usize::from(image_index.is_some());
        let mut state = serializer.serialize_struct("NodeContent", field_count)?;
        state.serialize_field("node_type", "image")?;
        if let Some(description) = description {
            state.serialize_field("description", description)?;
        }
        if let Some(src) = src {
            state.serialize_field("src", src)?;
        }
        if let Some(image_index) = image_index {
            state.serialize_field("image_index", &image_index)?;
        }
        state.end()
    }

    fn serialize_code<S: Serializer>(
        serializer: S,
        sides: &PendingPayloads,
        text: &str,
        language: Option<u32>,
    ) -> Result<S::Ok, S::Error> {
        let language = language.map(|index| sides.string(index));
        let field_count = 2 + usize::from(language.is_some());
        let mut state = serializer.serialize_struct("NodeContent", field_count)?;
        state.serialize_field("node_type", "code")?;
        state.serialize_field("text", text)?;
        if let Some(language) = language {
            state.serialize_field("language", language)?;
        }
        state.end()
    }

    /// Children of all nodes in `DocumentStructure` order, stored as a compressed sparse row.
    struct ChildrenIndex {
        offsets: Vec<u32>,
        values: Vec<u32>,
    }

    impl ChildrenIndex {
        fn new(nodes: &[CompactNode]) -> Self {
            let mut counts = vec![0u32; nodes.len()];
            for node in nodes {
                if let Some(parent) = node.parent
                    && let Some(count) = counts.get_mut(parent as usize)
                {
                    *count += 1;
                }
            }
            let mut offsets = Vec::with_capacity(nodes.len() + 1);
            let mut total = 0u32;
            offsets.push(0);
            for count in counts {
                total += count;
                offsets.push(total);
            }
            let mut values = vec![0u32; total as usize];
            let mut cursors = offsets[..nodes.len()].to_vec();
            for (child, node) in nodes.iter().enumerate() {
                if let Some(parent) = node.parent
                    && let Some(cursor) = cursors.get_mut(parent as usize)
                {
                    values[*cursor as usize] = child as u32;
                    *cursor += 1;
                }
            }
            Self { offsets, values }
        }

        fn get(&self, index: usize) -> &[u32] {
            let start = self.offsets[index] as usize;
            let end = self.offsets[index + 1] as usize;
            &self.values[start..end]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert_api::{convert, convert_compact};
    use crate::options::ConversionOptions;

    const HTML: &str = include_str!("../../tests/fixtures/regressions/document_structure_json_shape.html");

    #[test]
    fn into_document_structure_round_trips_to_convert_tree() {
        let options = ConversionOptions {
            include_document_structure: true,
            ..ConversionOptions::default()
        };
        let full = convert(HTML, Some(options.clone()))
            .expect("full conversion should succeed")
            .document
            .expect("full conversion should collect the tree");
        let compact_result = convert_compact(HTML, Some(options)).expect("compact conversion should succeed");
        let compact = compact_result
            .document
            .as_ref()
            .expect("compact conversion should collect the tree");

        assert_eq!(compact.len(), full.nodes.len());
        assert_eq!(compact.source_format(), full.source_format.as_deref());
        assert_eq!(compact.node_id(0).as_deref(), Some(full.nodes[0].id.as_str()));
        assert_eq!(compact.children(0), full.nodes[0].children);
        assert_eq!(compact.node(1).and_then(CompactNode::parent), full.nodes[1].parent);
        assert_eq!(
            compact.node(2).map_or(&[][..], CompactNode::annotations),
            full.nodes[2].annotations.as_slice()
        );
        assert_eq!(compact.attributes(1), full.nodes[1].attributes.as_ref());

        let round_tripped = compact_result
            .document
            .expect("compact document")
            .into_document_structure();
        assert_eq!(round_tripped, full);
    }
}
