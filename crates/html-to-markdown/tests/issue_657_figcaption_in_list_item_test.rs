#![allow(missing_docs)]

use html_to_markdown_rs::{CodeBlockStyle, ConversionOptions, TierStrategy, WhitespaceMode, convert};

const FIGURE: &str = "<figure><img src=\"a.png\" alt=\"A\"><figcaption>Cap</figcaption></figure>";

fn assert_with(options: &ConversionOptions, html: &str, expected: &str) {
    for tier_strategy in [TierStrategy::Auto, TierStrategy::Tier2] {
        let options = ConversionOptions {
            extract_metadata: false,
            tier_strategy,
            ..options.clone()
        };
        let label = format!(
            "{tier_strategy:?} {:?} {:?}: {html}",
            options.code_block_style, options.whitespace_mode
        );
        let actual = convert(html, Some(options))
            .expect("conversion should succeed")
            .content
            .unwrap_or_default();
        assert_eq!(actual, expected, "{label}");
    }
}

fn assert_markdown(html: &str, expected: &str) {
    assert_with(&ConversionOptions::default(), html, expected);
}

/// Fenced and indented code blocks, each with normalized and strict white space.
fn assert_in_all_modes(html: &str, expected: &str) {
    for code_block_style in [CodeBlockStyle::Backticks, CodeBlockStyle::Indented] {
        for whitespace_mode in [WhitespaceMode::Normalized, WhitespaceMode::Strict] {
            let options = ConversionOptions {
                code_block_style,
                whitespace_mode,
                ..ConversionOptions::default()
            };
            assert_with(&options, html, expected);
        }
    }
}

#[test]
fn should_keep_a_caption_and_the_items_after_it_in_the_list() {
    assert_in_all_modes(
        &format!("<ol><li>Open it.{FIGURE}</li><li>Save.</li></ol>"),
        "1. Open it.\n\n   ![A](a.png)\n\n   *Cap*\n2. Save.\n",
    );
    assert_in_all_modes(
        "<ol><li>x<figure>\n    <img src=\"a.png\" alt=\"A\">\n    <figcaption>Cap</figcaption>\n</figure></li><li>y</li></ol>",
        "1. x\n\n   ![A](a.png)\n\n   *Cap*\n2. y\n",
    );
}

#[test]
fn should_keep_the_text_after_a_caption_in_the_item() {
    assert_markdown(
        &format!("<ul><li>x{FIGURE}<p>After</p></li></ul>"),
        "- x\n\n  ![A](a.png)\n\n  *Cap*\n\n  After\n",
    );
}

#[test]
fn should_keep_a_caption_after_a_code_block_in_the_item() {
    assert_markdown(
        "<ul><li>x<figure><pre>c</pre><figcaption>Cap</figcaption></figure></li></ul>",
        "- x\n\n  ```\n  c\n  ```\n\n  *Cap*\n",
    );
}

/// The converter writes this image outside the item, so the caption stays there with it.
#[test]
fn should_keep_a_caption_next_to_an_image_outside_the_item() {
    let item = format!("<li><table><tr><td>1</td></tr></table>{FIGURE}</li>");
    assert_markdown(
        &format!("<ul><li>a<ul><li>b<ul>{item}</ul></li></ul></li></ul>"),
        "- a\n  * b\n\n    +\n      | 1 |\n      | --- |\n\n![A](a.png)\n\n*Cap*\n",
    );
}

#[test]
fn should_keep_an_image_after_a_paragraph_and_its_caption_in_the_item() {
    assert_in_all_modes(
        "<ol start=\"10\"><li>x<figure><p>p</p><img src=\"a.png\" alt=\"A\"><figcaption>Cap</figcaption></figure></li></ol>",
        "10. x\n\n    p\n\n    ![A](a.png)\n\n    *Cap*\n",
    );
}

/// With one space of the indent gone, the image was read as an indented code block here.
#[test]
fn should_keep_an_image_after_a_caption_in_the_item() {
    assert_in_all_modes(
        "<ol start=\"100\"><li>x<figure><figcaption>Cap</figcaption><img src=\"a.png\" alt=\"A\"></figure></li><li>y</li></ol>",
        "100. x\n\n     *Cap*\n\n     ![A](a.png)\n101. y\n",
    );
}

#[test]
fn should_keep_a_caption_after_images_on_separate_lines_in_the_item() {
    assert_in_all_modes(
        "<ul><li>x<figure>\n<img src=\"a.png\" alt=\"A\">\n<img src=\"b.png\" alt=\"B\">\n<figcaption>Cap</figcaption>\n</figure></li><li>y</li></ul>",
        "- x\n\n  ![A](a.png)![B](b.png)\n\n  *Cap*\n- y\n",
    );
}

#[test]
fn should_not_turn_a_caption_that_opens_the_figure_into_code() {
    assert_in_all_modes(
        "<ol start=\"10\"><li><figure> <figcaption>Cap</figcaption><p>t</p></figure></li></ol>",
        "10. *Cap*\n\n    t\n",
    );
    assert_in_all_modes(
        "<ul><li>a<ul><li>b<figure> <figcaption>Cap</figcaption><p>t</p></figure></li></ul></li></ul>",
        "- a\n  * b\n\n    *Cap*\n\n    t\n",
    );
    assert_in_all_modes(
        "<ol start=\"10\"><li>x<figure>\n    <figcaption>Cap</figcaption>\n    <p>t</p>\n</figure></li></ol>",
        "10. x\n\n    *Cap*\n\n    t\n",
    );
}

#[test]
fn should_keep_the_other_blocks_of_a_figure_in_the_item() {
    assert_markdown(
        "<ul><li>x</li><li><table><tr><td>1</td></tr></table><figure><pre>a\nb</pre><p>p</p></figure></li></ul>",
        "- x\n-\n    | 1 |\n    | --- |\n\n  ```\n  a\n  b\n  ```\n\n  p\n",
    );
    let strict = ConversionOptions {
        whitespace_mode: WhitespaceMode::Strict,
        ..ConversionOptions::default()
    };
    assert_with(
        &strict,
        "<ul><li>x</li><li> <figure><p>a</p><p>b</p></figure></li></ul>",
        "- x\n- a\n\n  b\n",
    );
    assert_with(
        &strict,
        "<ul><li>x</li><li> <figure><figcaption>Cap</figcaption><p>b</p></figure></li></ul>",
        "- x\n- *Cap*\n\n  b\n",
    );
}

#[test]
fn should_leave_a_figure_outside_a_list_as_it_is() {
    assert_in_all_modes(
        "<figure>\n    <img src=\"a.png\" alt=\"A\">\n    <figcaption>Cap</figcaption>\n</figure><p>next</p>",
        "![A](a.png)\n\n*Cap*\n\nnext\n",
    );
    assert_in_all_modes(
        "<figure><figcaption>Cap</figcaption> <img src=\"a.png\" alt=\"A\"></figure>",
        "*Cap*\n\n![A](a.png)\n",
    );
}

/// Two images on separate lines and their caption.
const TWO_IMAGES: &str = "<img src=\"a.png\" alt=\"A\">\n<img src=\"b.png\" alt=\"B\">\n<figcaption>Cap</figcaption>";

/// What stands before `TWO_IMAGES` in these cases, longer than the images.
const LONG: &str = "a paragraph that is longer than the two images that follow it in the other buffer";

fn expected_after_long() -> String {
    format!("- x\n\n  {LONG}\n\n  *One*\n\n  ![A](a.png)![B](b.png)\n\n  *Cap*\n")
}

#[test]
fn should_read_the_images_of_each_block_of_a_figure_from_its_own_start() {
    assert_markdown(
        &format!(
            "<ul><li>x<figure><section><p>{LONG}</p><figcaption>One</figcaption></section>\
             <section>{TWO_IMAGES}</section></figure></li></ul>"
        ),
        &expected_after_long(),
    );
}

#[test]
fn should_keep_the_caption_of_a_list_item_in_a_figure_at_that_item() {
    assert_markdown(
        "<ul><li>x<figure><ul><li><p>y</p><figcaption>Cap</figcaption></li></ul></figure></li></ul>",
        "- x\n\n  * y\n\n    *Cap*\n",
    );
}

#[cfg(feature = "visitor")]
mod visitor {
    use super::*;
    use html_to_markdown_rs::visitor::{HtmlVisitor, NodeContext, VisitResult};
    use std::sync::{Arc, Mutex};

    #[derive(Debug)]
    struct SkipAtEnd;

    impl HtmlVisitor for SkipAtEnd {
        fn visit_element_end(&mut self, context: &NodeContext<'_>, _: &str) -> VisitResult {
            if context.tag_name == "x-cut" {
                VisitResult::Skip
            } else {
                VisitResult::Continue
            }
        }
    }

    #[test]
    fn should_join_the_images_written_where_a_visitor_removed_an_element() {
        let html = format!(
            "<ul><li>x<figure><x-cut><p>{LONG}</p><figcaption>old</figcaption></x-cut>{TWO_IMAGES}</figure></li></ul>"
        );
        assert_with(
            &ConversionOptions {
                visitor: Some(Arc::new(Mutex::new(SkipAtEnd))),
                ..ConversionOptions::default()
            },
            &html,
            "- x\n\n  ![A](a.png)![B](b.png)\n\n  *Cap*\n",
        );
    }
}

/// Issue #1029: the item of a list in a figure is not the item the figure is in.
#[test]
fn should_keep_a_caption_after_two_images_in_a_list_item_in_a_figure() {
    let list =
        "<ul><li><img src=\"a.png\" alt=\"a\">\n<img src=\"b.png\" alt=\"b\"><figcaption>c</figcaption></li></ul>";
    assert_in_all_modes(
        &format!("<figure>{list}</figure>"),
        "- ![a](a.png)![b](b.png)\n\n  *c*\n",
    );
    assert_in_all_modes(
        &format!("<ul><li><figure>{list}</figure></li></ul>"),
        "- * ![a](a.png)![b](b.png)\n\n    *c*\n",
    );
}

#[test]
fn should_keep_the_space_after_a_marker_before_an_image_in_a_figure() {
    assert_in_all_modes(
        "<figure><ol start=\"10\"><li><img src=\"a.png\" alt=\"a\"></li></ol></figure>",
        "10. ![a](a.png)\n",
    );
    assert_in_all_modes(
        "<figure><ul><li><input type=\"checkbox\" checked> <img src=\"a.png\" alt=\"a\"></li></ul></figure>",
        "- [x] ![a](a.png)\n",
    );
}

#[test]
fn should_keep_the_space_after_a_marker_in_a_quote_in_a_figure() {
    let list = "<ul><li><img src=\"a.png\" alt=\"a\"></li></ul>";
    assert_in_all_modes(
        &format!("<figure><blockquote>{list}</blockquote></figure>"),
        "> - ![a](a.png)\n",
    );
    assert_in_all_modes(
        &format!("<figure><blockquote><blockquote>{list}</blockquote></blockquote></figure>"),
        "> > - ![a](a.png)\n",
    );
}
