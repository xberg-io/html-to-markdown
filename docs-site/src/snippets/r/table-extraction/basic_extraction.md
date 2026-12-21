```r
library(htmltomarkdown)

html <- "
<table>
    <tr><th>Name</th><th>Age</th></tr>
    <tr><td>Alice</td><td>30</td></tr>
    <tr><td>Bob</td><td>25</td></tr>
</table>
"

# Tables are extracted on every conversion; include_document_structure is not required.
result <- convert(html, conversion_options())

for (table in result$tables) {
  for (cell in table$grid$cells) {
    prefix <- if (cell$is_header) "Header" else "Cell"
    cat(sprintf("  %s (r%d,c%d): %s\n", prefix, cell$row, cell$col, cell$content))
  }
}
```
