//! A mutable DOM with source offsets, built on the `astral_html` token stream.

use std::borrow::Cow;

/// CSS selectors over a parsed document.
pub mod queryselector;
mod stream;
mod util;
pub use queryselector::Selector;

/// The index of a node in the parser's node list.
pub type InnerNodeHandle = u32;

const VOID: [&str; 15] = [
    "area", "base", "br", "col", "embed", "hr", "img", "input", "keygen", "link", "meta", "param", "source", "track",
    "wbr",
];

/// A byte string that borrows from the source or owns an edited value.
#[derive(Debug, Clone, Default, Eq)]
pub struct Bytes<'a>(Cow<'a, [u8]>);

/// The error of [`Bytes::set`].
#[derive(Debug)]
pub enum SetBytesError {
    /// The value is too long to store.
    LengthOverflow,
}

impl Bytes<'_> {
    /// Returns an empty byte string.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
    /// Returns the bytes as text, with invalid UTF-8 replaced.
    #[must_use]
    pub fn as_utf8_str(&self) -> Cow<'_, str> {
        String::from_utf8_lossy(&self.0)
    }
    /// Returns the bytes as text, or `None` if they are not valid UTF-8.
    #[must_use]
    pub fn try_as_utf8_str(&self) -> Option<&str> {
        std::str::from_utf8(&self.0).ok()
    }
    /// Returns the raw bytes.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
    /// Returns a pointer to the first byte.
    #[must_use]
    pub fn as_ptr(&self) -> *const u8 {
        self.0.as_ptr()
    }
    /// Replaces the bytes with an owned value.
    pub fn set<B: Into<Vec<u8>>>(&mut self, data: B) -> Result<Option<Box<[u8]>>, SetBytesError> {
        self.0 = Cow::Owned(data.into());
        Ok(None)
    }
}

impl std::hash::Hash for Bytes<'_> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}
impl PartialEq for Bytes<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}
impl PartialEq<str> for Bytes<'_> {
    fn eq(&self, other: &str) -> bool {
        self.as_bytes() == other.as_bytes()
    }
}
impl PartialEq<&str> for Bytes<'_> {
    fn eq(&self, other: &&str) -> bool {
        self.as_bytes() == other.as_bytes()
    }
}
impl PartialEq<[u8]> for Bytes<'_> {
    fn eq(&self, other: &[u8]) -> bool {
        self.as_bytes() == other
    }
}
impl PartialEq<&[u8]> for Bytes<'_> {
    fn eq(&self, other: &&[u8]) -> bool {
        self.as_bytes() == *other
    }
}
impl<'a> From<&'a str> for Bytes<'a> {
    fn from(value: &'a str) -> Self {
        Self(Cow::Borrowed(value.as_bytes()))
    }
}
impl<'a> From<&'a [u8]> for Bytes<'a> {
    fn from(value: &'a [u8]) -> Self {
        Self(Cow::Borrowed(value))
    }
}
impl TryFrom<String> for Bytes<'static> {
    type Error = SetBytesError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Ok(Self(Cow::Owned(value.into_bytes())))
    }
}

/// Options of [`parse`]. It holds none.
#[derive(Debug, Clone, Copy, Default)]
pub struct ParserOptions;
impl ParserOptions {
    /// Returns the default options.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

/// The error of [`parse`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseError {
    /// The input is longer than `u32::MAX` bytes.
    InvalidLength,
}
impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the input length exceeds the capacity of the parser")
    }
}
impl std::error::Error for ParseError {}

/// A handle to a node in a [`Parser`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeHandle(u32);
impl NodeHandle {
    /// Returns the handle of the node at this index.
    #[must_use]
    pub const fn new(node: u32) -> Self {
        Self(node)
    }
    /// Returns the node this handle points to.
    #[must_use]
    pub fn get<'p, 'buf>(&self, parser: &'p Parser<'buf>) -> Option<&'p Node<'buf>> {
        parser.tags.get(self.0 as usize)
    }
    /// Returns the node this handle points to, for an edit.
    pub fn get_mut<'p, 'buf>(&self, parser: &'p mut Parser<'buf>) -> Option<&'p mut Node<'buf>> {
        parser.tags.get_mut(self.0 as usize)
    }
    /// Returns the index of the node.
    #[must_use]
    pub const fn get_inner(&self) -> u32 {
        self.0
    }
}

/// The direct children of an element.
pub type RawChildren = smallvec::SmallVec<[NodeHandle; 4]>;

/// The attributes of an element, in source order.
///
/// Stored only when the element has attributes: most elements have none, and an always-present
/// `Vec` costs 24 bytes on every node of the document.
#[derive(Debug, Clone)]
pub struct Attributes<'a> {
    raw: Option<Box<AttributeList<'a>>>,
}

#[derive(Debug, Clone)]
struct AttributeList<'a> {
    entries: Vec<(Bytes<'a>, Option<Bytes<'a>>)>,
}

impl Default for Attributes<'_> {
    fn default() -> Self {
        Self { raw: None }
    }
}

impl<'a> Attributes<'a> {
    fn slice(&self) -> &[(Bytes<'a>, Option<Bytes<'a>>)] {
        self.raw.as_deref().map_or(&[], |list| list.entries.as_slice())
    }
    /// Returns the number of attributes.
    #[must_use]
    pub const fn len(&self) -> usize {
        match &self.raw {
            Some(list) => list.entries.len(),
            None => 0,
        }
    }
    /// Returns `true` if the element has no attributes.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.raw.is_none()
    }
    /// Returns the value of the first attribute with this name. The inner `None` is an attribute with no value.
    pub fn get<B: Into<Bytes<'a>>>(&self, key: B) -> Option<Option<&Bytes<'a>>> {
        let key = key.into();
        self.slice()
            .iter()
            .find(|(name, _)| *name == key)
            .map(|(_, value)| value.as_ref())
    }
    /// Returns `true` if an attribute has this name.
    pub fn contains<B: Into<Bytes<'a>>>(&self, key: B) -> bool {
        self.get(key).is_some()
    }
    /// Removes the first attribute with this name and returns its value.
    pub fn remove<B: Into<Bytes<'a>>>(&mut self, key: B) -> Option<Option<Bytes<'a>>> {
        let key = key.into();
        let mut raw = self.raw.take()?;
        let Some(index) = raw.entries.iter().position(|(name, _)| *name == key) else {
            self.raw = Some(raw);
            return None;
        };
        let removed = raw.entries.remove(index).1;
        self.raw = (!raw.entries.is_empty()).then_some(raw);
        Some(removed)
    }
    /// Returns each attribute as a name and an optional value, in source order.
    pub fn iter(&self) -> impl Iterator<Item = (Cow<'_, str>, Option<Cow<'_, str>>)> + '_ {
        self.slice()
            .iter()
            .map(|(name, value)| (name.as_utf8_str(), value.as_ref().map(Bytes::as_utf8_str)))
    }
    /// Returns `true` if the `class` attribute holds this class name.
    pub fn is_class_member<B: AsRef<[u8]>>(&self, member: B) -> bool {
        self.class().is_some_and(|class| {
            class
                .as_utf8_str()
                .split_ascii_whitespace()
                .any(|name| name.as_bytes() == member.as_ref())
        })
    }
    /// Returns the value of the `id` attribute.
    #[must_use]
    pub fn id(&self) -> Option<&Bytes<'a>> {
        self.get("id").flatten()
    }
    /// Returns the value of the `class` attribute.
    #[must_use]
    pub fn class(&self) -> Option<&Bytes<'a>> {
        self.get("class").flatten()
    }
}

/// An element with its name, attributes, children and source bytes.
///
/// ~keep The name, the children and the source bytes live behind one box. The node list holds a
/// ~keep `Node` per text and comment too, and an element that kept these three fields inline
/// ~keep sized every text node of the document like an element.
#[derive(Debug, Clone)]
pub struct HTMLTag<'a> {
    payload: Box<TagPayload<'a>>,
    attributes: Attributes<'a>,
    id: u32,
    subtree_end: u32,
}

/// The fields of an element that the parser and the accessors of [`HTMLTag`] read.
#[derive(Debug, Clone)]
struct TagPayload<'a> {
    name: Bytes<'a>,
    children: RawChildren,
    raw: Bytes<'a>,
}

impl<'a> HTMLTag<'a> {
    /// Returns the children of the element.
    #[must_use]
    pub const fn children(&self) -> Children<'a, '_> {
        Children(self)
    }
    /// Returns the children of the element, for an edit.
    #[cfg(test)]
    pub(crate) const fn children_mut(&mut self) -> ChildrenMut<'a, '_> {
        ChildrenMut(self)
    }
    /// Returns the tag name as written in the source.
    #[must_use]
    pub const fn name(&self) -> &Bytes<'a> {
        &self.payload.name
    }
    /// Returns the attributes of the element.
    #[must_use]
    pub const fn attributes(&self) -> &Attributes<'a> {
        &self.attributes
    }
    /// Returns the attributes of the element, for an edit.
    pub const fn attributes_mut(&mut self) -> &mut Attributes<'a> {
        &mut self.attributes
    }
    /// Returns the source bytes of the element, from its start tag to its end tag.
    #[must_use]
    pub const fn raw(&self) -> &Bytes<'a> {
        &self.payload.raw
    }
    /// Returns the first and the last byte offset of the element in the source.
    #[must_use]
    pub fn boundaries(&self, parser: &Parser<'a>) -> (usize, usize) {
        let offset = self.payload.raw.as_ptr() as usize - parser.source.as_ptr() as usize;
        (offset, offset + self.payload.raw.as_bytes().len() - 1)
    }
    /// Returns the text of every descendant text node, joined.
    #[must_use]
    pub fn inner_text<'p>(&self, parser: &'p Parser<'a>) -> Cow<'p, str> {
        let mut text = String::new();
        for node in &parser.tags[self.id as usize + 1..self.subtree_end as usize] {
            if let Node::Raw(bytes) = node {
                text.push_str(&bytes.as_utf8_str());
            }
        }
        Cow::Owned(text)
    }
}

/// The children of an element.
pub struct Children<'a, 'b>(&'b HTMLTag<'a>);

impl<'a, 'b> Children<'a, 'b> {
    /// Returns the direct children.
    #[must_use]
    pub const fn top(&self) -> &'b RawChildren {
        &self.0.payload.children
    }
    /// Returns every descendant node, in document order.
    #[must_use]
    pub fn all(&self, parser: &'b Parser<'a>) -> &'b [Node<'a>] {
        &parser.tags[self.0.id as usize + 1..self.0.subtree_end as usize]
    }
}

/// The children of an element, for an edit.
#[cfg(test)]
pub(crate) struct ChildrenMut<'a, 'b>(&'b mut HTMLTag<'a>);

#[cfg(test)]
impl ChildrenMut<'_, '_> {
    /// Returns the direct children, for an edit.
    pub(crate) const fn top_mut(&mut self) -> &mut RawChildren {
        &mut self.0.payload.children
    }
}

/// A node of the tree.
#[derive(Debug, Clone)]
pub enum Node<'a> {
    /// An element.
    Tag(HTMLTag<'a>),
    /// A text node.
    Raw(Bytes<'a>),
    /// A comment, with its delimiters.
    Comment(Bytes<'a>),
}

impl<'a> Node<'a> {
    /// Returns the text of the node and its descendants.
    #[must_use]
    pub fn inner_text<'s, 'p: 's>(&'s self, parser: &'p Parser<'a>) -> Cow<'s, str> {
        match self {
            Node::Tag(tag) => tag.inner_text(parser),
            Node::Raw(bytes) => bytes.as_utf8_str(),
            Node::Comment(_) => Cow::Borrowed(""),
        }
    }
    /// Returns the children of an element, or `None` for another node.
    #[must_use]
    pub const fn children(&self) -> Option<Children<'a, '_>> {
        match self {
            Node::Tag(tag) => Some(tag.children()),
            _ => None,
        }
    }
    /// Returns the element, or `None` for another node.
    #[must_use]
    pub const fn as_tag(&self) -> Option<&HTMLTag<'a>> {
        match self {
            Node::Tag(tag) => Some(tag),
            _ => None,
        }
    }
    /// Returns the element for an edit, or `None` for another node.
    pub const fn as_tag_mut(&mut self) -> Option<&mut HTMLTag<'a>> {
        match self {
            Node::Tag(tag) => Some(tag),
            _ => None,
        }
    }
    /// Returns the comment, or `None` for another node.
    #[must_use]
    pub const fn as_comment(&self) -> Option<&Bytes<'a>> {
        match self {
            Node::Comment(bytes) => Some(bytes),
            _ => None,
        }
    }
    /// Returns the text, or `None` for another node.
    #[must_use]
    pub const fn as_raw(&self) -> Option<&Bytes<'a>> {
        match self {
            Node::Raw(bytes) => Some(bytes),
            _ => None,
        }
    }
    /// Returns the text for an edit, or `None` for another node.
    pub const fn as_raw_mut(&mut self) -> Option<&mut Bytes<'a>> {
        match self {
            Node::Raw(bytes) => Some(bytes),
            _ => None,
        }
    }
}

/// The node list of a parsed document.
#[derive(Debug, Clone)]
pub struct Parser<'a> {
    pub(crate) tags: Vec<Node<'a>>,
    pub(crate) ast: Vec<NodeHandle>,
    source: &'a str,
}

impl<'a> Parser<'a> {
    /// Returns the node at this index.
    #[must_use]
    pub fn resolve_node_id(&self, id: u32) -> Option<&Node<'a>> {
        self.tags.get(id as usize)
    }

    fn tag_mut(&mut self, id: u32) -> &mut HTMLTag<'a> {
        match &mut self.tags[id as usize] {
            Node::Tag(tag) => tag,
            _ => unreachable!("the open stack holds tags"),
        }
    }

    fn append(&mut self, node: Node<'a>, parent: Option<u32>) -> u32 {
        let id = self.tags.len() as u32;
        self.tags.push(node);
        match parent {
            Some(parent) => self.tag_mut(parent).payload.children.push(NodeHandle(id)),
            None => self.ast.push(NodeHandle(id)),
        }
        id
    }

    fn slice(&self, start: usize, end: usize) -> Bytes<'a> {
        Bytes(Cow::Borrowed(&self.source.as_bytes()[start..end]))
    }
}

/// A parsed document.
#[derive(Debug, Clone)]
pub struct VDom<'a> {
    parser: Parser<'a>,
}

impl<'a> VDom<'a> {
    /// Returns the node list.
    #[must_use]
    pub const fn parser(&self) -> &Parser<'a> {
        &self.parser
    }
    /// Returns the node list, for an edit.
    pub const fn parser_mut(&mut self) -> &mut Parser<'a> {
        &mut self.parser
    }
    /// Renames the `elements` that carry a `data-as` attribute to the element it names.
    ///
    /// `None` uses [`DEFAULT_DATA_AS_ELEMENTS`]; `Some` of an empty slice renames nothing.
    pub(crate) fn apply_data_as(&mut self, elements: Option<&[String]>) {
        match elements {
            Some(elements) => apply_data_as(&mut self.parser, elements),
            None => apply_data_as(&mut self.parser, &DEFAULT_DATA_AS_ELEMENTS),
        }
    }
    /// Returns every node, in document order.
    #[must_use]
    pub fn nodes(&self) -> &[Node<'a>] {
        &self.parser.tags
    }
    /// Returns every node, for an edit.
    pub fn nodes_mut(&mut self) -> &mut [Node<'a>] {
        &mut self.parser.tags
    }
    /// Returns the top-level nodes.
    #[must_use]
    pub fn children(&self) -> &[NodeHandle] {
        &self.parser.ast
    }
    /// Returns the elements that match a CSS selector, or `None` if the selector does not parse.
    #[must_use]
    pub fn query_selector<'b>(
        &'b self,
        selector: &'b str,
    ) -> Option<queryselector::QuerySelectorIterator<'a, 'b, Self>> {
        let selector = queryselector::Parser::new(selector.as_bytes()).selector()?;
        Some(queryselector::QuerySelectorIterator::new(selector, &self.parser, self))
    }
}

/// The stack of open elements. An end tag closes the element on top when it spells that name and
/// closes nothing otherwise, so the walks in the converter that find an omitted or a discarded end
/// tag read this tree as they read `tl`.
#[derive(Default)]
struct Scopes {
    open: Vec<u32>,
    /// True inside a re-read body: text there stays text, so a re-read cannot re-read itself.
    rereading: bool,
}

impl Scopes {
    fn close_top(&mut self, end: u32, parser: &mut Parser<'_>) -> Option<u32> {
        let id = self.open.pop()?;
        parser.tag_mut(id).subtree_end = end;
        Some(id)
    }

    fn top_is(&self, parser: &Parser<'_>, name: &[u8]) -> bool {
        let top = self.open.last().and_then(|id| parser.tags[*id as usize].as_tag());
        top.is_some_and(|tag| tag.payload.name.as_bytes().eq_ignore_ascii_case(name))
    }

    /// True when the nearest open `svg` is not under an element that holds HTML again.
    fn in_svg(&self, parser: &Parser<'_>) -> bool {
        let names = self
            .open
            .iter()
            .rev()
            .filter_map(|id| parser.tags[*id as usize].as_tag());
        for tag in names {
            match tag.payload.name.as_bytes() {
                b"svg" => return true,
                b"foreignObject" | b"desc" | b"title" => return false,
                _ => {}
            }
        }
        false
    }
}

/// The SVG element names that HTML spells in mixed case, keyed by their lower-case form.
const SVG_ELEMENTS: [(&str, &str); 37] = [
    ("altglyph", "altGlyph"),
    ("altglyphdef", "altGlyphDef"),
    ("altglyphitem", "altGlyphItem"),
    ("animatecolor", "animateColor"),
    ("animatemotion", "animateMotion"),
    ("animatetransform", "animateTransform"),
    ("clippath", "clipPath"),
    ("feblend", "feBlend"),
    ("fecolormatrix", "feColorMatrix"),
    ("fecomponenttransfer", "feComponentTransfer"),
    ("fecomposite", "feComposite"),
    ("feconvolvematrix", "feConvolveMatrix"),
    ("fediffuselighting", "feDiffuseLighting"),
    ("fedisplacementmap", "feDisplacementMap"),
    ("fedistantlight", "feDistantLight"),
    ("fedropshadow", "feDropShadow"),
    ("feflood", "feFlood"),
    ("fefunca", "feFuncA"),
    ("fefuncb", "feFuncB"),
    ("fefuncg", "feFuncG"),
    ("fefuncr", "feFuncR"),
    ("fegaussianblur", "feGaussianBlur"),
    ("feimage", "feImage"),
    ("femerge", "feMerge"),
    ("femergenode", "feMergeNode"),
    ("femorphology", "feMorphology"),
    ("feoffset", "feOffset"),
    ("fepointlight", "fePointLight"),
    ("fespecularlighting", "feSpecularLighting"),
    ("fespotlight", "feSpotLight"),
    ("fetile", "feTile"),
    ("feturbulence", "feTurbulence"),
    ("foreignobject", "foreignObject"),
    ("glyphref", "glyphRef"),
    ("lineargradient", "linearGradient"),
    ("radialgradient", "radialGradient"),
    ("textpath", "textPath"),
];

/// The name of an element as HTML reads it: lower case, with the mixed-case SVG names inside `svg`.
fn element_name<'a>(parser: &Parser<'a>, scopes: &Scopes, name: Cow<'a, str>) -> Bytes<'a> {
    let svg_name = SVG_ELEMENTS
        .iter()
        .find(|(lower, _)| *lower == name)
        .map(|(_, mixed)| *mixed);
    match svg_name {
        Some(mixed) if scopes.in_svg(parser) => Bytes::from(mixed),
        _ => match name {
            Cow::Borrowed(name) => Bytes::from(name),
            Cow::Owned(name) => Bytes(Cow::Owned(name.into_bytes())),
        },
    }
}

fn attributes_of(list: Vec<astral_html::Attribute<'_>>) -> Attributes<'_> {
    let raw: Vec<_> = list
        .into_iter()
        .map(|attribute| {
            let key = match attribute.name {
                Cow::Borrowed(name) => Bytes::from(name),
                Cow::Owned(name) => Bytes(Cow::Owned(name.into_bytes())),
            };
            (key, attribute.raw_value.map(Bytes::from))
        })
        .collect();
    Attributes {
        raw: (!raw.is_empty()).then(|| Box::new(AttributeList { entries: raw })),
    }
}

fn start_tag<'a>(parser: &mut Parser<'a>, scopes: &mut Scopes, tag: astral_html::Tag<'a>, start: usize, end: usize) {
    let closed = tag.self_closing || VOID.contains(&tag.name.as_ref());
    let node = HTMLTag {
        payload: Box::new(TagPayload {
            name: element_name(parser, scopes, tag.name),
            children: RawChildren::new(),
            raw: parser.slice(start, end),
        }),
        attributes: attributes_of(tag.attributes),
        id: parser.tags.len() as u32,
        subtree_end: parser.tags.len() as u32 + 1,
    };
    let parent = scopes.open.last().copied();
    let id = parser.append(Node::Tag(node), parent);
    if !closed {
        scopes.open.push(id);
    }
}

/// An end tag closes the element on top when it names that element in any letter case, as HTML reads it.
fn end_tag(parser: &mut Parser<'_>, scopes: &mut Scopes, name: &str, end: usize) {
    let closes = scopes.open.last().is_some_and(|id| match &parser.tags[*id as usize] {
        Node::Tag(tag) => tag.payload.name.as_bytes().eq_ignore_ascii_case(name.as_bytes()),
        _ => false,
    });
    if !closes {
        return;
    }
    let subtree_end = parser.tags.len() as u32;
    if let Some(id) = scopes.close_top(subtree_end, parser) {
        let start = parser.tag_mut(id).payload.raw.as_ptr() as usize - parser.source.as_ptr() as usize;
        let raw = parser.slice(start, end);
        parser.tag_mut(id).payload.raw = raw;
    }
}

fn flush_text(parser: &mut Parser<'_>, scopes: &mut Scopes, text: &mut Option<(usize, usize)>) {
    let Some((from, to)) = text.take() else { return };
    // ~keep The reader takes these bodies as text, and the converter decides on the markup in them,
    // ~keep so the body is read again in place. An `xmp` that closes reaches this point with its
    // ~keep markup escaped. Only an `xmp` with no end tag holds markup here.
    let reread = [b"noframes".as_slice(), b"noembed", b"plaintext", b"xmp"];
    if !scopes.rereading && reread.iter().any(|name| scopes.top_is(parser, name)) {
        scopes.rereading = true;
        let mut tokens = astral_html::Tokenizer::new(&parser.source[from..to]);
        read_region(parser, scopes, &mut tokens, from);
        scopes.rereading = false;
        return;
    }
    let bytes = parser.slice(from, to);
    let parent = scopes.open.last().copied();
    parser.append(Node::Raw(bytes), parent);
}

/// The two token streams of the parse. The reader follows the raw-text rules of HTML. The
/// tokenizer stays in markup, so a re-read body holds no second raw-text body.
trait Tokens<'a> {
    fn next_token(&mut self) -> Option<astral_html::Token<'a>>;
    fn offset(&self) -> usize;
}

impl<'a> Tokens<'a> for astral_html::Reader<'a> {
    fn next_token(&mut self) -> Option<astral_html::Token<'a>> {
        self.next()
    }
    fn offset(&self) -> usize {
        self.position()
    }
}

impl<'a> Tokens<'a> for astral_html::Tokenizer<'a> {
    fn next_token(&mut self) -> Option<astral_html::Token<'a>> {
        self.next()
    }
    fn offset(&self) -> usize {
        self.position()
    }
}

fn token_start(source: &str, token: &astral_html::Token<'_>, start: usize, end: usize) -> usize {
    let consumed = &source[start..end];
    let data = consumed.trim_start_matches("</>");
    if data.len() == consumed.len() {
        return start;
    }
    // ~keep The tokenizer skips empty end tags in data but emits them literally in raw text.
    // ~keep Data text may start with the same spelling after entity decoding.
    if let astral_html::Token::Text(value) = token
        && value.starts_with("</>")
        && astral_html::decode(data, false) != *value
    {
        return start;
    }
    end - data.len()
}

fn read_region<'a>(parser: &mut Parser<'a>, scopes: &mut Scopes, tokens: &mut impl Tokens<'a>, base: usize) {
    let input = parser.source;
    let mut start = base;
    let mut text: Option<(usize, usize)> = None;
    while let Some(token) = tokens.next_token() {
        let end = base + tokens.offset();
        let actual_start = token_start(input, &token, start, end);
        if matches!(token, astral_html::Token::Text(_)) {
            if actual_start != start {
                flush_text(parser, scopes, &mut text);
            }
            text = Some((text.map_or(actual_start, |(from, _)| from), end));
            start = end;
            continue;
        }
        flush_text(parser, scopes, &mut text);
        match token {
            astral_html::Token::StartTag(tag) => start_tag(parser, scopes, tag, actual_start, end),
            astral_html::Token::EndTag(tag) => end_tag(parser, scopes, &tag.name, end),
            astral_html::Token::Comment(_) if input.as_bytes()[actual_start..].starts_with(b"<!--") => {
                let bytes = parser.slice(actual_start, end);
                let parent = scopes.open.last().copied();
                parser.append(Node::Comment(bytes), parent);
            }
            _ => {}
        }
        start = end;
    }
    flush_text(parser, scopes, &mut text);
}

/// An estimate of the node count of `input`, from a scan of its markup.
///
/// Each element is one node and each run of text between tags is one more. The scan only reads
/// `<` and `>` bytes, so it costs a fraction of the parse, and it never counts a `<` that no tag
/// name follows, so adversarial input cannot inflate the reservation.
fn estimate_node_count(input: &str) -> usize {
    let bytes = input.as_bytes();
    let mut nodes = 0_usize;
    let mut after_last_tag = 0_usize;
    for start in memchr::memchr_iter(b'<', bytes) {
        if start < after_last_tag {
            continue;
        }
        if start > after_last_tag {
            nodes += 1;
        }
        let next = bytes.get(start + 1).copied();
        let end_tag = next == Some(b'/');
        let tag = match next {
            Some(b'/' | b'!' | b'?') => true,
            Some(byte) if byte.is_ascii_alphabetic() => true,
            _ => false,
        };
        if tag {
            if !end_tag {
                nodes += 1;
            }
            after_last_tag = memchr::memchr(b'>', &bytes[start..]).map_or(bytes.len(), |offset| start + offset + 1);
        } else {
            after_last_tag = start + 1;
        }
    }
    if after_last_tag < bytes.len() {
        nodes += 1;
    }
    // An element needs at least three bytes and any second node at least one more, so a
    // denser count than one node per two bytes is a misread of the markup.
    nodes.min(input.len() / 2 + 2).max(4)
}

/// Parses an HTML document into a tree.
pub fn parse(input: &str, _options: ParserOptions) -> Result<VDom<'_>, ParseError> {
    let Ok(_) = u32::try_from(input.len()) else {
        return Err(ParseError::InvalidLength);
    };
    let mut parser = Parser {
        tags: Vec::with_capacity(estimate_node_count(input)),
        ast: Vec::new(),
        source: input,
    };
    let mut scopes = Scopes::default();
    read_region(&mut parser, &mut scopes, &mut astral_html::Reader::new(input), 0);
    let subtree_end = parser.tags.len() as u32;
    while scopes.close_top(subtree_end, &mut parser).is_some() {}
    Ok(VDom { parser })
}

/// The elements whose `data-as` attribute is honored when `ConversionOptions::data_as_elements` is unset.
const DEFAULT_DATA_AS_ELEMENTS: [&str; 2] = ["span", "div"];

/// The element a `data-as` value asks a `span` to stand for, if it names one the converter treats as a block.
fn data_as_element(value: &str) -> Option<&'static str> {
    const ELEMENTS: [&str; 13] = [
        "p",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "li",
        "ul",
        "ol",
        "blockquote",
        "pre",
        "div",
    ];
    let value = crate::text::decode_attribute_value_cow(value);
    let value = value.trim_ascii();
    ELEMENTS.into_iter().find(|name| value.eq_ignore_ascii_case(name))
}

/// Renames each element of `elements` that has a `data-as` attribute to the element the attribute names,
/// so the converter handles it exactly as it handles that element (Mintlify writes a paragraph as
/// `<span data-as="p">`).
fn apply_data_as<S: AsRef<str>>(parser: &mut Parser<'_>, elements: &[S]) {
    if elements.is_empty() {
        return;
    }
    for node in &mut parser.tags {
        let Node::Tag(tag) = node else { continue };
        let name = tag.payload.name.as_bytes();
        if !elements
            .iter()
            .any(|element| name.eq_ignore_ascii_case(element.as_ref().as_bytes()))
        {
            continue;
        }
        let Some(Some(value)) = tag.attributes.get("data-as") else {
            continue;
        };
        if let Some(element) = data_as_element(&value.as_utf8_str()) {
            tag.payload.name = Bytes::from(element);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ParserOptions, estimate_node_count, parse};

    #[test]
    fn should_reserve_for_every_node_a_page_produces() {
        for input in [
            "<html><body><p>x</p><p>y</p></body></html>",
            "<br><br><br>",
            "plain text",
            "<p>a &amp; b</p>",
            "<b>x",
            "<p>x</p><p>y</p><br>",
        ] {
            let dom = parse(input, ParserOptions).expect("parse");
            let reserved = estimate_node_count(input);
            assert!(
                reserved >= dom.nodes().len(),
                "{input:?}: reserved {reserved} for {} nodes",
                dom.nodes().len()
            );
        }
    }
}
