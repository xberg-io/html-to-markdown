The metadata extraction feature enables comprehensive document analysis during conversion. Extract document properties, headers, links, images, and structured data in a single pass — all via the standard `convert()` function.

**Use Cases:**

- **SEO analysis** – Extract title, description, Open Graph tags, Twitter cards
- **Table of contents generation** – Build structured outlines from heading hierarchy
- **Content migration** – Document all external links and resources
- **Accessibility audits** – Check for images without alt text, empty links, invalid heading hierarchy
- **Link validation** – Classify and validate anchor, internal, external, email, and phone links

**Zero Overhead When Disabled:** Metadata extraction adds negligible overhead and happens during the HTML parsing pass. Pass `extract_metadata: true` in `ConversionOptions` to enable it; the result is available at `result.metadata`.

{# Guarded on the branch set below; swift, dart, zig, kotlin_android and wasm have none. ~keep #}
{% if language in ['python', 'typescript', 'ruby', 'php', 'go', 'java', 'csharp', 'elixir', 'r'] %}
### Example: Quick Start
{% endif %}

{% if language == 'python' %}

```python
from html_to_markdown import convert, ConversionOptions

html = '<h1>Article</h1><img src="test.jpg" alt="test">'
result = convert(html, ConversionOptions(extract_metadata=True))

print(result.content)                          # Converted Markdown
print(result.metadata.document.title)          # Document title
print(result.metadata.headers)                 # All h1-h6 elements
print(result.metadata.links)                   # All hyperlinks
print(result.metadata.images)                  # All images with alt text
print(result.metadata.structured_data)         # JSON-LD, Microdata, RDFa
```

{% elif language == 'typescript' %}

```typescript
import { convert } from "@xberg-io/html-to-markdown";

const html = '<h1>Article</h1><img src="test.jpg" alt="test">';
const result = convert(html, { extractMetadata: true });

console.log(result.content); // Converted Markdown
console.log(result.metadata?.document?.title); // Document title
console.log(result.metadata?.headers); // All h1-h6 elements
console.log(result.metadata?.links); // All hyperlinks
console.log(result.metadata?.images); // All images with alt text
console.log(result.metadata?.structuredData); // JSON-LD, Microdata, RDFa
```

{% elif language == 'ruby' %}

```ruby
require 'html_to_markdown'

html = '<h1>Article</h1><img src="test.jpg" alt="test">'
result = HtmlToMarkdown.convert(html, extract_metadata: true)

puts result.content                             # Converted Markdown
puts result.metadata.document.title             # Document title
puts result.metadata.headers                    # All h1-h6 elements
puts result.metadata.links                      # All hyperlinks
puts result.metadata.images                     # All images with alt text
puts result.metadata.structured_data             # JSON-LD, Microdata, RDFa
```

{% elif language == 'php' %}

```php
<?php
use HtmlToMarkdown\HtmlToMarkdownApi;
use HtmlToMarkdown\ConversionOptions;

$html = '<h1>Article</h1><img src="test.jpg" alt="test">';
$options = ConversionOptions::from_json(json_encode(['extractMetadata' => true]));
$result = HtmlToMarkdownApi::convert($html, $options);

echo $result->content;                                // Converted Markdown
echo $result->getMetadata()->getDocument()->title;     // Document title
print_r($result->getMetadata()->getHeaders());         // All h1-h6 elements
print_r($result->getMetadata()->getLinks());           // All hyperlinks
print_r($result->getMetadata()->getImages());          // All images with alt text
print_r($result->getMetadata()->getStructuredData());  // JSON-LD, Microdata, RDFa
```

{% elif language == 'go' %}

```go
package main

import (
    "fmt"
    "log"

    "github.com/xberg-io/html-to-markdown/packages/go/v4"
)

func main() {
    html := `<h1>Article</h1><img src="test.jpg" alt="test">`
    result, err := htmltomarkdown.Convert(html, htmltomarkdown.ConversionOptions{ExtractMetadata: true})
    if err != nil {
        log.Fatal(err)
    }

    fmt.Println(*result.Content)                  // Converted Markdown
    fmt.Println(result.Metadata.Title)            // Document title
    fmt.Println(result.Metadata.Headers)          // All h1-h6 elements
    fmt.Println(result.Metadata.Links)            // All hyperlinks
    fmt.Println(result.Metadata.Images)           // All images with alt text
}
```

{% elif language == 'java' %}

```java
import io.xberg.htmltomarkdown.HtmlToMarkdown;
import io.xberg.htmltomarkdown.ConversionOptions;
import io.xberg.htmltomarkdown.ConversionResult;
import io.xberg.htmltomarkdown.HtmlToMarkdownRsException;

public class Main {
    public static void main(String[] args) throws HtmlToMarkdownRsException {
        String html = "<h1>Article</h1><img src=\"test.jpg\" alt=\"test\">";
        ConversionOptions options = ConversionOptions.builder()
            .withExtractMetadata(true)
            .build();
        ConversionResult result = HtmlToMarkdown.convert(html, options);

        System.out.println(result.content());                     // Converted Markdown
        System.out.println(result.metadata().document().title()); // Document title
        System.out.println(result.metadata().headers());          // All h1-h6 elements
        System.out.println(result.metadata().links());            // All hyperlinks
        System.out.println(result.metadata().images());           // All images with alt text
    }
}
```

{% elif language == 'csharp' %}

```csharp
using HtmlToMarkdown;

var html = "<h1>Article</h1><img src=\"test.jpg\" alt=\"test\">";
var result = {{ csharp_wrapper_class }}.Convert(html, new ConversionOptions { ExtractMetadata = true });

Console.WriteLine(result.Content);                                    // Converted Markdown
Console.WriteLine(result.Metadata?.Document?.Title);                  // Document title
Console.WriteLine(string.Join(", ", result.Metadata?.Headers ?? [])); // All h1-h6 elements
Console.WriteLine(string.Join(", ", result.Metadata?.Links ?? []));   // All hyperlinks
Console.WriteLine(string.Join(", ", result.Metadata?.Images ?? []));  // All images with alt text
```

{% elif language == 'elixir' %}

```elixir
html = "<h1>Article</h1><img src=\"test.jpg\" alt=\"test\">"
opts = %HtmlToMarkdown.ConversionOptions{extract_metadata: true}
{:ok, result} = HtmlToMarkdown.convert(html, opts)

IO.puts(result.content)                    # Converted Markdown
IO.inspect(result.metadata.document.title) # Document title
IO.inspect(result.metadata.headers)        # All h1-h6 elements
IO.inspect(result.metadata.links)          # All hyperlinks
IO.inspect(result.metadata.images)         # All images with alt text
IO.inspect(result.metadata.structured_data) # JSON-LD, Microdata, RDFa
```

{% elif language == 'r' %}

```r
library(htmltomarkdown)

html <- '<h1>Article</h1><img src="test.jpg" alt="test">'
opts <- conversion_options(extract_metadata = TRUE)
result <- convert(html, opts)

cat(result$content)                    # Converted Markdown
result$metadata$document$title        # Document title
result$metadata$headers                # All h1-h6 elements
result$metadata$links                  # All hyperlinks
result$metadata$images                 # All images with alt text
```

{% endif %}
