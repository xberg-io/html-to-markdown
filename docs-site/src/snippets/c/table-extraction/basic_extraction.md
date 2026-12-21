```c
#include "html_to_markdown.h"
#include <stdio.h>

int main(void) {
    const char *html =
        "<table>"
        "<tr><th>Name</th><th>Age</th></tr>"
        "<tr><td>Alice</td><td>30</td></tr>"
        "<tr><td>Bob</td><td>25</td></tr>"
        "</table>";

    /* Tables are extracted on every conversion; include_document_structure is not required. */
    HTMAlefHandle options = htm_conversion_options_from_json("{}");
    if (options == 0) {
        fprintf(stderr, "options failed: %s\n", htm_last_error_context());
        return 1;
    }

    HTMAlefHandle result = htm_convert(html, options);
    htm_conversion_options_free(options);
    if (result == 0) {
        fprintf(stderr, "convert failed: %s\n", htm_last_error_context());
        return 1;
    }

    char *json = htm_conversion_result_to_json(result);
    if (json != NULL) {
        printf("%s\n", json);  /* contains a populated "tables" array */
        htm_free_string(json);
    }

    htm_conversion_result_free(result);
    return 0;
}
```
