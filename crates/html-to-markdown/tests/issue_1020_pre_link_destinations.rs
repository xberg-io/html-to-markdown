//! Issue #1020: `preserve_links_in_pre` keeps the destination of a link inside `<pre>`.

#![allow(missing_docs)]

use html_to_markdown_rs::options::{CodeBlockStyle, InlineDataMedia, LinkStyle, OutputFormat};
use html_to_markdown_rs::{ConversionOptions, TierStrategy, convert};

const ACTION: &str = "<pre><a href=\"https://example.com/action\">Open</a></pre>";

fn preserving() -> ConversionOptions {
    ConversionOptions {
        preserve_links_in_pre: true,
        ..ConversionOptions::default()
    }
}

fn markdown(html: &str, options: ConversionOptions) -> String {
    convert(html, Some(options))
        .expect("conversion should succeed")
        .content
        .unwrap_or_default()
}

#[test]
fn should_keep_the_destination_only_when_asked() {
    for output_format in [OutputFormat::Markdown, OutputFormat::Djot] {
        let off = ConversionOptions {
            output_format,
            ..ConversionOptions::default()
        };
        let on = ConversionOptions {
            output_format,
            ..preserving()
        };

        assert_eq!(markdown(ACTION, off), "```\nOpen\n```\n", "{output_format:?}");
        assert_eq!(
            markdown(ACTION, on),
            "```\n[Open](https://example.com/action)\n```\n",
            "{output_format:?}"
        );
    }
}

#[test]
fn should_write_the_same_link_in_both_tiers() {
    for tier_strategy in [TierStrategy::Auto, TierStrategy::Tier1, TierStrategy::Tier2] {
        let options = ConversionOptions {
            extract_metadata: false,
            tier_strategy,
            ..preserving()
        };

        assert_eq!(
            markdown(ACTION, options),
            "```\n[Open](https://example.com/action)\n```\n",
            "{tier_strategy:?}"
        );
    }
}

#[test]
fn should_keep_the_white_space_of_the_code_outside_the_brackets() {
    let html = "<pre><code>Go: <a href=\"https://a.test/\" title=\"T\"> Open </a>now</code></pre>";

    assert_eq!(
        markdown(html, preserving()),
        "```\nGo:  [Open](https://a.test/) now\n```\n"
    );
}

#[test]
fn should_not_repeat_an_address_that_is_the_text() {
    let html = "<pre><a href=\"https://a.test/\">https://a.test/</a> <a href=\"mailto:a@b.test\">a@b.test</a></pre>";

    assert_eq!(markdown(html, preserving()), "```\nhttps://a.test/ a@b.test\n```\n");
}

#[test]
fn should_percent_encode_a_destination_that_could_leave_the_code_block() {
    let html = "<pre><a href=\"https://a.test/x&#10;```&#10;&lt;script&gt; )\">Open</a></pre>";

    for output_format in [OutputFormat::Markdown, OutputFormat::Djot] {
        let options = ConversionOptions {
            output_format,
            ..preserving()
        };

        assert_eq!(
            markdown(html, options),
            "```\n[Open](https://a.test/x%0A%60%60%60%0A%3Cscript%3E%20%29)\n```\n",
            "{output_format:?}"
        );
    }
}

#[test]
fn should_widen_the_fence_around_a_text_that_holds_one() {
    let html = "<pre><a href=\"https://a.test/\">```\n&lt;script&gt;</a></pre>";

    for output_format in [OutputFormat::Markdown, OutputFormat::Djot] {
        let options = ConversionOptions {
            output_format,
            ..preserving()
        };

        assert_eq!(
            markdown(html, options),
            "````\n[```\n<script>](https://a.test/)\n````\n",
            "{output_format:?}"
        );
    }
}

#[test]
fn should_keep_a_pipe_of_a_destination_inside_its_table_cell() {
    let html = "<table><tr><th>h</th></tr><tr><td><pre><a href=\"https://a.test/a|b\">Open</a></pre></td></tr></table>";

    let output = markdown(html, preserving());

    assert!(output.contains(r"`[Open](https://a.test/a\|b)`"), "{output}");
}

#[test]
fn should_write_the_link_inline_in_an_indented_block_with_reference_links() {
    let options = ConversionOptions {
        code_block_style: CodeBlockStyle::Indented,
        link_style: LinkStyle::Reference,
        ..preserving()
    };

    assert_eq!(
        markdown(ACTION, options).trim_end(),
        "    [Open](https://example.com/action)"
    );
}

#[test]
fn should_resolve_the_destination_against_the_base_url() {
    let options = ConversionOptions {
        base_url: Some("https://example.com/docs/".to_string()),
        ..preserving()
    };

    assert_eq!(
        markdown("<pre><a href=\"run\">Run</a></pre>", options),
        "```\n[Run](https://example.com/docs/run)\n```\n"
    );
}

#[test]
fn should_write_only_the_text_of_a_data_uri_that_is_removed() {
    let options = ConversionOptions {
        inline_data_media: InlineDataMedia::AltTextOnly,
        ..preserving()
    };

    assert_eq!(
        markdown("<pre><a href=\"data:text/plain,abc\">Open</a></pre>", options),
        "```\nOpen\n```\n"
    );
}

#[test]
fn should_not_change_inline_code_outside_a_code_block() {
    let html = "<p><code><a href=\"https://a.test/\">x</a></code></p>";

    assert_eq!(
        markdown(html, preserving()),
        markdown(html, ConversionOptions::default())
    );
}
