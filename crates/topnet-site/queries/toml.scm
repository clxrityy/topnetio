; TOML highlights. tree-sitter-toml-ng 0.7's own query captures a whole
; `pair` as @property, which colours its value too; this one marks only keys.

(pair (bare_key) @property)
(pair (quoted_key) @property)
(pair (dotted_key (bare_key) @property))
(pair (dotted_key (quoted_key) @property))

; Table headers: the whole key, dots included, so `[services.web]` reads as one name.
(table (bare_key) @type)
(table (dotted_key) @type)
(table_array_element (bare_key) @type)
(table_array_element (dotted_key) @type)

(boolean) @boolean
(comment) @comment
(string) @string
[(integer) (float)] @number
[(offset_date_time) (local_date_time) (local_date) (local_time)] @string.special

["." ","] @punctuation.delimiter
"=" @operator
["[" "]" "[[" "]]" "{" "}"] @punctuation.bracket
