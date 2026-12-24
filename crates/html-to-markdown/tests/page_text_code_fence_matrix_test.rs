//! GHSA-cj6q-7rch-8p8w: the code of a `pre` stays code, whatever stands around it.

use comrak::{Arena, Options, nodes::NodeValue, parse_document};
use html_to_markdown_rs::{
    CodeBlockStyle, ConversionOptions, HighlightStyle, NewlineStyle, OutputFormat, WhitespaceMode, convert,
};

const TAGS: &str = "a abbr acronym address article aside audio b bdi bdo big blockquote button caption center \
    cite code data datalist dd del details dfn dialog div dl dt em embed fieldset figcaption figure font \
    footer form h1 h2 h6 header hgroup i iframe ins kbd label legend li main map mark menu meter nav nobr \
    noscript object ol optgroup option output p picture pre progress q rb rp rt rtc ruby s samp section \
    select small span strike strong sub summary sup svg math table tbody td textarea tfoot th thead time tr \
    tt u ul var video custom-element";

/// `{x}` is the element under test, `{/x}` its end and `{t}` the `pre`.
const TEMPLATES: &[&str] = &[
    "{x}{t}{/x}<pre>{p}</pre>",
    "<p>a{x}{t}{/x}b</p>",
    "<a href=/h>q</a>{x}{t}{/x}",
    "{x}q{/x}{t}",
    "{x}<div>{t}</div>{/x}",
    "<ul><li>{x}{t}{/x}</li></ul>",
    "<blockquote>{x}a{t}b{/x}</blockquote>",
    "<h2>{x}{t}{/x}</h2>",
    "<table><tr><td>{x}{t}{/x}</td></tr></table>",
    "<table>{x}{t}{/x}<tr><td>a</td></tr></table>",
    "<dl><dt>{x}{t}{/x}</dt></dl>",
    "<ol><li>a{x}{t}{/x}b</li></ol>",
    "<a href=/h>{x}{t}{/x}</a>",
    "{x}<ul><li>{t}</li></ul>{/x}",
    "<b>{x}{t}{t}{/x}</b>",
    "<ul><li><b>{x}<ul><li><pre>```\n{p}\n\n{p}</pre></li></ul>{/x}</b></li></ul>",
    "<div><ul><li>q</li></ul></div>{x}{t}{/x}",
    "<ul><li><div><ul><li>q</li></ul></div>{x}{t}{/x}</li></ul>",
    "<ul><li>q</li></ul>{x}<p>q</p>{t}{/x}{t}",
    "<ol><li>q{x}{t}{/x}</li><li>{t}</li></ol>",
    // ~keep A mark before a list marker makes the list a paragraph.
    "{x}<li><ul><li><pre>\n{p}\n\n{p}</pre></li></ul></li>{/x}",
    "<blockquote>{x}<li><ul><li><pre>\n{p}\n\n{p}</pre></li></ul></li>{/x}</blockquote>",
    // ~keep An element that writes nothing before the code.
    "<blockquote>{x}{/x}{t}</blockquote>",
    "<dl><dt></dt><dd>{x}{/x}{t}</dd></dl>",
    "<blockquote>&nbsp;{x}{/x}{t}</blockquote>",
    "<dl><dt><dd>{x}{t}{/x}</dd></dt></dl>",
    // ~keep A run of backticks or tildes outside a fence must not be read as one.
    "<p><a href=\"```\">q</a><img src=\"~~~\"></p><p>y{x}{t}{/x}</p>",
    "<p><a href=\"http://a.test/```\">http://a.test/```</a></p><p>y{x}{t}{/x}</p>",
    "{x}{t}{/x}>{x}{t}{/x}",
    "<label>{t}</label>- {x}x{t}{/x}",
    "<ul><li><pre>```</pre></li></ul>{x}<p>b</p>{/x}{t}",
    "<p>{x}{x}a{/x}{/x}</p><b>{t}</b>",
    "<p><code>C:\\</code> {x}{t}{/x}</p>",
    "<p><a href=\"`\">x</a><img src=\"`\">{x}{t}{/x}</p>",
    "{x}<li>{t}</li>{/x}{t}",
];

const PAYLOAD: &str = "&lt;img src=x onerror=alert(1)&gt;";

fn option_sets() -> Vec<(&'static str, ConversionOptions)> {
    let base = ConversionOptions {
        extract_metadata: false,
        ..Default::default()
    };
    let djot = ConversionOptions {
        output_format: OutputFormat::Djot,
        ..base.clone()
    };
    let indented = ConversionOptions {
        code_block_style: CodeBlockStyle::Indented,
        ..base.clone()
    };
    vec![
        ("default", base.clone()),
        (
            "strict",
            ConversionOptions {
                whitespace_mode: WhitespaceMode::Strict,
                newline_style: NewlineStyle::Backslash,
                ..base.clone()
            },
        ),
        (
            "inline",
            ConversionOptions {
                convert_as_inline: true,
                ..base.clone()
            },
        ),
        (
            "html marks",
            ConversionOptions {
                highlight_style: HighlightStyle::Html,
                sub_symbol: "<sub>".to_string(),
                sup_symbol: "<sup>".to_string(),
                ..base.clone()
            },
        ),
        ("indented", indented.clone()),
        (
            "indented inline",
            ConversionOptions {
                convert_as_inline: true,
                ..indented
            },
        ),
        (
            "tildes",
            ConversionOptions {
                code_block_style: CodeBlockStyle::Tildes,
                ..base.clone()
            },
        ),
        (
            "wrap",
            ConversionOptions {
                wrap: true,
                wrap_width: 20,
                ..base
            },
        ),
        ("djot", djot.clone()),
        (
            "djot indented",
            ConversionOptions {
                code_block_style: CodeBlockStyle::Indented,
                ..djot.clone()
            },
        ),
        (
            "djot marks",
            ConversionOptions {
                sub_symbol: "~".to_string(),
                sup_symbol: "^".to_string(),
                wrap: true,
                wrap_width: 20,
                ..djot
            },
        ),
    ]
}

/// Whether a reader of the output takes the payload as markup.
fn leaks(content: &str, format: OutputFormat) -> bool {
    if format == OutputFormat::Djot {
        return jotdown::html::render_to_string(jotdown::Parser::new(content)).contains("<img src=x");
    }
    let arena = Arena::new();
    let mut options = Options::default();
    options.extension.table = true;
    parse_document(&arena, content, &options)
        .descendants()
        .any(|node| match &node.data.borrow().value {
            NodeValue::HtmlInline(literal) => literal.contains("<img src=x"),
            NodeValue::HtmlBlock(block) => block.literal.contains("<img src=x"),
            _ => false,
        })
}

fn documents(tag: &str) -> impl Iterator<Item = String> + '_ {
    TEMPLATES.iter().map(move |template| {
        template
            .replace("{t}", "<pre>{p}</pre>")
            .replace("{x}", &format!("<{tag}>"))
            .replace("{/x}", &format!("</{tag}>"))
            .replace("{p}", PAYLOAD)
    })
}

#[test]
fn no_element_around_a_pre_lets_its_code_out() {
    let tags: Vec<&str> = TAGS.split_whitespace().collect();
    let options = option_sets();
    let threads = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let (mut runs, mut found) = (0usize, Vec::new());
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|first| {
                let (tags, options) = (&tags, &options);
                scope.spawn(move || {
                    let (mut runs, mut found) = (0usize, Vec::new());
                    for tag in tags.iter().skip(first).step_by(threads) {
                        for html in documents(tag) {
                            for (name, options) in options {
                                let result = convert(&html, Some(options.clone())).expect("conversion succeeds");
                                let content = result.content.unwrap_or_default();
                                runs += 1;
                                if leaks(&content, options.output_format) {
                                    found.push(format!("{name}: {html} -> {content:?}"));
                                }
                            }
                        }
                    }
                    (runs, found)
                })
            })
            .collect();
        for worker in workers {
            let (count, leaked) = worker.join().expect("a matrix thread finishes");
            runs += count;
            found.extend(leaked);
        }
    });
    assert_eq!(runs, tags.len() * TEMPLATES.len() * options.len());
    assert!(
        found.is_empty(),
        "{} of {runs} leak:\n{}",
        found.len(),
        found
            .iter()
            .step_by(found.len() / 40 + 1)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
