//! Issue #988: text that only spells a tag is escaped, so it cannot become live HTML, while a
//! tag a handler writes on purpose stays a tag.

#![allow(missing_docs)]

use html_to_markdown_rs::{ConversionOptions, TierStrategy, convert};

fn markdown(html: &str) -> String {
    convert(html, None)
        .expect("conversion should succeed")
        .content
        .unwrap_or_default()
}

fn markdown_tier2(html: &str) -> String {
    let options = ConversionOptions {
        tier_strategy: TierStrategy::Tier2,
        ..ConversionOptions::default()
    };
    convert(html, Some(options))
        .expect("conversion should succeed")
        .content
        .unwrap_or_default()
}

#[test]
fn should_escape_text_that_spells_a_tag() {
    let html = "<p>&lt;sub&gt;x&lt;/sub&gt;</p>";

    assert_eq!(
        markdown(html).trim(),
        r"\<sub>x\</sub>",
        "a literal < before a tag name must not open raw HTML"
    );
}

#[test]
fn should_escape_a_script_tag_spelling() {
    let html = "<p>&lt;script&gt;alert(1)&lt;/script&gt;</p>";

    assert_eq!(
        markdown(html).trim(),
        r"\<script>alert(1)\</script>",
        "escaped text must not become a live script tag"
    );
}

#[test]
fn should_escape_an_image_tag_spelling() {
    let html = "<p>&lt;img src=x onerror=alert(1)&gt;</p>";

    assert_eq!(
        markdown(html).trim(),
        r"\<img src=x onerror=alert(1)>",
        "escaped text must not become a live image tag"
    );
}

#[test]
fn should_escape_a_tag_spelling_in_image_alt_text() {
    let html = "<img alt='H<sub>2</sub>' src=a.png>";

    assert_eq!(
        markdown(html).trim(),
        r"![H\<sub>2\</sub>](a.png)",
        "alt text that spells a tag must not reintroduce raw HTML"
    );
}

#[test]
fn should_escape_an_angle_bracket_of_text_that_is_not_a_tag() {
    for html in [
        "<p>&lt;m:abc&gt;</p>",
        "<p>&lt;foo.bar.baz&gt;</p>",
        "<p>&lt;https://foo.bar/baz bim&gt;</p>",
    ] {
        let expected = html
            .trim_start_matches("<p>")
            .trim_end_matches("</p>")
            .replace("&lt;", "\\<")
            .replace("&gt;", ">");
        assert_eq!(
            markdown(html).trim(),
            expected,
            "the escape does not depend on what follows: {html}"
        );
    }
}

#[test]
fn should_leave_a_tag_a_handler_writes_on_purpose() {
    let options = ConversionOptions {
        sub_symbol: "<sub>".to_string(),
        ..ConversionOptions::default()
    };
    let result = convert("<p>H<sub>2</sub>O</p>", Some(options)).expect("conversion should succeed");

    assert_eq!(
        result.content.as_deref().unwrap_or_default().trim(),
        "H<sub>2</sub>O",
        "the configured <sub> markers are tags, not text"
    );
}

#[test]
fn should_escape_every_page_angle_bracket() {
    let html = "<p>1 &lt; 2 and a &gt; b</p>";

    assert_eq!(
        markdown(html).trim(),
        r"1 \< 2 and a > b",
        "the escape reads no neighbouring character, so it does not depend on what follows"
    );
}

#[test]
fn should_produce_the_same_text_in_both_tiers() {
    let html = "<p>&lt;sub&gt;x&lt;/sub&gt; &lt;www.example.com&gt;</p>";
    let fast = markdown(html);
    let full = markdown_tier2(html);

    assert_eq!(
        fast, full,
        "Tier-1 must bail to Tier-2 for a text '<' that would open a tag or autolink, not emit it raw"
    );
    assert!(
        fast.contains(r"\<sub>"),
        "neither tier may emit the spelled tag as live HTML: {fast:?}"
    );
}
