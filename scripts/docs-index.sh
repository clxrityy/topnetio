#!/bin/sh
# Write an index.html for a `cargo doc` output directory (served at
# docs.topnetio.com/api/). Stable rustdoc has no
# workspace index page, so this lists every documented crate.
# Usage: scripts/docs-index.sh target/doc
set -eu

doc_dir="${1:?usage: docs-index.sh <doc-dir>}"
out="$doc_dir/index.html"

{
  cat <<'HTML'
<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>topnetio API docs</title>
  <style>
    :root { color-scheme: light dark; font-family: system-ui, sans-serif; }
    body { max-width: 40rem; margin: 10vh auto; padding: 0 1.5rem; line-height: 1.6; }
    a { color: inherit; }
  </style>
</head>
<body>
  <h1>topnetio API docs</h1>
  <ul>
HTML
  for index in "$doc_dir"/*/index.html; do
    crate="$(basename "$(dirname "$index")")"
    case "$crate" in
      src | static.files | search.index | trait.impl | type.impl | implementors) continue ;;
    esac
    printf '    <li><a href="%s/index.html"><code>%s</code></a></li>\n' "$crate" "$crate"
  done
  cat <<'HTML'
  </ul>
  <p><a href="../">The topnetio guide</a> · <a href="https://topnetio.com">topnetio.com</a></p>
</body>
</html>
HTML
} >"$out"

echo "wrote $out"
