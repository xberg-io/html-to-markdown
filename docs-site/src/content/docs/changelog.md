---
title: "Changelog"
---

All notable changes to html-to-markdown will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [4.3.1] - 2027-01-01

A security patch release. Update if you convert untrusted HTML.

### Security

- Converting deeply nested block quotes and list items could use CPU time, memory and output far out of proportion
  to the size of the input, a denial of service for a service that converts untrusted HTML
  (GHSA-49x7-gmgc-2vcq). The limits under Changed bound it, and converting deeply nested elements of other kinds
  uses less memory and time too.
- A table with one wide row and many short ones, or many large `colspan` values, no longer writes output that grows
  with the square of the input. A table that needs more than 10,000 filler cells, and more than 4 for each of its
  cells, narrows any `colspan` to the columns its rows use without spans. If it still needs too many, the rows after
  the first are left short, and blanks and spans are written only up to the same number each. Either gives a
  `MalformedHtml` warning. A service that converts untrusted HTML should also set `max_input_size`.

### Changed

- Block quotes and list items add a marker or an indent around one another up to 64 levels, counted together, and
  tables are converted as tables up to 20 levels. A deeper quote, list, item or table is converted as a plain block,
  which keeps its text and links. A link inside 8 other links, or an `<em>` or `<i>` inside 8 emphasis elements
  (`<em>`, `<i>`, `<figcaption>`), is converted as its content alone, and a `<pre>` inside 8 others is converted as a plain block. Each of these gives
  the result a `DepthLimitExceeded` warning.
- A heading, paragraph or list item inside 4 or more others is not listed in the document structure, nor a heading
  inside 4 or more others in the metadata headers. The structure adds text annotations for up to 8 elements one
  inside another, and no separate code block for a `<pre>` inside a `<pre>`.

### Fixed

- A `<table>` tag whose name is followed by a form feed or another unusual byte is guarded like any other table.
- Deeply nested `<caption>`, `<td>` or `<th>` elements outside a table no longer overflow a small stack.
- Plain text output writes the content of a table in a `<caption>` once. It wrote it twice at every level.
- A `<figcaption>` in a list item is written at the item's indent when it follows other content of the figure. It was
  written at the start of the line, which ended the list.
- An image in a `<figure>` in a list item keeps the item's indent when it follows a paragraph or a caption. It lost
  one space of it, which ended the list or, in an item numbered 100 or more, turned the image into a code block.
- A list in a `<figure>` keeps the space after a marker before an image, and a caption after images on separate lines
  stays in its item.

## [4.3.0] - 2026-12-29

A minor release with breaking changes. Read the upgrade notes before you update.

### Added

- `preserve_links_in_pre` keeps the destination of a link inside `<pre>`: the code block holds `[text](url)` in
  place of the text only, in Markdown and Djot. It is off by default. The CLI takes `--preserve-links-in-pre`, the
  MCP tool takes `preserve_links_in_pre`, and every language binding exposes the option. (#1020)

### Upgrade notes

The option breaks code that lists every field or constructor argument:

- **Breaking (Rust):** `ConversionOptions` and `ConversionOptionsUpdate` have the new field `preserve_links_in_pre`. An
  exhaustive struct literal no longer compiles. Add the field, or end the literal with `..Default::default()`.
- **Breaking (Java):** the `ConversionOptions` and `ConversionOptionsUpdate` record constructors take `preserveLinksInPre`
  before `visitor`. Use the builders.
- **Breaking (PHP and WASM):** the positional `ConversionOptions` constructor takes `preserveLinksInPre` after
  `underlineSymbol`, so `maxInputSize` and the arguments behind it move by one. PHP requires the new `bool`, so an
  old call fails with `TypeError` or `ArgumentCountError`. In WASM, pass `undefined` in the new position, or set
  properties on the object.
- **Breaking (Dart):** `ConversionOptions` requires `preserveLinksInPre`. **Breaking (Zig):** a `ConversionOptions` literal needs
  `preserve_links_in_pre`. **Breaking (Kotlin Android):** the data classes have a new property, so rebuild compiled code.

The move to alef 1.5.0 regenerates every binding, with these breaking changes:

- **Breaking (C FFI error codes):** an invalid argument (null pointer, invalid UTF-8, unknown variant, index out of range)
  now sets last-error code 6 (was 1), and JSON that does not parse sets 7 (was 2). Code that tests for 1 or 2 to
  find these must test for 6 and 7.
- **Breaking (C header names):** `HTMAlefHandle` is now `HtmHandle`, the enum `HTMAlefFfiErrorCode` is now `HtmErrorCode`,
  its members `HtmAlef*` are now `HtmErrorCode*` (for example `HtmAlefNone` is `HtmErrorCodeNone`), and
  `HTMHtmContext` and `HTMHtmVisitorCallbacks` are now `HtmContext` and `HtmVisitorCallbacks`. Rename them in
  hand-written C and cgo and rebuild against the new header. The layout of the callbacks struct is unchanged.
- **Breaking (Java and C# exceptions):** codes 6 and 7 raise the new `NativeArgumentException` and `NativeJsonException`.
  Java raised `ConversionErrorException` and `CoreErrorException` for them, and C# raised
  `HtmlToMarkdownRsException` or `ConversionErrorException`. Catch the new classes, or their base class
  `HtmlToMarkdownRsException`.
- **Breaking (Swift):** `PreprocessingOptions`, `PreprocessingOptionsUpdate`, `PreprocessingPreset` and `HiddenContent` are
  now Swift structs and enums, not aliases of the `RustBridge` classes. Read properties without parentheses
  (`options.enabled`), and build options with the labelled initializer
  `PreprocessingOptions(enabled:preset:removeNavigation:removeForms:)`.
- **Breaking (TypeScript (Node)):** `DocumentNode.children` and `annotations`, and `GridCell.rowSpan`, `colSpan`,
  `isHeader`, `inferredHeader`, `text` and `annotations` are now typed as optional. Under strict null checks, give
  each read a default.
- **Breaking (Zig visitor layout):** `IHtmlVisitor` now starts with `free_string` and `free_user_data`. Code that sets the
  fields by name only needs a rebuild; code that depends on their order must follow the new one.
- **Breaking (Numbers out of range):** PHP, Dart and R raise an error for a negative or too large integer option (R also for
  a fraction) where they wrapped or truncated it. Node throws when a returned integer has no exact JavaScript
  number. WASM setters for `maxInputSize` and `maxImageSize` throw `RangeError` for a `BigInt` outside `u64`.
  Pass values in the range of the field.
- **Breaking (Python type stubs):** the stubs of the native module declare read-only attributes as properties, and
  `VisitorHandle` no longer type-checks when constructed directly. Assigning such an attribute, which raised
  `AttributeError` at run time, is now a type error. Build a new value instead.
- **Breaking (WASM arguments):** `convert` and `convertWithAccessibleNames` copy the options object and no longer consume
  it. You can reuse it, and you free it with `free()` when you are done.
- **Breaking (Dart):** `DocumentNode` and `GridCell` constructors are no longer `const`; drop `const` at call sites.

### Security

- Page text no longer opens a block beside an element that writes nothing. `<p>#<noscript>x</noscript> a</p>` with
  the `Aggressive` preset and `strip_tags` naming `noscript` was written as the heading `# a`. Text such as `1` and
  `. a` on the two sides of an element that is dropped, excluded or a stripped `<br>` could be joined into the list
  `1. a`.
- **Output change:** beside such an element, a mark can take a backslash where the two sides stay apart.

### Changed

- Line-start escaping no longer runs the preprocessing drop check under presets that drop no inline element.

## [4.2.1] - 2026-12-27

### Security

- Page text can no longer open a block where it starts a line. Djot output escaped no line-start marker, so a
  paragraph such as `# text`, `> text`, `- text`, `1. text`, `a) text`, `: text`, `::: name`, `| text |` or `---`
  was read as a heading, quote, list, definition, div, table or thematic break. Markdown output had the same gap
  where an inline element split a marker from its space, after a line end inside a text, and in input without tags.
- **Output change:** such text is now written with a backslash (`\# text`, `1\. text`) and renders as the text of
  the page. In Djot this includes text that reads as a list only there, such as `A. Smith`.

## [4.2.0] - 2026-12-25

### Security

- Attribute values can no longer become markup in Markdown or Djot output (GHSA-cj6q-7rch-8p8w). In text taken
  from an attribute (link labels from `aria-label`, `title` or hidden content, media labels, `abbr` titles, image
  `alt`, SVG labels) and in link and image titles, every `<`, backtick, `[` and `]` (and `{` in Djot and titles) is
  now written with a backslash (a title in Djot output keeps `[` and `]` unless it spells a link or holds `)`), so
  output such as `[see \[1\]](url)` replaces `[see [1]](url)` and renders the same.
- In destinations `<` is percent-encoded; Djot output also encodes the brackets of a destination that spells a link.
  Reference definitions now write an empty or unbalanced destination in a form a reader accepts. A line end in a
  title is written as a space. `<...>` autolinks are written only around a real autolink. A code block language
  that could open markup is dropped.
- Metadata front matter writes `<` as the YAML escape `\x3C` (and `[`, `]` as `\x5B`, `\x5D` in a value that
  spells a link), so the front matter holds no markup and YAML reads the same values.
- A `<script>` now ends where a browser ends it. After `<!--` and `<script`, a `</script>` is script text, and
  text that stays inside the script no longer appears in the output.
- **Output change:** page text is now escaped by default, without `escape_misc` (GHSA-cj6q-7rch-8p8w). Every `<`,
  backtick, `[` and `]` of page text is written with a backslash, and in Djot also every `{`, `}` and `~`:
  `1 \< 2`, `\[1\]`, ``\`ls\` ``. In Markdown the rendered text is the same. The escape reads no neighbouring
  character, so no later trimming, joining or wrapping can undo it. `~` is also escaped with
  `code_block_style = Tildes`. A literal backslash is doubled unless a letter or a digit follows it. Code spans, code
  blocks and the links and images the converter writes are unchanged.
- A space is written between a backtick and a code span that follows it, so their runs cannot merge. Two adjacent
  code elements whose content ends in a backslash or holds a backtick could turn into live HTML.
- The code of a `<pre>` can no longer leave its code block. An element around it could write a mark or text on the
  line of the fence, or trim the indent, which left the code as live markup. The converter now records each code
  block it writes, and a last pass gives those blocks, and no other text, lines of their own.
- **Output change:** with `code_block_style = Indented`, a `<pre>` is written with a fence where the indent would
  not make it code: after a line of a paragraph, inside an inline element, under a list item that would hold it
  as text, and always in Djot, which has no indented code blocks.
- **Output change:** struck text inside struck text takes one pair of `~~`. In page text, every `~` at the edge of
  a text node, and every run of three or more, is written with a backslash, so it opens no fence.
- **Output change:** a backtick in a destination is percent-encoded, a code block language holding `~` is dropped,
  and with `wrap` an `Indented` code block is written with a fence.
- A backslash of the page before a line end is no longer taken for a hard break, `wrap` starts no line with a tag,
  and U+FDD0 and U+FDD1 are removed from the input.
- With `code_block_style` set to `Indented` or `Tildes`, a `<pre>` in a heading or a link is written as a backtick
  code span. It was written as live markup.
- Djot front matter writes `<`, backtick, `[`, `]`, `{`, `}` and `~` as YAML escapes.
- In Djot, `{}` is written between a code span and an escape or `{=` that follows it. Some Djot readers ignore a
  backslash in that position.
- In Djot, `[` and `^` from separate elements no longer make a
  footnote, a line of `~~~` in text no longer switches off the separation of code spans, and `wrap` no longer breaks
  a line inside a code span.
- A hard break at the end of `<audio>` or `<video>` fallback content no longer leaves a lone backslash, which undid
  the escape of the text after it.
- A block after a line break in a link label (`<a>a<br><p>...`) no longer gets a space written inside its own
  text. With `whitespace_mode = Strict` that space split a backslash from its `<`, or a code fence in two, and
  page text was read as markup.

### Changed

- **Breaking (Elixir):** `ConversionResult`, `HtmlMetadata`, `DocumentMetadata` and `TableGrid` are now returned as
  their `%HtmlToMarkdown.*{}` structs instead of plain maps. `result.content` and map patterns still work;
  `result[:content]`, `Enum` functions and `==` against a plain map do not.
- **Breaking (Elixir):** the `preprocessing` field of `%ConversionOptions{}` now defaults to `:"$alef_default"`, which
  selects the core default, instead of `nil`.
- Dart: `createHtmlVisitor` no longer requires every callback. An omitted one uses the Rust default.
- Swift: a visitor reply that cannot be decoded now logs a warning and uses the default instead of crashing.
- Python: `ConversionOptions.preprocessing` and `HtmlMetadata.document` are no longer typed `| None`. Leaving
  them out still selects the core default; passing `None` explicitly is now a type error.
- Regenerate every binding, stub, docs and e2e suite on alef 1.0.3.

### Added

- Python: `ConversionResult` and the other native classes that have `from_json` also have `to_json()`.
- Node: `conversionOptionsDefault`, `preprocessingOptionsDefault`, `nodeContextWithOwnedAttributes` and
  `nodeContextIntoOwned` are exported.

### Fixed

- A literal `!` before a link no longer turns the link into an image. The `!` is now written as `\!` whenever it
  would touch a generated `[...](...)` or `[...][n]`, with any escape option, in Markdown and Djot, so a link can
  no longer become a remote image (#1017).
- A hard break at the end of an element's content, with `newline_style = Backslash` or in Djot, is now kept or
  removed as a whole. It no longer leaves a lone `\` in the output, which could undo the escape of a `!` (#1017).
- Keep table values in their columns below a cell that has both `rowspan` and `colspan`. Only the first column of the
  cell was reserved in the following rows, so their cells moved left under the wrong header. The delimiter row now also
  counts columns covered by a `rowspan` from an earlier row. Markdown now puts every cell in the column that
  `result.tables` gives it: a `rowspan` ends with its row group, `rowspan="0"` covers the rest of the group, and
  empty rows and rows a visitor skips count towards a `rowspan` (#1019).
- In Djot output a code span or code block after a line break is no longer escaped, which broke it.

## [4.1.1] - 2026-12-21

### Changed

- Tables are extracted into `result.tables` on every conversion, not only when `include_document_structure` is
  `true`. The grid carries `GridCell::is_header` (`<th>` and cells inside `<thead>`, including a `<td>` header row),
  `GridCell::inferred_header`, cell text, and inline annotations so `<sub>`/`<sup>` appear as `Subscript`/
  `Superscript` without re-parsing the source. Inputs containing a `<table>` route to Tier-2, and the document tree
  remains opt-in (#1016).
- Regenerate every binding, stub, docs and e2e suite on alef 0.135.24.

## [4.1.0] - 2026-12-14

### Added

- `convert_compact(html, options) -> CompactConversion`: the opt-in counterpart to `convert` for callers that
  request `include_document_structure`. The tree comes back in the collector's compact arena form
  (`CompactDocumentStructure` / `CompactNode`: no per-node id string, child vector or attribute map), its
  serialized JSON is byte-identical to `DocumentStructure`, and `into_document_structure()` materializes the public
  tree. `ConversionResult` and `convert` are unchanged, so this is additive for a 4.1.0 minor (#1015).

## [4.0.3] - 2026-12-10

### Changed

- Build the `include_document_structure` tree compactly during the walk and materialize the public nodes once,
  after the DOM and the preprocessed page are released. Peak RSS on the 1M-paragraph document-structure
  benchmark drops from 1,013 MB to 930 MB (-8.2%) and the allocator peak from 1,129 MB to 951 MB (-15.8%);
  the returned tree and the serialized JSON are byte-identical to 4.0.2 (#1013).

## [4.0.2] - 2026-12-10

### Changed

- Regenerate every binding on alef 0.135.13 and follow the toolchains v1.27.3 baseline: eleven tool pins, the
  shared task file and the package manifests' pnpm version move, and the generated bindings, stubs, docs, e2e
  suites and registry-mode test apps are re-emitted at that version. The PHP binding picks up the
  structural-newtype constructor fix (alef#1082), `test_apps/python/uv.lock` is re-resolved against 4.0.1, and
  the toolchains.toml override that deferred the alef pin is gone.

## [4.0.1] - 2026-12-09

### Changed

- Tier-2 conversion uses another ~30% less peak memory on block-heavy pages: an element keeps its name, children and source span behind one box, so text and comment nodes no longer pay the element size; five per-node context answers share one flag byte; the sibling and tag-id maps use 16-bit distances with a sparse fallback; and the walk keeps a frame's children instead of pushing one step per child. The 1M-paragraph repro drops from ~299 MB to ~210 MB peak RSS (about 105 bytes per node), with byte-identical output and no public API change (#1012).

## [4.0.0] - 2026-12-08

### Changed

- **Breaking:** the public output and option enums are `#[non_exhaustive]`: `NodeContent`, `AnnotationKind`, `WarningKind`, `ConversionError`, and the option enums (`HeadingStyle`, `ListIndentType`, `WhitespaceMode`, `NewlineStyle`, `CodeBlockStyle`, `HighlightStyle`, `LinkStyle`, `UrlEscapeStyle`, `InlineDataMedia`, `HiddenContent`, `OutputFormat`, `PreprocessingPreset`, `TierStrategy`). A downstream exhaustive `match` needs a `_` arm from now on; after that, adding a variant is a minor change instead of a compile break for every dependent crate (#999).
- CI runs `cargo-semver-checks` on every release tag, so a minor release that adds a variant to an enum that is still exhaustive fails before publishing.

### Fixed

- Text below `max_depth` is flattened instead of dropped: past the limit the converter emits the descendants' text, block-separated, while keeping the `DepthLimitExceeded` warning (now worded as flattened, not skipped) (#1011).
- A link that wraps a task-list checkbox keeps its destination instead of being flattened into the checkbox item (#1004).
- A link label holding only white space is trimmed, so the link stays one paragraph instead of breaking into `[` and `](/url)` (#1007).
- A link inside a code block contributes only its text; Markdown link syntax is no longer written inside the fence (#1009).
- An opening code fence in a layout table cell starts on its own indented line instead of ending the list-item line, so the following content is no longer swallowed as code (#1005).
- Text that spells an HTML entity escapes the `&`, so `&amp;` in the source renders as the literal text instead of `&` (#1006).
- The caret icon matches the `caret` class token only; `fa-caret-up`/`fa-caret-down` no longer produce a `>` marker that starts a block quote (#1008).
- Tier-2 conversion uses about 40% less peak memory: the identity node map, copied children map and per-node tag strings are gone, node indices are `u32`, and attributes are boxed only when present (#1012).
- `build_document_structure` linearizes inline `<math>` the way `convert()` does, so a paragraph's `text` and its formula annotation are the same on both structure paths: `<p>a <math><mfrac><mn>1</mn><mn>2</mn></mfrac></math> b</p>` reports `a 1/2 b` in the standalone builder too (#996).

### Removed

- **Breaking:** the Go module moved from `github.com/xberg-io/html-to-markdown/packages/go/v3` to
  `github.com/xberg-io/html-to-markdown/packages/go/v4`; Go consumers must update the import path.
- **Breaking:** Intel macOS (`x86_64-apple-darwin`) is no longer built or published. Apple Silicon (arm64) stays. The
  native libraries on Intel macOS were pinned to the last x86_64 macOS ONNX Runtime (1.23.2), which the org is moving
  past. The CLI, Python wheels, npm `darwin-x64` package, Ruby `x86_64-darwin` gem, Go/C FFI archives, Java, C#
  (`osx-x64`), Elixir NIF and Dart natives are dropped. The npm and PyPI CLI proxies and the Go/C# staging scripts
  now fail with a clear error on an Intel Mac instead of requesting a missing asset.

## [3.24.0] - 2026-11-30

**Breaking:** the structure types gain fields. Exhaustive Rust struct literals and pattern matches without `..`
need updating, and so do the regenerated bindings' constructors (Java records, Kotlin data classes, the WASM
`GridCell` constructor, Ruby keyword arguments). `underline_symbol` is appended to `ConversionOptions`, so every
earlier positional argument keeps its place.

### Added

- `GridCell` reports the cell's plain `text` and its inline `annotations` (bold, links, formulas and the rest) as
  byte offsets into that text. `content` follows `output_format`: Markdown or Djot as before, the plain text for
  `Plain`. A cell previously carried only `content`, always rendered as Markdown. (#987)
- `underline_symbol` chooses how `<u>` and `<ins>` are written; the default keeps their text and drops the
  wrapper, as Markdown has no underline of its own. Djot still writes `{+text+}`. (#992)
- `DocumentStructure` keeps MathML in place: an inline `<math>` is a `Formula` annotation carrying its source, and
  a standalone `<math>` is a `Formula` node with its linear text. (#993)
- A table's `<caption>` is reported on its `Table` node, as text with its annotations. (#994)
- `GridCell::inferred_header` reports the Markdown header-row inference separately from the source's own header
  role. (#990)

### Changed

- A cell's `is_header` is the role the source declares: a `<th>`, or a cell inside `<thead>`. A first row without
  a header cell still renders as the Markdown header row, and that inference is now `inferred_header`. (#990)
- Cell column placement skips the columns an earlier cell's `rowspan` covers, and `rowspan="0"` spans the rest of
  its row group. (#991)
- A nested table is one child node of the table whose cell holds it, in document order, and its text no longer
  repeats in the enclosing cell's `text`. (#989)
- Drop `chrono` from the dependency tree: the `mcp` feature depends on `rmcp` 3.12 without its default `chrono`
  feature.

### Fixed

- Text that only spells an HTML tag is escaped, so `&lt;sub&gt;x&lt;/sub&gt;` stays text instead of becoming live
  raw HTML. A tag written through a symbol option (`sub_symbol`, `underline_symbol`) is untouched, and
  `<m:abc>`-style autolinks keep their spelling. (#988)
- A formula inside a table caption is recorded once, as an annotation on the caption text rather than also as a
  node of its own.

## [3.23.5] - 2026-11-26

### Changed

- Refresh dependencies within their current major versions (Rust, Node, Python, Ruby, PHP, Elixir and Java lockfiles).

### Fixed

- A `<title>` in the body is the document title when no title comes before it, as `document.title`
  reads it in a browser. Pages that stream their metadata after the body has started put the title
  there. `<head></head><body><div><title>T</title><p>one</p></div></body>` gave `T` and `one` as
  body text and no title in the front matter or in the document metadata. It now gives the front
  matter `title: T`, then `one`. A browser does not render the element, so its text is no longer
  written into the body, with `extract_metadata` off and in plain text too. A title in the head
  still wins over one in the body, and a title in an inline SVG, a template or a `noscript`
  element is not the document title. (#983)
- Removing the first item of a nested list with `exclude_selectors` no longer panics. The removal
  trimmed the space after the bare list marker that the list had measured, and the list then read
  past the end of the output. `<ul><li><ul><li class="nav">Home</li><li>Step one</li></ul></li></ul>`
  with `exclude_selectors: [".nav"]` panicked, and now converts as if the excluded item were absent:
  `- * Step one`. (#985)
- An ordered list item that `exclude_selectors` removes no longer advances the numbering of the items
  after it. `<ol><li class="nav">Home</li><li>Step one</li></ol>` with `exclude_selectors: [".nav"]`
  gave `2. Step one`, and now gives `1. Step one`. (#985)

### Removed

- Remove the unused WASM `patch-bundler-entry.js` and `cleanup-gitignore.js` build scripts. No build step runs
  them any more, and the bundler wrapper passed a stale positional option list (#980).

## [3.23.4] - 2026-11-25

### Added

- Ship the CLI binary inside per-platform npm packages (`@xberg-io/html-to-markdown-cli-<os>-<cpu>[-<libc>]`) that the `@xberg-io/html-to-markdown-cli` launcher resolves first, so `npx` works in sandboxes without network access. The GitHub download remains the last-resort fallback. macOS x64 and Windows arm64 builds are best-effort.

### Changed

- Upgrade dependencies, including `comrak` 1.2 and `mdream` 2.2.1.

### Fixed

- Refresh the `.ai-rulez` lock for ai-rulez 5.15.0 so the plugin runtime packaging check passes.

## [3.23.3] - 2026-11-24

### Fixed

- Refresh the plugin `ai-rulez.lock` so the plugin runtime packaging check passes with ai-rulez 5.14.1.

## [3.23.2] - 2026-11-23

### Changed

- Regenerate the bindings with Alef 0.132.5: generated Node, WASM, Python, PHP, Java and Elixir output is lint-clean.
- Split `visit_graphic` and `render_term_text` out of oversized converter functions.

## [3.23.1] - 2026-11-22

### Added

- Publish the `html-to-markdown-cli` launcher packages to npm and PyPI in lockstep with each release, and list the MCP server in the MCP Registry.

### Changed

- Pin the plugin MCP launcher to the release it ships with.
- Update Cargo dependencies and regenerate the bindings with Alef 0.132.2.

## [3.23.0] - 2026-11-22

### Added

- Treat an element with a `data-as` attribute as the element the attribute names (`p`, `h1`-`h6`, `li`, `ul`, `ol`, `blockquote`, `pre`, `div`), so Mintlify's `<span data-as="p">` paragraphs no longer run together (#978). The new `data_as_elements` option (CLI `--data-as-elements`) lists the elements it applies to; it defaults to `span` and `div`, and an empty list turns it off.

## [3.22.1] - 2026-11-13

### Fixed

- Run Python visitor callbacks supplied through conversion options (#976).
- Render nested tables in layout cells as separate Markdown blocks (#975).
- Preserve Markdown heading syntax inside inline formatting and fix Node visitor preprocessing and navigation (#977).

### Changed

- Build with Rust 1.100.0 and update Cargo dependencies.

## [3.22.0] - 2026-11-08

### Added

- The CLI also installs as `h2m`, a short alias of `html-to-markdown`; shell completions generated through `h2m`
  complete `h2m`. Every channel ships it: `cargo install`, cargo-binstall archives, the Homebrew tap and Scoop.

## [3.21.2] - 2026-11-07

### Fixed

- Python's `convert` and `convert_with_accessible_names` release the GIL while converting again, so other Python
  threads keep running during a large conversion; a visitor reacquires the GIL only for its callbacks. The GIL had
  been held for the whole call since 3.2.0. Regenerated with Alef 0.127.3 (#974).

## [3.21.1] - 2026-11-06

### Changed

- macOS 15 is the minimum for every macOS artifact (3.21.0 required macOS 26): wheels, the CLI, the native bindings and the Swift package all target macOS 15, the oldest release Apple still supports.

## [3.21.0] - 2026-11-05

### Changed

- **Breaking for macOS 25 and earlier:** macOS 11 to 25 are no longer supported; macOS 26 is the minimum. Every macOS binary, the CLI included, is built for macOS 26, the minimum the Swift package already declares. Python wheels targeted macOS 10.12 before, and the CLI and the other macOS natives used the Rust default.
- Regenerate the bindings with Alef 0.124.1. `NodeContext` gains an `attributes` field or property in Node, Go, R,
  Dart and PHP (the PHP constructor takes it as an optional trailing parameter).
  **Breaking:** Swift's `attributes()` method becomes an `attributes` property.

### Fixed

- `NodeContext.attributes()` returns the element's attributes in every binding, visitor callbacks included, instead
  of an empty map (#969).
- The core `vX.Y.Z` tag of a Swift release holds the final `Package.swift` checksum before anything publishes. A release now takes two steps: dispatch Prepare Swift release on main, which builds the bundle, pins its checksum and creates the tag, then Publish Release on the tag. Publish Release verifies the bundle with `xberg-io/actions/publish-swift-release` and never moves a tag or the `release/swift/<version>` branch (#963).

## [3.20.0] - 2026-11-04

### Changed

- The Rust core now parses HTML with `astral-html` in place of `astral-tl`.
- **Breaking:** `build_document_structure` takes a DOM from `html_to_markdown_rs::dom::parse` in place of a `tl::VDom`. The `dom` module is the public parser API: it replaces the types of `tl` that the function took before.
- A tag name that runs into the next `<` and a stray quote in a tag now follow the HTML tokenizer: `<b<i>t</i>` gives `t`, not bold text. Attributes of a preserved tag keep their source order, and a slash splits an attribute name.
- Minimum supported versions raised: Node.js 22, Ruby 3.3, PHP 8.3, Elixir 1.17, Android API 24, macOS 26, Rust 1.99.
- Python 3.11 is now the minimum supported version; Python 3.10 reached end of life.
- Regenerate the bindings with Alef 0.123.0. The Zig package now requires Zig 0.17.
- Python option enums subclass `StrEnum`.

### Fixed

- Python visitors can read HTML attributes with `NodeContext.attributes()` during a callback.
  The binding only materializes the attribute map when requested (#969).
- Preserve parser source ranges after skipped empty end tags.
- Verify prepared Swift artifacts before creating and publishing an immutable release (#963).
- A tag name that holds a dot or other punctuation now closes at its end tag, so later links no longer nest inside the link before it (#965).
- Keep heading metadata as plain text from the same conversion pass, preserving literal markup,
  admitted image labels and visitor decisions.
- Fully remove visitor-skipped children after exclusions trim whitespace, including UTF-8 text and
  nested table buffers.
- An end tag with white space before its `>` closes its element without a rewrite of the page, so text in comments and attribute values keeps its bytes (#965).
- Self-closing markup in text the author wrote, such as `<br/>` in a `textarea`, an `xmp` or escaped markup, keeps its bytes and gains no space before `/>` (#965).
- Tag names are read in lower case, so the `exclude_selectors` type selector `div` also removes `<DIV>`. SVG element names such as `clipPath` keep their mixed case inside `svg` (#965).
- `exclude_selectors` attribute, id and class selectors match the decoded value, so `[title=Abc]` removes an element with `title="&#65;bc"` (#965).
- An end tag closes its element in any letter case, as HTML reads it, so `<div>a</DIV>` no longer leaves the `div` open and the page no longer needs the repair parse (#968).

## [3.19.2] - 2026-10-31

### Fixed

- Refresh stale coding-agent plugin provenance that blocked plugin package publication.

## [3.19.1] - 2026-10-30

### Fixed

- Render table headers, body rows, and footers in HTML table order regardless of source section order,
  including plain text and structured table grids (#960).

### Changed

- Run repository tasks with `mise run <task>` instead of go-task; every task name is unchanged.
  `mise.toml` and `mise.lock` now pin the development toolchain, and CI installs it with setup-mise.
- Upgrade Rust dependencies, including development benchmarks, to current compatible toolchain versions.

## [3.19.0] - 2026-10-27

### Changed

- Move accessible-name policy from `ConversionOptions`, its builder, and updates to
  `convert_with_accessible_names(html, use_accessible_names, options)`, restoring the 3.18.6 exhaustive
  Rust struct shape (#958). Existing `convert` calls keep the enabled default.
- Require 3.18.7 field users to migrate Rust, JSON, C, and generated binding calls to the separate
  boolean argument; remove the corresponding options accessors and document the 3.19.0 migration.

### Fixed

- Preserve Alef TypeScript declarations when building the native Node package.
- Set `image_index` on an image node in the document structure to the entry its extracted bytes take in
  `images`, as documented, so a consumer can place an inline `data:` image where it stands in the document.

## [3.18.7] - 2026-10-26

### Added

- Add `use_accessible_names` (default `true`) to omit link accessibility-name fallbacks and SVG labels
  while retaining drawn text when disabled (#941).

### Changed

- Regenerate language bindings, package scaffolding, documentation, and test suites with Alef 0.114.2.
- Require released ai-rulez 5.7.0 for local tooling, generated hooks, and CI (#939).
- Run automatic CI on main while retaining scheduled and manual workflows.

### Fixed

- Preserve separators around whitespace-only links and inline elements without exposing link destinations (#932, #933).
- Preserve no-break spaces at nested emphasis boundaries and whitespace before nested list blocks (#934, #935).
- Separate adjacent links containing block elements and retain boundary breaks in code and labels (#936, #937).
- Select the presentation branch of MathML semantics without duplicating annotations, and preserve fraction and
  power structure (#938, #940).
- Preserve structured native error properties through Node CommonJS and ECMAScript module entry points.
- Separate the text on either side of a `<br>` in the document structure, with a line break in a paragraph or list
  item and a space in a heading, so `Loose words<br>next line` is no longer recorded as `Loose wordsnext line`.
- Record text outside a paragraph, heading or list item in the document structure, such as the text of
  `<div>Words</div>` or the text after a list or a table, so a consumer of the structure no longer loses it.

### Security

- Update ctutils to 0.4.6 to address RUSTSEC-2026-0385 and refresh Rust dependency locks.
- Refresh PHP consumer-test development dependencies to remove Guzzle and PSR-7 security advisories.

## [3.18.6] - 2026-10-22

### Fixed

- Preserve whitespace inside formatted link labels so adjacent words remain separated
  ([#929](https://github.com/xberg-io/html-to-markdown/issues/929)).
- Synchronize the Go E2E dependency pin with the workspace release version.

### Security

- Update `rustls-webpki` to 0.103.16 and `webpki-root-certs` to 1.0.10 to address
  [RUSTSEC-2026-0382](https://rustsec.org/advisories/RUSTSEC-2026-0382) and
  [RUSTSEC-2026-0383](https://rustsec.org/advisories/RUSTSEC-2026-0383).

## [3.18.5] - 2026-10-20

### Fixed

- Ignore source-layout whitespace between MathML elements so inline formulas stay within their paragraph (#925).
- Escape literal asterisks inside bold table text to preserve the intended formatting (#926).
- Omit presentation tables whose cells contain only line breaks (#927).
- Preserve link destinations inside preformatted blocks (#928).

## [3.18.4] - 2026-10-19

### Changed

- Raise the default conversion depth limit from 64 to 1024 so deeply nested pages retain
  their text. Explicit lower limits remain supported, and skipped content still produces
  a depth-limit warning (#924).

### Fixed

- Avoid stack overflows when searching deeply nested link children for tables (#923).
- Use smaller GitHub API pages when collecting release-job results to avoid failed summaries
  on large release workflows.

## [3.18.3] - 2026-10-19

### Fixed

- Keep SVG labels and image alt text separate from neighboring words when rendered as text,
  including inside links, headings and code (#918).
- Preserve fallback text, nested images and captions inside picture elements (#919).
- Preserve spaces before inline elements after blank lines in list items and after links (#920).
- Preserve stray table text, explicit breaks in otherwise empty code elements, text following
  an unclosed noscript inside noframes, and block boundaries inside subscript and superscript
  elements. Retain the existing tested policies for metadata-only heads and malformed markup
  (#921, #922).

## [3.18.2] - 2026-10-19

### Changed

- Upgrade Rust and language-package dependencies, including PyO3 0.30.1, ext-php-rs 0.16.3,
  Jackson 2.22.4 and Vitest 5.0.5, and regenerate bindings and documentation with Alef 0.111.0.
- Upgrade the documentation site to Astro 7.4.0 and remove vulnerable transitive dependencies
  from its Markdown discovery and CSS selector tooling.

### Fixed

- Preserve Markdown image syntax for images with alt text and no source, restoring the behavior
  from 3.17.2 (#917).

## [3.18.1] - 2026-10-15

### Fixed

- Preserve slashes and literal quotes in unquoted attributes on the fast converter, and use the
  full converter's recovery for unclosed script and style tags (#853, #854, #855).
- Preserve leading blank lines when rebuilding preformatted elements, remove styles without
  adding spaces inside code blocks, and repair paragraph boundaries beside unusual raw-text tags
  without discarding authored frameset text (#850, #858, #895).
- Extract metadata before the body when the head is implicit, ignore commented head tags, retain
  images that end the head, and separate front matter from bare body text consistently
  (#847, #848, #849, #856, #866).
- Let visitors skip retained template and noscript elements with `hidden_content: all`, while
  preserving their content, exclusions and table rows for continuing visitors (#907).

## [3.18.0] - 2026-10-14

### Added

- **`ConversionOptions::hidden_content`** chooses whether the output holds the text that a browser
  does not show at first, so a search index can hold an inactive tab panel or a collapsed answer.
  `drop` (the default) writes none of it, as before. `reachable` keeps the text a reader can get to
  in the page: an element with the `hidden` attribute or with inline `display: none`,
  `visibility: hidden` or `font-size: 0`, an element of an inline `<svg>` with `display="none"` or
  `visibility="hidden"`, and a declarative shadow root (a `<template>` whose `shadowrootmode` is
  `open` or `closed`).
  `all` also keeps the content of `<template>` and `<noscript>`, where it is written, but not in
  the document head: there the two elements hold metadata, and no choice writes it. No choice
  writes a `<script>`, a `<style>` or a comment as text. The converter reads the inline `style`
  attribute only: an element hidden by a style sheet rule or a class name was never dropped and is
  kept with every choice, and so is `aria-hidden` content, which a browser shows. The metadata and
  the document structure follow the markdown. An element that `exclude_selectors` names is not
  written under any choice: a kept `<template>` or `<noscript>` that a selector matches is removed
  whole, and a selector removes the same elements under each choice. The CLI takes it as
  `--hidden-content` ([#753](https://github.com/xberg-io/html-to-markdown/issues/753)).
- **Coding-agent plugins** for Claude Code, Cursor, Codex, Gemini, Kimi, OpenCode, Factory,
  Hermes, Pi, GitHub Copilot and the agent-plugins format are generated from one source under
  `plugin/`, with a marketplace index and a CLI reference that lists every flag.
- The C FFI release now publishes static C libraries beside the shared libraries.

### Changed

- Rust dependencies were upgraded: `ext-php-rs` 0.16.2, `html-escape` 0.3.0, `schemars` 1.2.3 and
  `rustls` 0.23.46, which fixes RUSTSEC-2026-0346, RUSTSEC-2026-0347 and RUSTSEC-2026-0348. All
  generated bindings, documentation, test applications and E2E suites were refreshed with
  Alef 0.110.12. JavaScript packages moved to pnpm 12.
- Head-tag lookup skips text bytes and bounds implicit-head searches to the document prefix, and
  the previous sibling's tag context is cached, which speeds up conversion of large pages.

- Strict whitespace no longer turns source line endings into hard breaks when a visitor skips a
  break subtree or replaces it with only spaces or tabs. This holds for emphasis, strong, generic
  element, inline-code, link, subscript, superscript, strikethrough, underline, insertion and mark
  visitors, and for an empty line-break callback or a CSS-excluded break subtree in a blank inline
  wrapper. A partial link replacement that retains deferred blocks keeps its break behavior, and
  breaks are retained on later table passes. Normalized Markdown and Djot keep the no-break-space
  prefix after empty `header`, `figcaption`, `address`, `fieldset`, `center`, `dialog`, `hgroup`,
  `aside`, `footer`, `main` and `details` blocks in list continuations (#868).

- Markdown, Djot and plain output honor `exclude_selectors` on table cells, rows, and sections,
  including layout and nested tables. The document table grid excludes the same selected parts
  ([#730](https://github.com/xberg-io/crawlberg/issues/730),
  [#896](https://github.com/xberg-io/html-to-markdown/issues/896)).

- The text inside a `textarea` is text: `<textarea><b>bold</b></textarea>` gave `**bold**` and now gives `<b>bold</b>` ([#828](https://github.com/xberg-io/html-to-markdown/issues/828)).
- The fast converter keeps the text after a `</style>` end tag with a form feed after the name ([#826](https://github.com/xberg-io/html-to-markdown/issues/826)).
- A page is not empty when a structured data script has a slash or a form feed after `script` in its start tag and `<script>` in its JSON ([#825](https://github.com/xberg-io/html-to-markdown/issues/825)).
- A `script` or `style` start tag with no end tag follows one rule in every spelling on the full converter, the rule of [#277](https://github.com/xberg-io/html-to-markdown/issues/277): the markup after it is written. A start tag with a form feed after its name, or with an apostrophe in an attribute value with no quotes, was not read: `<p>a</p><script data=it's><p>b</p>` gave `a` and now gives `a` and `b`.
- A character reference in a structured data script is kept as written in the metadata: `{"a":"&lt;p&gt;"}` gave `{"a":"<p>"}` in `raw_json` and now gives `{"a":"&lt;p&gt;"}` ([#824](https://github.com/xberg-io/html-to-markdown/issues/824)).
- In plain output, white space on the two sides of a structured data script, a template, a comment, a `noscript` or a `math` element gives one space with the full converter: `<p>foo <script type="application/ld+json">{}</script> bar</p>` gave `foo  bar` and now gives `foo bar` ([#827](https://github.com/xberg-io/html-to-markdown/issues/827)).
- A `script`, `style` or `textarea` tag inside a bogus comment (`<? ... >`, `<! ... >`, `</ ... >`) starts no element: `<p>before</p><?x <script>?><b>Shown</b><?x </script>?><p>after</p>` gave `before` and `after` and now gives `?>**Shown**?>` between them.
- A page with many `script` or `style` start tags with no end tag converts in linear time; the time was quadratic. In a release build 2,000 `<script>` start tags took 48 ms and now take 1 ms, and 32,000 took 12 s and now take 16 ms.
- Inline break-only wrappers retain a real break after text inside a div or after a nested
  no-break space, including through transparent nested strong wrappers and after earlier
  paragraphs (#863). A leading Backslash break followed only by blank
  text collapses to the existing separator instead of emitting empty emphasis marks. A quote
  containing only those artificial marks now matches Spaces style and is omitted; quotes with
  real text keep their structure. Form-feed-only marked bodies retain the form feed outside the
  markers, following #811.

- Inline elements whose body is only a no-break space or another noncollapsible blank character
  keep that character after an existing space instead of dropping it (#843). Breaks at the end of
  emphasis use positions from the same output buffer, so preceding text length no longer removes
  a hard break. With the default newline style, direct break-only emphasis after paragraph text
  retains its hard break on every route, including in the first paragraph (#863). Code-like elements with block children or leading breaks use the full
  converter's tree rules on every route, avoiding different output from the fast scanner (#842).

- Removed script elements no longer insert a space between adjacent words. Authored whitespace
  and style-element boundaries retain their existing behavior
  ([#827](https://github.com/xberg-io/html-to-markdown/issues/827)).

- Unmarked `mark` elements with only direct text children no longer count an unused line
  column. Nested elements still retain live list columns; suffix classification and line
  searches remain unchanged ([#862](https://github.com/xberg-io/html-to-markdown/issues/862)).

- A source line ending before retained data-list content becomes a space in Markdown, as before
  a select list. Without visitor callbacks, empty, input-only or excluded data lists keep the
  existing source boundary. A no-break space beside retained content stays a no-break space. A source line ending at the end of an
  option group outside a select or data list also separates the following word. Plain text
  retains these line endings ([#864](https://github.com/xberg-io/html-to-markdown/issues/864),
  [#867](https://github.com/xberg-io/html-to-markdown/issues/867)).

- Emphasis, variable (`var`) and definition (`dfn`) text, strikethrough and Djot inserted text,
  and `mark` styles other than None no longer recount the existing line before each element.
  Unmarked highlighting and other inline wrappers still require line-state work
  ([#862](https://github.com/xberg-io/html-to-markdown/issues/862)).

- The testkit-forced fast scanner keeps retained forms transparent in Plain output.
  With form removal disabled, `<div>before<form>name</form>after</div>` gives
  `beforenameafter`, matching the full converter; paragraphs inside forms keep their own breaks.
  Public Plain conversion continues to use the full converter.

- The fast converter leaves form removal to the full converter's HTML5 tree
  ([#829](https://github.com/xberg-io/html-to-markdown/issues/829)). With an unclosed label,
  `<p>before<form><label>name<input></form>after<p>next` keeps `before`, `after` and `next`
  as separate paragraphs: source form removal stops at the explicit end tag (#879).
  Nested forms also use the HTML5 tree:
  `<form>a<form>b</form>c</form>d` now keeps `cd` when removing forms, instead of losing `c`.
  Pages whose forms are removed, and retained forms with nested starts, use the full converter;
  well-formed retained forms can still use the fast converter.

- Comment and form-feed runs before a line break use cached sibling lookahead instead of
  rescanning each suffix, retaining the existing output on every conversion route.

- A line break before inline text in a definition description keeps its joining space after
  the term's blank line. Paragraphs in strict-mode headings retain source whitespace without
  doubling a separator; divs keep their word boundaries, including inside heading code spans.
  Unicode indentation after a hard break, including U+3000, is retained (#839).

- Quotes and lists inside a heading write their labels without structural quote or list
  markers. Literal `>` and `-` text stays, and heading quote/list visitor overrides still apply
  ([#859](https://github.com/xberg-io/html-to-markdown/issues/859)).

- Audio and video players inside an outer link contribute plain label text instead of a nested
  Markdown link. Their labels stay separate from adjacent words without padding punctuation
  or visitor-skipped content, and an outer anchor with an empty address retains each player
  destination. Fallback content without a player address also stays separate from the next
  word inside the link. Inside preformatted code their default player output contributes no link or
  extra blank line; visitor-provided output still applies (#840, #841).

- A definition description outside a definition list starts a new block instead of joining the
  preceding word. `<div>a<dd>b</dd> c</div>` now writes `a`, `b` and `c` as separate blocks;
  a heading or link keeps its description inline with a word space, and an orphan description
  after a closed list item keeps its blank line
  ([#838](https://github.com/xberg-io/html-to-markdown/issues/838)).

- An indented code block at the start of a definition description inside a list item keeps the
  item's content-column indent on its first line as well as later lines, with a blank line
  before the code. Bullet and numbered items now render the whole block as code
  ([#806](https://github.com/xberg-io/html-to-markdown/issues/806)).

- Inserted text (`<ins>`) is plain text and no longer takes the highlight markers. A rule inside
  it is on its own line.
- Teletype text (`<tt>`) is a code span.
- A `<button>` stays in the line of the text around it, with no blank lines before or after
  ([#785](https://github.com/xberg-io/html-to-markdown/issues/785)).
- A definition list has a blank line between a term and its description.
- A CDATA section in HTML content is dropped from the output.
- A form feed is kept as text and no longer collapses as white space
  ([#811](https://github.com/xberg-io/html-to-markdown/issues/811)).
- The link for an `<audio>`, `<video>` or `<iframe>` has the `title` of the element as its label,
  or the element name in lower case, in place of the address.
- White space at the start or the end of the label of an autolink is written beside the autolink, as it is for a link with other text: `Press <a href="https://e.org/">https://e.org/ </a>now.` gave `Press <https://e.org/>now.` and now gives `Press <https://e.org/> now.`. The fast converter writes the text of the full converter at a label edge: `Press<a href="/p"> Go</a> now.` gave `Press[Go](/p) now.` on a direct call and now gives `Press [Go](/p) now.`. A no-break space or another Unicode space at a label edge is the one space of that edge, as it is at the edge of a text.
- White space at the start or the end of a link label or of a short quotation is written beside
  the link or the quotation, not inside it, as it is for bold text. `Press <a href="/p">Go </a>now.` gave `Press [Go](/p)now.` and
  now gives `Press [Go](/p) now.`. `Press <q>Go </q>now.` gave `Press "Go"now.` and now gives
  `Press "Go" now.`. A link inside a link is written after the outer link with that space:
  `[Outer](/o) [Inner](/i)`. In a paragraph, a line break at the edge of a link label stays in the
  label, as before. In a heading or a table cell, where a line break cannot be written, a space now
  separates the words on the two sides of the link: `<h2>Press<a href="/p">Go<br></a>now</h2>` gave
  `## Press[Go](/p)now` and now gives `## Press[Go](/p) now`. A short quotation that ends with a
  line break keeps the break: `Press <q>Go<br></q>now.` gave `Press "Go"now.` and now gives
  `Press "Go"`, a line break and `now.`. A visitor callback at the end of a link or a quotation now
  receives that edge white space in the text it is given, as for bold text. `Skip`, `Custom` and
  `PreserveHtml` from the link callback give the same output as before.
- A checkbox outside a task list item writes nothing.
  `<p>Agree <input type="checkbox"> to the terms</p>` gave `Agree [ ] to the terms` and now gives
  `Agree to the terms`. Bracket pairs in running text are link syntax: `[x](optional)` rendered as
  a link. A table cell that holds only inputs keeps its task brackets: `| [x] |`. A label or a
  `span` around the checkbox of such a cell does not change that. A list item is a
  task item only when the checkbox is its first content:
  `<li>Text <input type="checkbox"> more</li>` gave `- [ ] Text  more` and now gives `- Text more`.
  The menu switch of many themes, a checkbox before its label, no longer writes `[ ]`
  ([#757](https://github.com/xberg-io/html-to-markdown/issues/757)).
- An output, a meter, a progress bar or a text area is a word of its own in running text, also
  when the source glues it to a word: `<p>x<output>half</output>y</p>` gave `xhalf`, a blank line
  and `y`, and now gives `x half`, a blank line and `y`. The line still ends after the control
  ([#752](https://github.com/xberg-io/html-to-markdown/issues/752)).
- A link whose content gives no text is labelled with the name of the link: its `aria-label`,
  then its `title`. Before, the label was the address of the link. This changes the default
  output for every such link, with or without a graphic:
  `<a href="/page" aria-label="Next page"><i class="fa fa-arrow"></i></a>` gave `[/page](/page)`
  and gives `[Next page](/page)`. A link with no child node is named too:
  `<a href="/page" aria-label="Next page"></a>` gave `[](/page)` and gives `[Next page](/page)`.
  A link with no name keeps its address as its label, or its empty label when it has no child
  node. A link with
  a name is also kept when `inline_data_media = drop_element` removes its content.
- A link into its own page whose content gives no text is left out, whatever that content is
  (a graphic with no text, an empty element, nothing) and whether or not the link has a name. It
  is the icon of a heading permalink or of a "back to top" link, and it leads nowhere else:
  `<h2>Title <a href="#title"><svg>...</svg></a></h2>` gives `## Title`, and
  `<a href="#top" aria-label="Back to top"></a>` gave `[](#top)` and gives nothing. A link is
  into its own page when its address, after it is resolved, differs from the address of the page
  (`base_url`) only by a fragment. A `<base>` element changes what `#part` resolves to, so on such
  a page `#part` can name another document, and that link is kept. With no `base_url`, a written
  `#part` is into its own page when the document has no `<base>` element; with one, the link is
  kept. Such a link that has text is kept with its text.
- A link whose only content is an inline `<svg>` with no text is no longer labelled `SVG Image`.
  The link is kept and labelled by the first rule above:
  `<a href="/page" aria-label="Next"><div><svg>...</svg></div></a>` gives `[Next](/page)`
  ([#750](https://github.com/xberg-io/html-to-markdown/issues/750)).
- A code block keeps the indentation that all its lines share. The converter removed it since the
  fix for [#134](https://github.com/xberg-io/html-to-markdown/issues/134):
  `<pre>  a = 1\n    b = 2\n</pre>` wrote the lines `"a = 1\n  b = 2"` and now writes
  `"  a = 1\n    b = 2"`, as the page shows it. Blank lines at the end of a block are dropped. In a
  list item one blank line at the end stayed and is now dropped too: the middle item of
  `<ul><li>a</li><li><pre><code>b\n\n\n</code></pre></li><li>c</li></ul>` wrote the fence, `b`, a blank
  line and the fence, and now writes the fence, `b` and the fence. A code block in a table cell is
  still one code span and does not keep that indentation
  ([#782](https://github.com/xberg-io/html-to-markdown/issues/782)).
- A fenced code block keeps a blank first line. A browser drops one line feed after the `<pre>` tag
  and shows a second one as a blank line. The converter dropped every line feed at the start of a
  block: `<pre>\n\na\n</pre>` wrote the fence and `a`, and now writes the fence, a blank line and
  `a`. An indented code block does not start with a blank line. Strict white space mode writes the
  start of a block as before.
- A link, highlighted text and an abbreviation inside a code block write their text and no Markdown
  marks, because a code block shows every character as text:
  `<pre>Guido &lt;<a href="/mail">guido</a>&gt;</pre>` wrote `Guido <[guido](/mail)>` and now writes
  `Guido <guido>`. Highlighted text and an abbreviation inside a code span do the same. A link
  inside a code span stays a link, with the code marks around its text
  ([#813](https://github.com/xberg-io/html-to-markdown/issues/813)). An image in a code block or a
  code span writes its alt text, and an inline `<svg>` in code writes its text in place of a
  `data:` image. The link and the image stay in the metadata
  ([#781](https://github.com/xberg-io/html-to-markdown/issues/781)).
- With `extract_metadata` off, an empty `pre` writes nothing in place of an empty fence, as with the
  default options.
- The documentation of `exclude_selectors` names the selector forms that match: a tag name, a
  class, an id, an attribute, `*`, and these joined with no space. A selector with a combinator
  (`.menu a`, `div > p`, `h2 + p`) or a pseudo-class matches nothing and reports no error, and
  the documentation now says so. The conversion is the same as before.

### Fixed

- A bold element that holds only a line break, after bold text, writes its hard break again in a
  block that does not start the output and in a link label:
  `<p>x</p><p><b>a</b><b><br></b><b>c</b></p>` gave `**a** **c**` in the second paragraph and
  gives `**a**`, a hard break and `**c**`, as before. The block that starts the output keeps the
  one space (#502).
- A bold element after bold text that holds two or more line breaks, or a blank element before its
  line break, writes its hard break again at every position:
  `<h1>Notes</h1><p><b>Name</b><b><br><br></b>Ada</p>` gave `**Name** Ada` and gives `**Name**`, a
  hard break and `Ada`, as before
  ([#897](https://github.com/xberg-io/html-to-markdown/issues/897)). Only an element that holds
  one line break and nothing else is the one space of #502.

- Collapse no-break-space tails after empty options and empty or line-end-only inline descendants
  to full-main spacing on every route (#868), retaining literal pre content and strict whitespace.

- Avoid duplicating a space after line-ending text followed by a span containing only silent
  void elements (#868); visible nested breaks and images retain their boundaries.

- Keep the first document base effective when hidden content is dropped before removing a form, matching pages without a removed form.

- Preserve foreign template/noscript descendants of SVG and MathML graphics when excluding page elements with hidden content kept.

- Avoid repeated depth ancestry walks during HTML5 repair and unused inline output-column scans (Refs #830, #862).
  Marker-looking text tails such as `x.` and `x12)` also skip unused column scans. Numeric suffixes
  read only their trailing digit run before proving an adjacent text prefix cannot start a marker;
  whitespace-separated markers and all-blank tails keep the existing fallback. Growing digit runs
  still require suffix scanning. Unmarked `mark` elements with no children or only direct blank
  text no longer scan a growing prefix for unused inline line state. Comments, nested tags,
  encoded text and visible form feeds retain their ordinary child context.
  Topology changes and live marker columns retain their existing limits and behavior.
  Repair detection reads the parser tree directly, building topology maps only for the selected
  conversion tree; mandatory HTML5 repair, text guards and parser limits remain in effect.

- Self-closing raw-text and inert elements encountered in an HTML head contain their following text.
  Head titles remain metadata; preserved `xmp` retains one container around its literal body
  ([#878](https://github.com/xberg-io/html-to-markdown/issues/878)).
- With form removal enabled, text after an explicit `</form>` stays outside the removed form
  even when a child is still open. Forms without an end tag keep the existing subtree removal.
  Minimal preprocessing, visitor callbacks, possible preserved ancestors and table-contained
  forms retain their existing behavior ([#879](https://github.com/xberg-io/html-to-markdown/issues/879)).

- A `<label>` inside a code block keeps the spaces and the line ends of its text
  ([#822](https://github.com/xberg-io/html-to-markdown/issues/822)).
- A paragraph inside a heading keeps a space between its text and the text after it
  ([#804](https://github.com/xberg-io/html-to-markdown/issues/804)).
- With `convert_as_inline`, a term or a description of a definition list has a space between it
  and the text before it: `<dl><dt>t</dt><dd>d</dd></dl>` gives `t d`, was `td`. The same holds
  in a heading and in a link.
- An `<audio>` or `<video>` gets its link also when `extract_metadata` is `false` and
  `highlight_style` is `none`: `<p>x</p><video src="/v.mp4"></video>` gives `x`, then
  `[video](/v.mp4)`, was `x` only.
- Preserved repaired JSON-LD scripts retain their JSON after slash-separated tag names and
  cannot claim authored bodies through markers joined by bogus-comment removal. Preserved
  script attributes now serialize in key order on both HTML serialization paths
  ([#875](https://github.com/xberg-io/html-to-markdown/issues/875)).

- An unclosed JSON-LD script beginning with a complete JSON value accepted by the JSON parser
  (including scalars at valid JSON boundaries) keeps the markup after that value and its original
  JSON bytes for metadata. Invalid or unrecognized JSON uses
  the existing empty-script fallback ([#875](https://github.com/xberg-io/html-to-markdown/issues/875)).

- Form controls inside code spans keep legends and buttons as separate words, without
  emphasis markers or split code spans in table cells
  ([#815](https://github.com/xberg-io/html-to-markdown/issues/815)).
- Tables containing only media retain their video, audio, frame links and inline graphics
  ([#817](https://github.com/xberg-io/html-to-markdown/issues/817)).
- Indented code blocks inside figures retain their first-line indentation
  ([#819](https://github.com/xberg-io/html-to-markdown/issues/819)).
- Paragraphs inside short quotations retain their block boundaries
  ([#820](https://github.com/xberg-io/html-to-markdown/issues/820)).
- Unclosed markup inside inert and raw-text elements no longer swallows following content;
  document titles and legacy preformatted text retain literal tag text. Plain output now omits
  iframe fallback bodies that were previously included. Tokenization is limited to protected
  bodies and their namespace context, avoiding a full-page pass for a single inert body.
  Tag-shaped text in malformed end-tag comments and comments starting with `<!--!>` or
  `<!---!>` no longer swallows following text or changes literal raw-text bodies.
  In HTML, self-closing
  syntax on `iframe`, `noscript` and `template` does not close the element: following markup
  remains inside it until its closing tag, including markup previously retained from XHTML-style input
  ([#821](https://github.com/xberg-io/html-to-markdown/issues/821)).

- Links inside `code`, `kbd` and `samp` spans keep their destinations outside the code marks,
  including links in table cells. Image labels stay literal, and quotes and hidden templates
  retain their normal behavior ([#813](https://github.com/xberg-io/html-to-markdown/issues/813)).
- Nested tables in a Markdown cell retain their text without nested table delimiters, with
  spaces between cells and surrounding content
  ([#760](https://github.com/xberg-io/html-to-markdown/issues/760)).
- Stray table rows and cells retain their text
  ([#805](https://github.com/xberg-io/html-to-markdown/issues/805)). Empty link destinations
  keep the label as plain text, and empty presentational wrappers follow the same label rule
  as a bare empty link; named labels and icons retain their fallback names.
- An image with no source inside `pre` keeps the space on each side of it. Outside `pre`, one
  space remains when the next text starts with a character reference or follows a comment.
- A stray cell inside a table cell keeps its text.
- A link that holds only an empty `div` or an empty `i`, with no class, gets the empty label, as
  a link that holds an empty `span` does.
- The rule under a table header is as wide as a cell that holds a nested table.
- An image in `code`, `kbd`, `samp` or `pre` text is its alt text on the fast path too, as the
  full converter writes it. The fast path wrote the Markdown image inside the code text.
- Plain text output separates the text of a form control from the words beside it, as the
  Markdown output does. This shows for a control outside a `form` element with the default
  options, and for a control inside one with `remove_forms` off.
  `<p>aaa<select><option>Xone</option><option>Xtwo</option></select>bbb</p>` gave
  `aaaXoneXtwobbb` and now gives `aaa Xone Xtwo bbb`. Each option of a select list or a data
  list is a word of its own. A button, an output, a meter, a progress bar or a text area is a
  word of its own too: `<h1>aaa<button>Xone</button><button>Xtwo</button>bbb</h1>` gave
  `aaaXoneXtwobbb` and now gives `aaa Xone Xtwo bbb`. A word after the `form` or `fieldset`
  element that holds the control is separated too:
  `<p>aaa<fieldset><button>Xone</button></fieldset>bbb</p>` gave `aaaXonebbb` and now gives
  `aaa Xone bbb`. So is a word after a control that holds the end of a block, such as a
  button with an `hr` element in it. No space is written before closing punctuation. In a
  `pre` element a button adds no space, and the options of a select list stay separate
  words. With a visitor, an element that is removed or replaced keeps the space after a
  control before it and leaves no text of its own, and the removal no longer panics inside
  a multi-byte character
  ([#814](https://github.com/xberg-io/html-to-markdown/issues/814)).
- An `option` element with no select list around it is a word of its own in Markdown output and
  in plain text output: `<p>aaa<option>Xone</option>bbb</p>` gave `aaa Xonebbb` and now gives
  `aaa Xone bbb`. The option code no longer writes a space of its own after an opening bracket:
  `<p>(<option>o2</option>w3</p>` gave `( o2w3` and now gives `(o2 w3`, as a select list in that
  place does. A line end of the source before such an option is one space in Markdown
  ([#846](https://github.com/xberg-io/html-to-markdown/issues/846)).
- A `<title>` before the body content of a page with no `<head>` tag is the document title, as
  in a browser. `<title>T</title><div><p>one</p></div>tail` gave `T`, `one` and `tail` as body
  text and no front matter. It now gives the front matter `title: T`, then `one` and `tail`.
  With `extract_metadata` off the title is not written. A `<title>` between `</head>` and the
  body content is the document title too: `<head></head><title>T</title><p>one</p>` gave `T`
  and `one`. A `<title>` after body content does not move. A page whose only metadata is an empty title gets no front matter block:
  `<head><title></title></head><p>one</p>` gave `---`, `---` and `one`, and now gives `one`
  ([#816](https://github.com/xberg-io/html-to-markdown/issues/816)).
- A page with a structured data script keeps its text when a text value of the JSON holds a tag.
  `<script type="application/ld+json">{"a":"<p>"}</script>` in the head made the whole page
  convert to an empty string, and the same script in the body removed the text after it. The
  JSON in the metadata keeps the tags of its values: `{"a":"<p>Nice</p>"}` gave `{"a":"Nice"}`
  and now gives the JSON as written. The end tag of the script can have any spelling a browser
  reads (`</SCRIPT>`, `</script >`, `</script/>`); each of these also gave an empty page. A type
  written with a character reference (`application/ld&#43;json`) is read as structured data
  ([#818](https://github.com/xberg-io/html-to-markdown/issues/818)).
- The options of a select list are separate words instead of one joined word. A select list
  with the options `Quickstart`, `Installation` and `Ruby 101` gave
  `QuickstartInstallationRuby 101` and now gives `Quickstart Installation Ruby 101`; a label, a
  select list and a text area in one form gave `NameOneTwoarea words` and now give
  `Name One Two area words`. Both converters give the same text for output, meter and progress
  elements. Such a control in an inline element (a label, a span, bold text, a custom element)
  stays in its line, as a browser shows it: `<label><button>One</button></label>items` gave
  `Oneitems` and now gives `One items`, and `<span><button>One</button></span>items` gave `One`, a
  blank line and `items`, and now gives `One items`. A block that holds such a control still ends
  the line after it. An input writes no text and adds no space: `<p>Name<input>Mail</p>` gives
  `NameMail`. Inside `pre` and code, a button, an output, a meter, a progress bar or a text area
  adds no space: `<pre>before<button>Go</button>after</pre>` gives `beforeGoafter`. A select list
  there keeps its options as separate words
  ([#752](https://github.com/xberg-io/html-to-markdown/issues/752)).
- The `label` attribute of an option group is no longer written. It is not text of the page: a
  browser shows it only inside the open list. A select list with the groups `Getting Started`
  (option `Quickstart`) and `Build` (option `Commands`) gave `**Getting Started**`, a line break,
  `Quickstart**Build**`, a line break and `Commands`, and now gives `Quickstart Commands`
  ([#776](https://github.com/xberg-io/html-to-markdown/issues/776)).
- An element with no end tag ends where the HTML standard says: at the end tag of its parent, or
  at a start tag that cannot be its content. Before, a paragraph with no end tag stayed open after
  its parent ended, so each `<div class="note"><p>Note</div>` put the rest of the page two levels
  deeper, and after 30 such blocks the page was cut at the depth limit with a
  `depth_limit_exceeded` warning. A page of 80 such blocks and a footer gave 30 notes and no
  footer; it gives 80 notes and the footer, with no warning. This changes the default output for
  other pages that omit an end tag: `<div><p>one</div>tail` gave `onetail` and gives `one`, a
  blank line, `tail`. `<blockquote><p>quoted</blockquote><p>after</p>` gave `after` inside the
  quote and gives it after the quote. A paragraph after a table whose last cell has no end tag
  was written into that cell and is written after the table.
  `<nav><p>one</nav><aside><p>two</aside>tail` gave an empty document and gives `two` and `tail`.
  `<table><thead><tr><th>a<th>b<tbody><tr><td>c<td>d</table>` gave a table of one cell and gives
  both rows. A document with no `</head>` wrote its title into the body, or wrote nothing with
  `extract_metadata = false`; it writes its body. `<p><ruby>a<rt>b<rt>c</ruby> after` gave
  `a(b(c after))` and gives `a(b)(c) after`. `<h2>one<h3>two</h3>three` gave `## onetwothree` and
  gives two headings and a paragraph. `<p>one<blockquote>two</blockquote>three` gave a blank line
  between `one` and the quote and gives none, as the same input with `</p>` written always did.
  A page that ends with an element open converts as the same page with every end tag written:
  `<body><article><p>one</article><header>site</header><p>two</p>` gave `one`, `site` and `two`,
  and gives `one` and `two`, because a `<header>` directly in the body is a page header.
  `<body><main><p>one</main><header>late</header>` loses `late` by the same rule. A page that
  omits an end tag is parsed a second time, by the HTML tree builder. Each of 11 recorded
  Docusaurus pages of 33 to 143 KB takes 1.3 to 6.1 ms more (median 3.2 ms), which is 1.9 to 2.5
  times as long, and the 70 recorded pages together take 290 ms in place of 252 ms. Pages with
  every end tag are not affected. The second parse is given up when it holds more than 512
  elements open, which is the depth a browser builds. Such a page converts as it did before, so
  its omitted end tags are not repaired and it can still lose its tail. A repair that would
  lose text is not used: the text of the page is counted before and after the second parse, and
  a page that comes back with less text converts as it did before. A page that a `<frameset>`
  replaces is such a page: the tree builder drops the text after `</frameset>`, and the
  converter writes it. The omitted end tags of such a page are not repaired. A fragment with no
  `<body>` tag keeps its top-level `<header>` when it is parsed a second time. Before, the second
  parse read every fragment as a document and dropped that `<header>` as a page header:
  `<header>h</header><b><p>one</p></b>` gave `**one**` and gives `h` and `**one**`, and
  `<header>h</header><div><p>one</div>tail` gives `h`, `one` and `tail`. The depth limit and its
  warning are unchanged for a page that really nests that deep. Past the depth limit, where the
  converter warns, the number of empty tables before the cut can differ; no text is lost. Two
  inputs are not repaired: an element that its parent ended and that gets its own end tag later
  (`<div><p>one</div>two</p>rest</div>tail`), and an unquoted attribute value that runs into an
  end tag (`<div class=a</div>`)
  ([#772](https://github.com/xberg-io/html-to-markdown/issues/772)).
- Markdown and Djot output write one space between the text of a `<button>` and a word or a
  button right beside it when the source has no white space between them, as plain text output
  does. `<p><button>All Methods</button><button>Instance Methods</button></p>` gave
  `All MethodsInstance Methods`. Where the source has white space, the output is the same.
- An inline `<svg>` keeps its text and no longer adds the words `SVG Image`. Its text is its
  `aria-label`, the `<title>` and `<desc>` of the graphic, its `<text>` elements and the HTML in a
  `<foreignObject>`, in document order. Style sheets, scripts, metadata and the content of `<defs>`
  and `<symbol>` are not text, and a `<use>` reference is not followed. A `<switch>` gives the child
  that a reader of English gets. An element with `display="none"` or `visibility="hidden"` gives
  nothing, as hidden text outside a graphic gives nothing. `aria-hidden="true"` removes the label,
  the title and the description. That text is the alt text of the image, and it is what
  `inline_data_media = alt_text_only`, a heading and plain text output write, with the escaping of
  any other text. A graphic with no text writes nothing there, and an image with an empty alt text
  when the payload is kept. An icon link no longer takes the style sheet of its graphic as its
  label ([#750](https://github.com/xberg-io/html-to-markdown/issues/750)).
- A graphic in a heading is written as its text also with `extract_metadata = false` and
  `highlight_style = none`. With those options it was written as a `data:` image, because the fast
  converter has no rule for a heading. It now leaves a page with a graphic in a heading, with a
  hidden element in a graphic, or with a link that has a name and no text, to the full converter
  ([#766](https://github.com/xberg-io/html-to-markdown/issues/766)).
- Two page shapes no longer take quadratic time in the pass that removes hidden elements: many
  tag starts with no end (`<a` and a space, repeated), and many attribute values with no closing quote
  (`<g a="` repeated). A 120 KB page with 40,000 such tag starts in a graphic took 16 seconds;
  200,000 of them now take 20 milliseconds. The pass reads each tag once. A `<` inside a tag is
  part of an attribute value there, so an attribute value that holds markup is no longer cut.
  Other page shapes are still slow
  ([#765](https://github.com/xberg-io/html-to-markdown/issues/765)).

- Text that is only white space no longer makes the conversion fail when `include_document_structure`
  is on, and `build_document_structure` no longer panics on it. The Markdown is the same as with the
  structure off. Neither builder records an empty heading, paragraph or list item
  ([#749](https://github.com/xberg-io/html-to-markdown/issues/749)).
- A code block inside a list item keeps the indentation of every line. A line after a blank line got
  four spaces for each list level in place of its own indentation, so
  `<ol><li><p>Save this:</p><pre>def f(x):\n    if x:\n\n        return 1\n</pre></li></ol>` wrote
  `return 1` at the level of `if x:`. It now writes it eight spaces in, as in the page
  ([#769](https://github.com/xberg-io/html-to-markdown/issues/769)).
- A code block whose lines are separate block elements has one line for each. A `div`, `section` or
  other plain container inside a `pre` starts a line and ends a line, as in a browser, and adds no
  blank line: `<pre><div>a<br></div><div>b<br></div></pre>` wrote `a`, a blank line, `b` and now writes
  `a`, `b`. An empty container is no line. A line feed between two containers is still a blank line,
  because a browser shows one ([#770](https://github.com/xberg-io/html-to-markdown/issues/770)).
- Two or more blank lines in a row inside a fenced code block stay, and so do the spaces at the end of
  a line of code: `<pre>import a\n\n\nclass B:\n</pre>` wrote one blank line and now writes two. The
  rules that fold blank lines and trim line ends still apply to the text outside of code
  ([#783](https://github.com/xberg-io/html-to-markdown/issues/783)).
- With `code_block_style = indented`, a code block that starts a block quote keeps the four spaces of
  its first line. Without them a Markdown reader takes the code for a paragraph:
  `<blockquote><pre>a\nb\n</pre></blockquote>` wrote `> a`, `>     b` and now writes `>     a`,
  `>     b`. With that style the blank lines and the spaces at the end of a line of code also stay, at
  the top level, in a block quote and in a list item: `<pre>a   \n\n\nb\n</pre>` wrote
  `"    a  \n\n    b"` and now writes `"    a   \n\n\n    b"`
  ([#799](https://github.com/xberg-io/html-to-markdown/issues/799)).
- With `code_block_style = indented`, a code block that starts the description of a definition list
  keeps the four spaces of its first line, and a blank line goes between the term and the code:
  the full converter wrote `"t\na\n    b"` for `<dl><dt>t</dt><dd><pre>a\nb\n</pre></dd></dl>`, and
  the full and fast converters now write `"t\n\n    a\n    b"`. The spaces at the end of the last
  line of that code stay too
  ([#799](https://github.com/xberg-io/html-to-markdown/issues/799)).
- Add `expand_abbreviations` and `include_blockquote_citations` options, enabled by default.
- Keep one blank quote line between lists and blocks, preserving blank lines inside code.
- Convert repeated unfinished tags, unclosed hidden elements, and inline list fragments with linear scans.
- Repair a page that ends a paragraph again after the end tag of its parent, or whose head has no end tag, from the first parse with no second tokenizer pass; at 512 levels the repair stops and the input after that point is converted as written, past the node budget of the repair the whole page is converted as written, each with a `malformed_html` warning.

- A line break in the source before an inline element is one space between two words, in every
  container. Before, the words on the two sides of a `<span>` were joined, with an empty span and
  with a span that holds text. This changes the default output:
  `<p>hard to read\n<span id="index-0"></span>docstrings</p>` gave `hard to readdocstrings` and
  gives `hard to read docstrings`, `<p>one\n<span>two</span> three</p>` gave `onetwo three` and
  gives `one two three`, and `<ul><li>one\n<span id="a"></span>two</li></ul>` gave `- onetwo` and
  gives `- one two`. Outside a paragraph the line break before any other inline element was a line
  break, and it is a space now, as a browser shows it: `<div>one\n<b>y</b></div>` gave `one` and
  `**y**` on two lines and gives `one **y**`. A line break before a block stays a line break, and
  so does a line break before an inline element whose content starts with a block
  ([#778](https://github.com/xberg-io/html-to-markdown/issues/778)).

- White space on the two sides of the start of an inline element is one space, and it goes
  outside the marks of the element: `<p>one <b> y</b>two</p>` gave `one  **y**two` with two spaces
  and gives `one **y**two`. The same holds for `<kbd>`, `<samp>`, `<abbr>`, `<dfn>`, `<del>`,
  `<ins>`, `<mark>`, `<sub>` and `<sup>`. At the start of a line such an element starts with no
  space: `<div>a<br><sup> x</sup></div>` gave a space and `x` on the second line and gives `x`.

- A line break is no space when an element or a comment stands between it and a zero-width space,
  as in a browser: the zero-width space is a place where a line can break, so the two parts are
  one word. `<p>one \n <span></span>&#8203;two</p>` gave `one`, a space, the zero-width space and
  `two`, and gives `one`, the zero-width space and `two`. The line break can be the last content
  of an element that only wraps text: `<p><span>one\n</span>&#8203;two</p>` gave `one`, a space,
  the zero-width space and `two`, and gives `one`, the zero-width space and `two`. Two or more
  line breaks are one line break there: `<p>one\n\n<span></span>&#8203;two</p>` gave two
  paragraphs and gives one word. A space that is not a line break stays. The converter keeps the
  space before a zero-width space only when the `style` attribute of the element between them, or
  of an element around them, sets `display` or `white-space`:
  `<p>one\n<span style="display:inline-block"></span>&#8203;two</p>` keeps the space, and
  `<p>one\n<span style="color:red"></span>&#8203;two</p>` gives one word. A line break directly
  before the zero-width space in the same text is not changed: `<p>one\n&#8203;two</p>` keeps its
  line break.

- A `<footer>`, a `<section>`, an `<article>`, an `<aside>`, a `<header>` and a `<main>` start with
  no space. White space at the start of a block is no space, and the full converter wrote one
  there. This changes the default output: `x<footer> Logo</footer>` gave `x` and then `Logo` with
  a space at the start of its line, and gives `x` and then `Logo` with none. The same holds for an
  inline element at the start: `x<footer><b> Logo</b></footer>` gave a space and `**Logo**` and
  gives `**Logo**`.

- The strict white space mode writes what it wrote before these changes.

- The white space after an image, an inline graphic, a video or a form control at the start of a
  document is kept. This changes the default output: `<p><img src="/i.png" alt="alt"> text</p>`
  gave `![alt](/i.png)text` and gives `![alt](/i.png) text`, and
  `<p><a href="/x"><img src="/i.png" alt="alt"> text</a></p>` gave `[![alt](/i.png)text](/x)` and
  gives `[![alt](/i.png) text](/x)`. With no white space in the source the output has none
  ([#762](https://github.com/xberg-io/html-to-markdown/issues/762)).

- Blocks inside a link label or a heading are separate words at every depth of nesting. This
  changes the default output:
  `<a href="/x"><div><div>Next</div><div>Cross-references</div></div></a>` gave
  `[NextCross-references](/x)` and gives `[Next Cross-references](/x)`, and
  `<h2><p>a</p><p>b</p></h2>` gave `## ab` and gives `## a b`. Inline content beside a block in a
  link no longer gets a space that the source does not have:
  `<a href="/x"><b>H</b>ello<div>x</div></a>` gave `[**H** ello x](/x)` and gives
  `[**H**ello x](/x)`. The text of an image stays a word of its own there:
  `<a href="/x"><img src="/i.png" alt="Logo"><span>Docs</span><p>desc</p></a>` gives
  `[Logo Docs desc](/x)`, as before
  ([#751](https://github.com/xberg-io/html-to-markdown/issues/751)).

- An inline element that holds only a tab is one space: `<p>one<span>\t</span>two</p>` gave `one`,
  a tab and `two`, and gives `one two`.

- White space on the two sides of an element that writes nothing is one space, also in a table
  cell: `<p>one <span id="a"></span> two</p>` gave `one  two` with two spaces and gives `one two`,
  and `<p><span>one </span> two</p>` does the same. The rule holds for every element that writes
  nothing: an image that `inline_data_media: DropElement` removes, a link with no name, an
  element that a visitor skips. With `DropElement`,
  `<p>Before <img src="data:image/png;base64,AAAA" alt="icon"> after</p>` gave `Before  after`
  and gives `Before after`.

- A no-break space in an element of its own is kept after a space:
  `<p>one <span>&nbsp;</span> two</p>` gave `one  two` and gives `one`, a space, the no-break
  space, a space and `two`. A no-break space in running text is written as a space, as before.
  In a link label a no-break space beside a space is one space on both converters.

- A no-break space that starts a text is kept after a space when an element with no text stands
  between the two: `<p>a <span></span>&nbsp;b</p>` and `<p>a <img>&nbsp;b</p>` give `a`, two
  spaces and `b`, as a browser shows them. `&nbsp;`, `&#160;`, `&#xA0;` and the character do the
  same. An element that holds only white space has no text: `<p>a <span> </span>&nbsp;b</p>`
  gives the same. After a `span` whose text ends with a space the no-break space is kept too:
  `<p>a <span>x </span>&nbsp;b</p>` gives `a x`, two spaces and `b`. A line end before an empty
  `span` and the no-break space after it are one space. After a `<br>` in a heading and at the
  start of an element the no-break space is still the one space.
  After a `<br>` in a table cell the no-break space is kept, also in a
  heading in the cell: `<td>a<br>&nbsp;b</td>` gives `a`, two spaces and `b`, as before. Inside
  one text, and with only a comment between the two, a space and a no-break space are one
  space, as before.
- Plain text output writes each term and each description of a definition list as a block of its
  own, as Markdown output does. Before, the words joined:
  `<dl><dt>Bread</dt><dd>Baked dough.</dd></dl>` gave `BreadBaked dough.`. A `<dt>` or a `<dd>`
  outside a `<dl>` is a block too.
- Plain text output writes the caption of a table as a block of its own before the rows. Before,
  the caption text was lost, and a table with only a caption wrote nothing. A caption that
  `exclude_selectors` names is not written.
- A visitor sees a form inside a heading again, as in 3.17.2. Before, the form text stayed in the
  heading and the visitor was not called. With no visitor the output is the same as before
  ([#906](https://github.com/xberg-io/html-to-markdown/issues/906)).

## [3.17.2] - 2026-10-06

### Changed

- Rust dependencies and all generated bindings, documentation, test applications and E2E suites
  were refreshed with Alef 0.105.0.

### Fixed

- HTML highlight output now preserves leading and trailing whitespace inside `<mark>` boundaries
  ([#744](https://github.com/xberg-io/html-to-markdown/issues/744)).
- Whitespace between adjacent inline images is preserved instead of joining their Markdown output
  ([#746](https://github.com/xberg-io/html-to-markdown/issues/746)).
- Blank lines in image alternative text are encoded without losing line feeds or producing invalid
  Markdown image labels ([#747](https://github.com/xberg-io/html-to-markdown/issues/747)).

## [3.17.1] - 2026-10-05

### Fixed

- Caller-provided `base_url` values now resolve relative URLs without being emitted as document
  `base` metadata when the source has no `<base href>`
  ([#743](https://github.com/xberg-io/html-to-markdown/issues/743)).

## [3.17.0] - 2026-10-04

### Added

- Structure extraction now records inline annotations during the conversion traversal, including
  links and inline formatting, while preserving visitor, exclusion and depth semantics
  ([#741](https://github.com/xberg-io/html-to-markdown/issues/741)).
- The WASM converter now rejects inputs above a configurable 2 MiB default limit with a typed
  error, preventing unexpectedly large allocations in browser and edge runtimes
  ([#508](https://github.com/xberg-io/html-to-markdown/issues/508)).

### Changed

- WASM class-valued getters and setters now use explicit detached-copy semantics; callers reassign
  modified values rather than mutating an ineffective borrowed wrapper
  ([#729](https://github.com/xberg-io/html-to-markdown/issues/729)).
- Conversion reuses validated parser state and precomputed sibling context, and raw-text stripping
  uses byte-search skipping, reducing repeated DOM and scan work without changing output
  ([#649](https://github.com/xberg-io/html-to-markdown/issues/649),
  [#715](https://github.com/xberg-io/html-to-markdown/issues/715)).
- Rust and polyglot dependencies, supported toolchains and generated bindings were refreshed; Alef
  is pinned to 0.103.14.
- CI now uses baseline-free quality gates, stricter delegated-workflow checks and reliable benchmark
  timing and regression thresholds
  ([#736](https://github.com/xberg-io/html-to-markdown/issues/736),
  [#738](https://github.com/xberg-io/html-to-markdown/issues/738)).

### Fixed

- Lists, task items, block quotes and wrapped output now preserve markers, indentation, hard breaks
  and block boundaries across nested and inline containers
  ([#594](https://github.com/xberg-io/html-to-markdown/issues/594),
  [#603](https://github.com/xberg-io/html-to-markdown/issues/603),
  [#604](https://github.com/xberg-io/html-to-markdown/issues/604),
  [#607](https://github.com/xberg-io/html-to-markdown/issues/607),
  [#611](https://github.com/xberg-io/html-to-markdown/issues/611),
  [#612](https://github.com/xberg-io/html-to-markdown/issues/612),
  [#613](https://github.com/xberg-io/html-to-markdown/issues/613),
  [#614](https://github.com/xberg-io/html-to-markdown/issues/614),
  [#615](https://github.com/xberg-io/html-to-markdown/issues/615),
  [#616](https://github.com/xberg-io/html-to-markdown/issues/616),
  [#617](https://github.com/xberg-io/html-to-markdown/issues/617),
  [#619](https://github.com/xberg-io/html-to-markdown/issues/619),
  [#620](https://github.com/xberg-io/html-to-markdown/issues/620),
  [#622](https://github.com/xberg-io/html-to-markdown/issues/622),
  [#623](https://github.com/xberg-io/html-to-markdown/issues/623),
  [#625](https://github.com/xberg-io/html-to-markdown/issues/625),
  [#626](https://github.com/xberg-io/html-to-markdown/issues/626),
  [#627](https://github.com/xberg-io/html-to-markdown/issues/627),
  [#629](https://github.com/xberg-io/html-to-markdown/issues/629),
  [#630](https://github.com/xberg-io/html-to-markdown/issues/630),
  [#631](https://github.com/xberg-io/html-to-markdown/issues/631),
  [#633](https://github.com/xberg-io/html-to-markdown/issues/633),
  [#634](https://github.com/xberg-io/html-to-markdown/issues/634),
  [#635](https://github.com/xberg-io/html-to-markdown/issues/635),
  [#636](https://github.com/xberg-io/html-to-markdown/issues/636),
  [#637](https://github.com/xberg-io/html-to-markdown/issues/637),
  [#643](https://github.com/xberg-io/html-to-markdown/issues/643),
  [#650](https://github.com/xberg-io/html-to-markdown/issues/650),
  [#651](https://github.com/xberg-io/html-to-markdown/issues/651),
  [#653](https://github.com/xberg-io/html-to-markdown/issues/653),
  [#654](https://github.com/xberg-io/html-to-markdown/issues/654),
  [#655](https://github.com/xberg-io/html-to-markdown/issues/655),
  [#657](https://github.com/xberg-io/html-to-markdown/issues/657),
  [#658](https://github.com/xberg-io/html-to-markdown/issues/658),
  [#659](https://github.com/xberg-io/html-to-markdown/issues/659),
  [#662](https://github.com/xberg-io/html-to-markdown/issues/662),
  [#668](https://github.com/xberg-io/html-to-markdown/issues/668),
  [#669](https://github.com/xberg-io/html-to-markdown/issues/669),
  [#674](https://github.com/xberg-io/html-to-markdown/issues/674),
  [#675](https://github.com/xberg-io/html-to-markdown/issues/675),
  [#678](https://github.com/xberg-io/html-to-markdown/issues/678),
  [#680](https://github.com/xberg-io/html-to-markdown/issues/680),
  [#681](https://github.com/xberg-io/html-to-markdown/issues/681),
  [#686](https://github.com/xberg-io/html-to-markdown/issues/686),
  [#734](https://github.com/xberg-io/html-to-markdown/issues/734)).
- Markdown and Djot escaping now keeps literal markers, rule-like text, table delimiters, code-span
  backticks and hard breaks valid in their surrounding container
  ([#624](https://github.com/xberg-io/html-to-markdown/issues/624),
  [#638](https://github.com/xberg-io/html-to-markdown/issues/638),
  [#661](https://github.com/xberg-io/html-to-markdown/issues/661),
  [#688](https://github.com/xberg-io/html-to-markdown/issues/688),
  [#689](https://github.com/xberg-io/html-to-markdown/issues/689),
  [#697](https://github.com/xberg-io/html-to-markdown/issues/697),
  [#705](https://github.com/xberg-io/html-to-markdown/issues/705),
  [#706](https://github.com/xberg-io/html-to-markdown/issues/706),
  [#707](https://github.com/xberg-io/html-to-markdown/issues/707),
  [#708](https://github.com/xberg-io/html-to-markdown/issues/708),
  [#709](https://github.com/xberg-io/html-to-markdown/issues/709),
  [#710](https://github.com/xberg-io/html-to-markdown/issues/710),
  [#713](https://github.com/xberg-io/html-to-markdown/issues/713),
  [#735](https://github.com/xberg-io/html-to-markdown/issues/735)).
- Tables and headings now retain surrounding text, block boundaries, checkboxes and nested content
  consistently between the full and fast converters
  ([#628](https://github.com/xberg-io/html-to-markdown/issues/628),
  [#645](https://github.com/xberg-io/html-to-markdown/issues/645),
  [#646](https://github.com/xberg-io/html-to-markdown/issues/646),
  [#647](https://github.com/xberg-io/html-to-markdown/issues/647),
  [#679](https://github.com/xberg-io/html-to-markdown/issues/679),
  [#692](https://github.com/xberg-io/html-to-markdown/issues/692),
  [#702](https://github.com/xberg-io/html-to-markdown/issues/702),
  [#722](https://github.com/xberg-io/html-to-markdown/issues/722),
  [#723](https://github.com/xberg-io/html-to-markdown/issues/723),
  [#724](https://github.com/xberg-io/html-to-markdown/issues/724),
  [#725](https://github.com/xberg-io/html-to-markdown/issues/725),
  [#730](https://github.com/xberg-io/html-to-markdown/issues/730),
  [#732](https://github.com/xberg-io/html-to-markdown/issues/732)).
- Hard line breaks now remain in place across source whitespace, inline buffers, links and both
  Markdown and Djot output
  ([#690](https://github.com/xberg-io/html-to-markdown/issues/690),
  [#691](https://github.com/xberg-io/html-to-markdown/issues/691),
  [#693](https://github.com/xberg-io/html-to-markdown/issues/693),
  [#696](https://github.com/xberg-io/html-to-markdown/issues/696),
  [#698](https://github.com/xberg-io/html-to-markdown/issues/698),
  [#704](https://github.com/xberg-io/html-to-markdown/issues/704),
  [#711](https://github.com/xberg-io/html-to-markdown/issues/711),
  [#718](https://github.com/xberg-io/html-to-markdown/issues/718)).
- Metadata, preprocessing and URL handling now preserve effective base URLs and titles, remove page
  headers as configured, and ignore link-like text inside raw-text elements
  ([#608](https://github.com/xberg-io/html-to-markdown/issues/608),
  [#716](https://github.com/xberg-io/html-to-markdown/issues/716),
  [#719](https://github.com/xberg-io/html-to-markdown/issues/719),
  [#739](https://github.com/xberg-io/html-to-markdown/issues/739),
  [#740](https://github.com/xberg-io/html-to-markdown/issues/740)).
- The fast converter builds cleanly without default features, and generated R reference pages now
  match the public API
  ([#593](https://github.com/xberg-io/html-to-markdown/issues/593),
  [#596](https://github.com/xberg-io/html-to-markdown/issues/596)).

## Archives

- [3.16.0 through 3.14.0](changelog-archive-6.md)
- [3.13.0 through 3.11.5](changelog-archive-1.md)
- [3.11.4 through 3.6.21](changelog-archive-2.md)
- [3.6.20 through 3.2.0](changelog-archive-3.md)
- [3.1.0 through 2.14.1](changelog-archive-4.md)
- [2.14.0 through 1.x](changelog-archive-5.md)
