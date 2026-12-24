//! A visitor that sees no mark of a code block (see [`super::CodeBlocks`]).

use std::borrow::Cow;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard};

use super::CodeBlocks;
use crate::visitor::{HtmlVisitor, NodeContext, VisitResult, VisitorHandle};

/// Hands every call on to `visitor`, with the marks taken out of each string.
#[derive(Debug)]
struct Unmarked {
    visitor: VisitorHandle,
    marks: super::Marks,
}

impl Unmarked {
    fn inner(&self) -> MutexGuard<'_, dyn HtmlVisitor + Send + 'static> {
        self.visitor.lock().expect("visitor mutex poisoned")
    }

    fn strip<'t>(&self, text: &'t str) -> Cow<'t, str> {
        self.marks.strip(text)
    }
}

/// `visitor` as the converter calls it while its output holds the marks of `blocks`.
pub fn without_marks(visitor: VisitorHandle, blocks: &Rc<CodeBlocks>) -> VisitorHandle {
    Arc::new(Mutex::new(Unmarked {
        visitor,
        marks: blocks.marks(),
    }))
}

impl HtmlVisitor for Unmarked {
    fn visit_text(&mut self, ctx: &NodeContext<'_>, text: &str) -> VisitResult {
        self.inner().visit_text(ctx, &self.strip(text))
    }

    fn visit_element_start(&mut self, ctx: &NodeContext<'_>) -> VisitResult {
        self.inner().visit_element_start(ctx)
    }

    fn visit_element_end(&mut self, ctx: &NodeContext<'_>, output: &str) -> VisitResult {
        self.inner().visit_element_end(ctx, &self.strip(output))
    }

    fn visit_link(&mut self, ctx: &NodeContext<'_>, href: &str, text: &str, title: Option<&str>) -> VisitResult {
        self.inner().visit_link(
            ctx,
            &self.strip(href),
            &self.strip(text),
            title.map(|text| self.strip(text)).as_deref(),
        )
    }

    fn visit_image(&mut self, ctx: &NodeContext<'_>, src: &str, alt: &str, title: Option<&str>) -> VisitResult {
        self.inner().visit_image(
            ctx,
            &self.strip(src),
            &self.strip(alt),
            title.map(|text| self.strip(text)).as_deref(),
        )
    }

    fn visit_heading(&mut self, ctx: &NodeContext<'_>, level: u32, text: &str, id: Option<&str>) -> VisitResult {
        self.inner().visit_heading(
            ctx,
            level,
            &self.strip(text),
            id.map(|text| self.strip(text)).as_deref(),
        )
    }

    fn visit_code_block(&mut self, ctx: &NodeContext<'_>, lang: Option<&str>, code: &str) -> VisitResult {
        self.inner()
            .visit_code_block(ctx, lang.map(|text| self.strip(text)).as_deref(), &self.strip(code))
    }

    fn visit_code_inline(&mut self, ctx: &NodeContext<'_>, code: &str) -> VisitResult {
        self.inner().visit_code_inline(ctx, &self.strip(code))
    }

    fn visit_list_item(&mut self, ctx: &NodeContext<'_>, ordered: bool, marker: &str, text: &str) -> VisitResult {
        self.inner()
            .visit_list_item(ctx, ordered, &self.strip(marker), &self.strip(text))
    }

    fn visit_list_start(&mut self, ctx: &NodeContext<'_>, ordered: bool) -> VisitResult {
        self.inner().visit_list_start(ctx, ordered)
    }

    fn visit_list_end(&mut self, ctx: &NodeContext<'_>, ordered: bool, output: &str) -> VisitResult {
        self.inner().visit_list_end(ctx, ordered, &self.strip(output))
    }

    fn visit_table_start(&mut self, ctx: &NodeContext<'_>) -> VisitResult {
        self.inner().visit_table_start(ctx)
    }

    fn visit_table_row(&mut self, ctx: &NodeContext<'_>, cells: &[String], is_header: bool) -> VisitResult {
        self.inner().visit_table_row(
            ctx,
            &cells
                .iter()
                .map(|text| self.strip(text).into_owned())
                .collect::<Vec<_>>(),
            is_header,
        )
    }

    fn visit_table_end(&mut self, ctx: &NodeContext<'_>, output: &str) -> VisitResult {
        self.inner().visit_table_end(ctx, &self.strip(output))
    }

    fn visit_blockquote(&mut self, ctx: &NodeContext<'_>, content: &str, depth: usize) -> VisitResult {
        self.inner().visit_blockquote(ctx, &self.strip(content), depth)
    }

    fn visit_strong(&mut self, ctx: &NodeContext<'_>, text: &str) -> VisitResult {
        self.inner().visit_strong(ctx, &self.strip(text))
    }

    fn visit_emphasis(&mut self, ctx: &NodeContext<'_>, text: &str) -> VisitResult {
        self.inner().visit_emphasis(ctx, &self.strip(text))
    }

    fn visit_strikethrough(&mut self, ctx: &NodeContext<'_>, text: &str) -> VisitResult {
        self.inner().visit_strikethrough(ctx, &self.strip(text))
    }

    fn visit_underline(&mut self, ctx: &NodeContext<'_>, text: &str) -> VisitResult {
        self.inner().visit_underline(ctx, &self.strip(text))
    }

    fn visit_subscript(&mut self, ctx: &NodeContext<'_>, text: &str) -> VisitResult {
        self.inner().visit_subscript(ctx, &self.strip(text))
    }

    fn visit_superscript(&mut self, ctx: &NodeContext<'_>, text: &str) -> VisitResult {
        self.inner().visit_superscript(ctx, &self.strip(text))
    }

    fn visit_mark(&mut self, ctx: &NodeContext<'_>, text: &str) -> VisitResult {
        self.inner().visit_mark(ctx, &self.strip(text))
    }

    fn visit_line_break(&mut self, ctx: &NodeContext<'_>) -> VisitResult {
        self.inner().visit_line_break(ctx)
    }

    fn visit_horizontal_rule(&mut self, ctx: &NodeContext<'_>) -> VisitResult {
        self.inner().visit_horizontal_rule(ctx)
    }

    fn visit_custom_element(&mut self, ctx: &NodeContext<'_>, tag_name: &str, html: &str) -> VisitResult {
        self.inner()
            .visit_custom_element(ctx, &self.strip(tag_name), &self.strip(html))
    }

    fn visit_definition_list_start(&mut self, ctx: &NodeContext<'_>) -> VisitResult {
        self.inner().visit_definition_list_start(ctx)
    }

    fn visit_definition_term(&mut self, ctx: &NodeContext<'_>, text: &str) -> VisitResult {
        self.inner().visit_definition_term(ctx, &self.strip(text))
    }

    fn visit_definition_description(&mut self, ctx: &NodeContext<'_>, text: &str) -> VisitResult {
        self.inner().visit_definition_description(ctx, &self.strip(text))
    }

    fn visit_definition_list_end(&mut self, ctx: &NodeContext<'_>, output: &str) -> VisitResult {
        self.inner().visit_definition_list_end(ctx, &self.strip(output))
    }

    fn visit_form(&mut self, ctx: &NodeContext<'_>, action: Option<&str>, method: Option<&str>) -> VisitResult {
        self.inner().visit_form(
            ctx,
            action.map(|text| self.strip(text)).as_deref(),
            method.map(|text| self.strip(text)).as_deref(),
        )
    }

    fn visit_input(
        &mut self,
        ctx: &NodeContext<'_>,
        input_type: &str,
        name: Option<&str>,
        value: Option<&str>,
    ) -> VisitResult {
        self.inner().visit_input(
            ctx,
            &self.strip(input_type),
            name.map(|text| self.strip(text)).as_deref(),
            value.map(|text| self.strip(text)).as_deref(),
        )
    }

    fn visit_button(&mut self, ctx: &NodeContext<'_>, text: &str) -> VisitResult {
        self.inner().visit_button(ctx, &self.strip(text))
    }

    fn visit_audio(&mut self, ctx: &NodeContext<'_>, src: Option<&str>) -> VisitResult {
        self.inner()
            .visit_audio(ctx, src.map(|text| self.strip(text)).as_deref())
    }

    fn visit_video(&mut self, ctx: &NodeContext<'_>, src: Option<&str>) -> VisitResult {
        self.inner()
            .visit_video(ctx, src.map(|text| self.strip(text)).as_deref())
    }

    fn visit_iframe(&mut self, ctx: &NodeContext<'_>, src: Option<&str>) -> VisitResult {
        self.inner()
            .visit_iframe(ctx, src.map(|text| self.strip(text)).as_deref())
    }

    fn visit_details(&mut self, ctx: &NodeContext<'_>, open: bool) -> VisitResult {
        self.inner().visit_details(ctx, open)
    }

    fn visit_summary(&mut self, ctx: &NodeContext<'_>, text: &str) -> VisitResult {
        self.inner().visit_summary(ctx, &self.strip(text))
    }

    fn visit_figure_start(&mut self, ctx: &NodeContext<'_>) -> VisitResult {
        self.inner().visit_figure_start(ctx)
    }

    fn visit_figcaption(&mut self, ctx: &NodeContext<'_>, text: &str) -> VisitResult {
        self.inner().visit_figcaption(ctx, &self.strip(text))
    }

    fn visit_figure_end(&mut self, ctx: &NodeContext<'_>, output: &str) -> VisitResult {
        self.inner().visit_figure_end(ctx, &self.strip(output))
    }
}
