//! The compact node the structure walk builds, materialized by
//! [`StructureCollector::finish`](super::structure_collector::StructureCollector::finish).
//!
//! A public [`DocumentNode`] carries an owned id string, a children vector, an annotation vector
//! and an attribute map, which costs about 250 bytes for every paragraph of a million-paragraph
//! page. The walk needs none of that until the conversion returns: the id is derived from the
//! node's content and index, the children follow from the parent links, and the annotations and
//! attributes are absent on almost every node. Keeping the node in this shape until the end is
//! what removes the tree from the peak the walk reaches beside the DOM.

use std::collections::HashMap;

use super::document::{DocumentNode, NodeContent, TextAnnotation};
use super::tables::TableGrid;

/// One node while the walk builds it.
pub(super) struct PendingNode {
    pub(super) content: PendingContent,
    pub(super) parent: Option<u32>,
    pub(super) annotations: Option<Box<[TextAnnotation]>>,
    /// Index into the collector's attribute maps, or `None`.
    pub(super) attributes: Option<u32>,
}

/// A node's content, with the payloads that only a few nodes hold moved to the collector's side
/// tables: a language, a MathML source, a raw block or an image address costs a string on every
/// node when it lives inline, and a table's grid is large enough to decide the enum's size.
pub(super) enum PendingContent {
    Group {
        level: u8,
        text: String,
    },
    Heading {
        level: u8,
        text: String,
    },
    Paragraph {
        text: String,
    },
    List {
        ordered: bool,
    },
    ListItem {
        text: String,
    },
    Table {
        grid: u32,
        seed: TableIdSeed,
    },
    Image {
        description: Option<u32>,
        src: Option<u32>,
        image_index: Option<u32>,
    },
    Code {
        text: String,
        language: Option<u32>,
    },
    Quote,
    Formula {
        mathml: u32,
        text: String,
        display: bool,
    },
    RawBlock {
        format: u32,
        content: u32,
    },
}

/// Which text a table node's id hashes.
///
/// A table is opened before its grid is known, so [`begin_table`] hashes the empty string while
/// [`push_table_data`] hashes the row count; the seed keeps the id the node was created with.
///
/// [`begin_table`]: super::structure_collector::StructureCollector::begin_table
/// [`push_table_data`]: super::structure_collector::StructureCollector::push_table_data
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TableIdSeed {
    Empty,
    Rows,
}

/// The payloads that pending nodes refer to by index.
///
/// Only a few nodes hold a language, a MathML source, a raw block, an image address, a table grid
/// or an attribute map; a side table keeps those bytes off every other node.
pub(super) struct PendingPayloads {
    strings: Vec<String>,
    grids: Vec<TableGrid>,
    attributes: Vec<HashMap<String, String>>,
}

impl Default for PendingPayloads {
    fn default() -> Self {
        Self::new()
    }
}

impl PendingPayloads {
    /// An empty set of payload tables.
    pub(super) const fn new() -> Self {
        Self {
            strings: Vec::new(),
            grids: Vec::new(),
            attributes: Vec::new(),
        }
    }

    /// Reserve an empty grid and return its index, for a table whose grid is set later.
    pub(super) fn push_default_grid(&mut self) -> u32 {
        let index = self.grids.len() as u32;
        self.grids.push(TableGrid::default());
        index
    }

    /// Replace the grid at `index`.
    pub(super) fn set_grid(&mut self, index: u32, grid: TableGrid) {
        self.grids[index as usize] = grid;
    }

    /// Store an owned string and return its index.
    pub(super) fn push_string(&mut self, value: &str) -> u32 {
        let index = self.strings.len() as u32;
        self.strings.push(value.to_string());
        index
    }

    /// Store a table grid and return its index.
    pub(super) fn push_grid(&mut self, grid: TableGrid) -> u32 {
        let index = self.grids.len() as u32;
        self.grids.push(grid);
        index
    }

    /// Store an attribute map and return its index.
    pub(super) fn push_attributes(&mut self, attributes: HashMap<String, String>) -> u32 {
        let index = self.attributes.len() as u32;
        self.attributes.push(attributes);
        index
    }

    /// Turn the pending nodes into the public [`DocumentNode`] list.
    ///
    /// The id, the child list and the public layout exist only here: each node's id is hashed
    /// from its content and its index, and a node is a child of the parent it records. The walk
    /// appends a node only after its parent and appends every child in index order, so one pass
    /// over the list reproduces the order the old per-node child vectors held.
    pub(super) fn materialize(mut self, pending: Vec<PendingNode>) -> Vec<DocumentNode> {
        let mut nodes = Vec::with_capacity(pending.len());
        for (index, node) in pending.into_iter().enumerate() {
            let id = node.content.id(index as u32, &self.strings, &self.grids);
            let parent = node.parent;
            nodes.push(DocumentNode {
                id,
                content: node.content.into_content(&mut self.strings, &mut self.grids),
                parent,
                children: Vec::new(),
                annotations: node.annotations.map_or_else(Vec::new, Vec::from),
                attributes: node
                    .attributes
                    .map(|index| std::mem::take(&mut self.attributes[index as usize])),
            });
            if let Some(parent) = parent {
                nodes[parent as usize].children.push(index as u32);
            }
        }
        nodes
    }
}

/// Compact the inline annotations of a node, leaving the absent case free of an allocation.
pub(super) fn compact_annotations(annotations: Vec<TextAnnotation>) -> Option<Box<[TextAnnotation]>> {
    (!annotations.is_empty()).then(|| annotations.into_boxed_slice())
}

/// Generate a deterministic node ID: `"{node_type}-{hash:016x}"`.
///
/// Hashes `(node_type, text[..64], index)` with `DefaultHasher`.
fn generate_id(node_type: &str, text: &str, index: u32) -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    let mut hasher = DefaultHasher::new();
    node_type.hash(&mut hasher);
    let end = crate::converter::utility::content::floor_char_boundary(text, text.len().min(64));
    text[..end].hash(&mut hasher);
    index.hash(&mut hasher);
    let digest = hasher.finish();
    format!("{node_type}-{digest:016x}")
}

impl PendingContent {
    /// The id the materialized node carries: the type, the text the per-node path hashed, and
    /// the node's index.
    fn id(&self, index: u32, strings: &[String], grids: &[TableGrid]) -> String {
        match self {
            Self::Group { text, .. } => generate_id("group", text, index),
            Self::Heading { text, .. } => generate_id("heading", text, index),
            Self::Paragraph { text } => generate_id("paragraph", text, index),
            Self::List { ordered } => generate_id("list", if *ordered { "ordered" } else { "unordered" }, index),
            Self::ListItem { text } => generate_id("list_item", text, index),
            Self::Table { grid, seed } => {
                let rows;
                let text = match seed {
                    TableIdSeed::Empty => "",
                    TableIdSeed::Rows => {
                        rows = grids[*grid as usize].rows.to_string();
                        rows.as_str()
                    }
                };
                generate_id("table", text, index)
            }
            Self::Image { src, .. } => {
                generate_id("image", src.map_or("img", |src| strings[src as usize].as_str()), index)
            }
            Self::Code { text, .. } => generate_id("code", text, index),
            Self::Quote => generate_id("quote", "blockquote", index),
            Self::Formula { text, .. } => generate_id("formula", text, index),
            Self::RawBlock { format, .. } => generate_id("raw_block", strings[*format as usize].as_str(), index),
        }
    }

    /// Build the public content, moving the payloads the walk kept in the side tables.
    fn into_content(self, strings: &mut [String], grids: &mut [TableGrid]) -> NodeContent {
        match self {
            Self::Group { level, text } => NodeContent::Group {
                label: Some(text.clone()),
                heading_level: Some(level),
                heading_text: Some(text),
            },
            Self::Heading { level, text } => NodeContent::Heading { level, text },
            Self::Paragraph { text } => NodeContent::Paragraph { text },
            Self::List { ordered } => NodeContent::List { ordered },
            Self::ListItem { text } => NodeContent::ListItem { text },
            Self::Table { grid, .. } => NodeContent::Table {
                grid: std::mem::take(&mut grids[grid as usize]),
            },
            Self::Image {
                description,
                src,
                image_index,
            } => NodeContent::Image {
                description: description.map(|description| std::mem::take(&mut strings[description as usize])),
                src: src.map(|src| std::mem::take(&mut strings[src as usize])),
                image_index,
            },
            Self::Code { text, language } => NodeContent::Code {
                text,
                language: language.map(|language| std::mem::take(&mut strings[language as usize])),
            },
            Self::Quote => NodeContent::Quote,
            Self::Formula { mathml, text, display } => NodeContent::Formula {
                mathml: std::mem::take(&mut strings[mathml as usize]),
                text,
                display,
            },
            Self::RawBlock { format, content } => NodeContent::RawBlock {
                format: std::mem::take(&mut strings[format as usize]),
                content: std::mem::take(&mut strings[content as usize]),
            },
        }
    }
}
