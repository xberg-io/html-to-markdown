//! GHSA-cj6q-7rch-8p8w: a page cannot break a code block out with its own words.
#![cfg(feature = "testkit")]

use comrak::{Arena, Options, nodes::NodeValue, parse_document};
use html_to_markdown_rs::{CodeBlockStyle, ConversionOptions, NewlineStyle, TierStrategy, WhitespaceMode, convert};

const SCRIPT: &str = "&lt;script&gt;alert(1)&lt;/script&gt;";
const TAG: &str = "&lt;zz&gt;";

fn options() -> ConversionOptions {
    ConversionOptions {
        extract_metadata: false,
        ..Default::default()
    }
}

#[track_caller]
fn assert_stays_text(html: &str, options: &ConversionOptions) {
    for tier_strategy in [TierStrategy::Auto, TierStrategy::Tier2] {
        let options = ConversionOptions {
            tier_strategy,
            ..options.clone()
        };
        let content = convert(html, Some(options))
            .expect("conversion succeeds")
            .content
            .unwrap_or_default();
        let arena = Arena::new();
        let live = parse_document(&arena, &content, &Options::default())
            .descendants()
            .any(|node| {
                let is_live = |literal: &str| ["<script", "<img", "<zz"].iter().any(|tag| literal.contains(tag));
                match &node.data.borrow().value {
                    NodeValue::HtmlInline(literal) => is_live(literal),
                    NodeValue::HtmlBlock(block) => is_live(&block.literal),
                    _ => false,
                }
            });
        assert!(!live, "{html} -> {content:?}");
    }
}

#[test]
fn a_code_language_of_tildes_is_dropped() {
    let options = ConversionOptions {
        code_block_style: CodeBlockStyle::Tildes,
        ..options()
    };
    for html in [
        format!("<pre class=\"language-~~~\">{SCRIPT}</pre>"),
        format!("<pre class=\"language-a~~~\">{SCRIPT}</pre>"),
        format!("<pre><code class=\"language-~~~\">{SCRIPT}</code></pre>"),
        format!("<b><pre class=\"language-~~~\">{SCRIPT}</pre></b>"),
    ] {
        assert_stays_text(&html, &options);
    }
    assert_stays_text(
        &format!("<pre>{SCRIPT}</pre>"),
        &ConversionOptions {
            code_language: "~~~".to_string(),
            ..options
        },
    );
}

#[test]
fn page_tildes_open_no_fence_when_html_is_preserved() {
    let options = ConversionOptions {
        preserve_tags: vec!["video".to_string()],
        ..options()
    };
    for tag in ["b", "em", "sub", "s"] {
        assert_stays_text(
            &format!("<{tag}><pre>a</pre>~~~</{tag}><pre>~~~</pre><pre>{SCRIPT}</pre>"),
            &options,
        );
    }
    assert_stays_text(
        &format!("<span>~</span><span>~</span><span>~</span><pre>a</pre><p>~~~</p><pre>{SCRIPT}</pre>"),
        &options,
    );
}

#[test]
fn wrapped_indented_code_in_a_list_item_stays_code() {
    let options = ConversionOptions {
        code_block_style: CodeBlockStyle::Indented,
        wrap: true,
        ..options()
    };
    assert_stays_text("<li><pre>&lt;img src=x onerror=alert(1)&gt;</pre></li>", &options);
}

#[test]
fn a_backslash_before_a_line_end_is_not_a_hard_break() {
    for whitespace_mode in [WhitespaceMode::Normalized, WhitespaceMode::Strict] {
        for newline_style in [NewlineStyle::Spaces, NewlineStyle::Backslash] {
            let options = ConversionOptions {
                whitespace_mode,
                newline_style,
                ..options()
            };
            for html in [
                format!("<h2>\\<li><p>{TAG}"),
                format!("<a href=u>a\\\n<pre>{TAG}</pre></a>"),
                format!("<a href=u>a\\<br><pre>{TAG}</pre></a>"),
                format!("<a href=u>a<br><pre>{TAG}</pre></a>"),
                format!("<h2><a href=u>a\\\n<pre>{TAG}</pre></a>"),
                format!("<h2>a\\\n<pre>{TAG}</pre>"),
            ] {
                assert_stays_text(&html, &options);
            }
        }
    }
}

#[test]
fn a_space_between_blocks_of_a_label_splits_nothing() {
    let labels = [
        format!("a<br><p>{TAG}</p>"),
        format!("a<br><br><p>{TAG}</p>"),
        format!("<br><p>{TAG} `</p>q"),
        format!("ab<br><br><br><p>{TAG}</p>"),
        format!("a<br><div>{TAG}</div>"),
        format!("a<br><h2>{TAG}</h2>"),
        format!("a<br><pre>{TAG}</pre>"),
        format!("a<br><pre><code>{TAG}</code></pre>b"),
        format!("<br><pre>{TAG}</pre>"),
        format!("a<br><br><pre>{TAG}</pre>"),
        format!("<code>c</code><br><pre>{TAG}</pre>"),
        format!("<b>c</b><br><blockquote>{TAG}</blockquote>"),
        format!("a<br><span><p>{TAG}</p></span>"),
        format!("a<br><button><p>{TAG}</p></button>"),
        format!("a<br><ruby><p>{TAG}</p></ruby>"),
        format!("a<br><img src=i alt=\"{TAG}\"><p>b</p>"),
        format!("a<br><details><summary>{TAG}</summary></details>"),
        format!("a    <figure><figcaption>{TAG} `</figcaption></figure><pre>{TAG}</pre>"),
        format!("a<br><table><tr><td>{TAG}</td></tr></table>"),
    ];
    for whitespace_mode in [WhitespaceMode::Normalized, WhitespaceMode::Strict] {
        for newline_style in [NewlineStyle::Spaces, NewlineStyle::Backslash] {
            for code_block_style in [
                CodeBlockStyle::Indented,
                CodeBlockStyle::Backticks,
                CodeBlockStyle::Tildes,
            ] {
                let options = ConversionOptions {
                    whitespace_mode,
                    newline_style,
                    code_block_style,
                    ..options()
                };
                for label in &labels {
                    for html in [
                        format!("<a href=u>{label}</a>"),
                        format!("<h2><a href=u>{label}</a></h2>"),
                        format!("<a href=u><span><a href=v>{label}</a></span></a>"),
                        format!("<b><a href=u>{label}</a></b>"),
                        format!("<ul><li><a href=u>{label}</a></li></ul>"),
                        format!("<blockquote><a href=u>{label}</a></blockquote>"),
                        format!("<dl><dt><a href=u>{label}</a></dt></dl>"),
                        format!("<table><tr><td><a href=u>{label}</a></td></tr></table>"),
                        format!("<details><summary><a href=u>{label}</a></summary></details>"),
                    ] {
                        assert_stays_text(&html, &options);
                    }
                }
            }
        }
    }
}

#[test]
fn a_block_after_a_break_in_a_label_stays_a_word_of_its_own() {
    let options = ConversionOptions {
        whitespace_mode: WhitespaceMode::Strict,
        newline_style: NewlineStyle::Backslash,
        ..options()
    };
    let content = convert("<a href=u>a<br><p>zz</p></a>", Some(options))
        .expect("conversion succeeds")
        .content
        .unwrap_or_default();
    assert_eq!(content, "[a zz](u)\n");
}

#[test]
fn wrap_starts_no_line_with_a_tag() {
    let options = ConversionOptions {
        wrap: true,
        wrap_width: 20,
        ..options()
    };
    assert_stays_text(
        "<blockquote><ul><li><a href=u><pre>a</pre><dt><a href=u><pre>aaaaaaaaaaaaa &gt; &lt;zz&gt;</pre>\
         <a href=u>aaaa`</a></a></dt></a></li></ul></blockquote>",
        &options,
    );
    assert_stays_text(
        "<li><n><blockquote>><dt><a href=h`\">on/pre><pre>```\n&lt;zz ror=1&gt;",
        &options,
    );
}

#[test]
fn a_backtick_of_a_destination_pairs_with_no_code_span() {
    for html in [
        format!("<a href=n><code><a href=`>></a>{TAG}></code></a>"),
        format!("<a href=n><kbd><a href=`>q</a>{TAG}</kbd></a>"),
    ] {
        assert_stays_text(&html, &options());
    }
}

#[test]
fn nested_subscripts_written_with_tildes_open_no_fence() {
    let options = ConversionOptions {
        sub_symbol: "~".to_string(),
        ..options()
    };
    assert_stays_text(
        &format!("<sub><sub><sub>x</sub></sub></sub><pre>~~~</pre><pre>{SCRIPT}</pre>"),
        &options,
    );
}
