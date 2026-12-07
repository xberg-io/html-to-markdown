#![allow(missing_docs)]

//! Regression test for issue #1006: text that spells an HTML entity was written unescaped,
//! so a Markdown reader decoded it and showed the character instead of the spelling.

use html_to_markdown_rs::convert;

#[cfg(feature = "testkit")]
use html_to_markdown_rs::{ConversionOptions, TierStrategy, prescan, tier1};

fn content(html: &str) -> String {
    convert(html, None)
        .expect("conversion succeeds")
        .content
        .unwrap_or_default()
}

#[test]
fn should_escape_ampersands_that_spell_an_entity() {
    let out = content("<p>Write &amp;amp; to show &amp;, and &amp;nbsp; for a space</p>");
    assert_eq!(
        out, "Write \\&amp; to show &, and \\&nbsp; for a space\n",
        "actual: {out:?}"
    );
}

#[test]
fn should_escape_a_numeric_character_reference() {
    let out = content("<p>Show &amp;#39; as text, not a quote</p>");
    assert_eq!(out, "Show \\&#39; as text, not a quote\n", "actual: {out:?}");
}

#[test]
fn should_leave_a_bare_ampersand_unescaped() {
    let out = content("<p>A &amp; B</p>");
    assert_eq!(out, "A & B\n", "actual: {out:?}");
}

#[cfg(feature = "testkit")]
#[test]
fn should_hand_entity_text_to_the_full_converter() {
    let html = "<p>Write &amp;amp; to show &amp;, and &amp;nbsp; for a space</p>";
    let options = ConversionOptions {
        extract_metadata: false,
        ..ConversionOptions::default()
    };
    let bailed = tier1::run(html, &prescan::PrescanReport::default(), &options);
    assert!(
        matches!(bailed, Err(tier1::BailReason::LiteralAmpersand(_))),
        "Tier-1 must hand entity-shaped text to Tier-2: {bailed:?}"
    );

    let out = content(html);
    assert_eq!(
        out, "Write \\&amp; to show &, and \\&nbsp; for a space\n",
        "actual: {out:?}"
    );
    let out = convert(
        html,
        Some(ConversionOptions {
            tier_strategy: TierStrategy::Tier1,
            extract_metadata: false,
            ..ConversionOptions::default()
        }),
    )
    .expect("conversion succeeds")
    .content
    .unwrap_or_default();
    assert_eq!(
        out, "Write \\&amp; to show &, and \\&nbsp; for a space\n",
        "actual: {out:?}"
    );
}
