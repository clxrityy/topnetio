//! Build-time syntax highlighting with tree-sitter.
//!
//! Code is turned into `<span class="hl-…">` runs. The colours live in the
//! stylesheet, so light and dark schemes need no second pass.

use std::collections::BTreeMap;

use anyhow::{Context, Result};
use tree_sitter_highlight::{HighlightConfiguration, Highlighter, HtmlRenderer};

/// The capture names we style. A capture such as `string.special.key` uses the
/// longest name here that prefixes it (`string.special`, then `string`).
const NAMES: &[&str] = &[
    "attribute",
    "boolean",
    "comment",
    "constant",
    "constant.builtin",
    "embedded",
    "escape",
    "function",
    "keyword",
    "label",
    "number",
    "operator",
    "property",
    "punctuation",
    "punctuation.bracket",
    "punctuation.delimiter",
    "punctuation.special",
    "string",
    "string.special",
    "string.special.key",
    "type",
    "variable",
];

/// The class attribute written for each entry of [`NAMES`].
fn class_attrs() -> Vec<String> {
    NAMES
        .iter()
        .map(|name| format!("class=\"hl-{}\"", name.replace('.', "-")))
        .collect()
}

/// Highlighters for every language the site uses.
pub struct Languages {
    configs: BTreeMap<&'static str, HighlightConfiguration>,
    attrs: Vec<String>,
}

impl Languages {
    /// Loads the grammars and their highlight queries.
    pub fn new() -> Result<Self> {
        let grammars: [(&'static str, tree_sitter::Language, &str); 5] = [
            (
                "toml",
                tree_sitter_toml_ng::LANGUAGE.into(),
                include_str!("../queries/toml.scm"),
            ),
            (
                "yaml",
                tree_sitter_yaml::LANGUAGE.into(),
                tree_sitter_yaml::HIGHLIGHTS_QUERY,
            ),
            (
                "json",
                tree_sitter_json::LANGUAGE.into(),
                tree_sitter_json::HIGHLIGHTS_QUERY,
            ),
            (
                "bash",
                tree_sitter_bash::LANGUAGE.into(),
                tree_sitter_bash::HIGHLIGHT_QUERY,
            ),
            (
                "rust",
                tree_sitter_rust::LANGUAGE.into(),
                tree_sitter_rust::HIGHLIGHTS_QUERY,
            ),
        ];
        let mut configs = BTreeMap::new();
        for (name, language, query) in grammars {
            let mut config = HighlightConfiguration::new(language, name, query, "", "")
                .with_context(|| format!("highlight query for {name}"))?;
            config.configure(NAMES);
            configs.insert(name, config);
        }
        Ok(Self {
            configs,
            attrs: class_attrs(),
        })
    }

    /// The grammar for a fenced block's language tag, if there is one.
    pub fn canonical(lang: &str) -> Option<&'static str> {
        Some(match lang {
            "toml" => "toml",
            "yaml" | "yml" => "yaml",
            "json" => "json",
            "sh" | "bash" | "shell" | "zsh" => "bash",
            "rust" | "rs" => "rust",
            _ => return None,
        })
    }

    /// The language for a file, by its extension.
    pub fn for_path(path: &str) -> &'static str {
        let ext = path.rsplit('.').next().unwrap_or("");
        match ext {
            "env" => "text",
            "sh" => "bash",
            _ => Self::canonical(ext).unwrap_or("text"),
        }
    }

    /// Renders `code` as the inside of a `<code>` element: escaped, with
    /// highlight spans when `lang` is known.
    pub fn html(&self, lang: &str, code: &str) -> Result<String> {
        let Some(config) = Self::canonical(lang).and_then(|l| self.configs.get(l)) else {
            return Ok(escape(code));
        };
        let mut highlighter = Highlighter::new();
        let events = highlighter
            .highlight(config, code.as_bytes(), None, None, |_| None)
            .with_context(|| format!("highlight {lang}"))?;
        let mut renderer = HtmlRenderer::new();
        renderer
            .render(events, code.as_bytes(), &|h, out: &mut Vec<u8>| {
                out.extend_from_slice(self.attrs[h.0].as_bytes());
            })
            .with_context(|| format!("render {lang}"))?;
        let html: String = renderer.lines().collect();
        // The renderer ends the last line with a newline; the source decides.
        Ok(if code.ends_with('\n') {
            html
        } else {
            html.trim_end_matches('\n').to_owned()
        })
    }
}

/// Escapes text for HTML content and attribute values.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toml_gets_spans() {
        let langs = Languages::new().unwrap();
        let html = langs.html("toml", "host = \"vps1\" # where\n").unwrap();
        assert!(
            html.contains(r#"<span class="hl-property">host</span>"#),
            "{html}"
        );
        let table = langs.html("toml", "[services.web]\n").unwrap();
        assert!(
            table.contains(r#"<span class="hl-type">services<span"#),
            "{table}"
        );
        assert!(!table.contains("hl-property"), "{table}");
        assert!(html.contains(r#"class="hl-string""#), "{html}");
        assert!(html.contains(r#"class="hl-comment""#), "{html}");
        assert!(html.ends_with('\n'));
    }

    #[test]
    fn unknown_language_is_escaped_only() {
        let langs = Languages::new().unwrap();
        assert_eq!(langs.html("text", "a < b").unwrap(), "a &lt; b");
    }

    #[test]
    fn every_grammar_loads_and_highlights() {
        let langs = Languages::new().unwrap();
        for (lang, code) in [
            ("yaml", "a: 1\n"),
            ("json", "{\"a\": 1}\n"),
            ("sh", "echo hi # x\n"),
            ("rust", "fn main() {}\n"),
        ] {
            assert!(langs.html(lang, code).unwrap().contains("hl-"), "{lang}");
        }
    }

    #[test]
    fn languages_by_path() {
        assert_eq!(Languages::for_path("x/compose.yaml"), "yaml");
        assert_eq!(Languages::for_path("_tunnel/dns.json"), "json");
        assert_eq!(Languages::for_path("secrets/app.env"), "text");
    }
}
