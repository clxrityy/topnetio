//! `docs/SUMMARY.md`: the page list, in reading order, and the nav labels.
//!
//! The format is mdBook's: a `# Summary` title, optional `# Part` labels, and
//! links, bare or as list items, nested by two spaces per level.

use anyhow::{Result, bail};

/// One line of the nav.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    /// A section label, from a `# Heading` line.
    Label(String),
    /// A page.
    Page(Entry),
}

/// A page listed in the summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The link text, used in the nav and the `<title>`.
    pub title: String,
    /// The Markdown file, relative to the docs directory.
    pub src: String,
    /// Nesting depth: 0 for top-level pages.
    pub depth: usize,
}

/// Parses SUMMARY.md.
pub fn parse(text: &str) -> Result<Vec<Item>> {
    let mut items = Vec::new();
    let mut seen_title = false;
    for (n, line) in text.lines().enumerate() {
        let n = n + 1;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(heading) = trimmed.strip_prefix('#') {
            let heading = heading.trim_start_matches('#').trim();
            if !seen_title && heading.eq_ignore_ascii_case("summary") {
                seen_title = true;
            } else {
                items.push(Item::Label(heading.to_owned()));
            }
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        let link = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .unwrap_or(trimmed);
        let Some((title, src)) = parse_link(link) else {
            bail!("SUMMARY.md:{n}: expected `[Title](page.md)`, found `{trimmed}`");
        };
        if src.is_empty() || !src.ends_with(".md") {
            bail!("SUMMARY.md:{n}: `{title}` must link to a .md file");
        }
        items.push(Item::Page(Entry {
            title: title.to_owned(),
            src: src.to_owned(),
            depth: indent / 2,
        }));
    }
    Ok(items)
}

/// Splits `[title](target)`.
fn parse_link(s: &str) -> Option<(&str, &str)> {
    let rest = s.strip_prefix('[')?;
    let (title, rest) = rest.split_once("](")?;
    let target = rest.strip_suffix(')')?;
    Some((title.trim(), target.trim()))
}

/// The URL path a page is served at: `README.md` is `/`,
/// `examples/hbd.md` is `/examples/hbd/`, `dir/README.md` is `/dir/`.
pub fn url(src: &str) -> String {
    let stem = src.strip_suffix(".md").unwrap_or(src);
    let stem = stem
        .strip_suffix("README")
        .or_else(|| stem.strip_suffix("index"))
        .map(|s| s.trim_end_matches('/'))
        .unwrap_or(stem);
    if stem.is_empty() {
        "/".to_owned()
    } else {
        format!("/{stem}/")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_labels_pages_and_depth() {
        let items = parse(
            "# Summary\n\n[Introduction](README.md)\n\n# Use\n\n- [Install](install.md)\n  - [Deep](a/b.md)\n",
        )
        .unwrap();
        assert_eq!(items.len(), 4);
        assert_eq!(items[1], Item::Label("Use".into()));
        let Item::Page(deep) = &items[3] else {
            panic!()
        };
        assert_eq!(
            (deep.title.as_str(), deep.src.as_str(), deep.depth),
            ("Deep", "a/b.md", 1)
        );
    }

    #[test]
    fn rejects_drafts_and_junk() {
        assert!(parse("- [Draft]()").is_err());
        assert!(parse("just text").is_err());
    }

    #[test]
    fn urls() {
        assert_eq!(url("README.md"), "/");
        assert_eq!(url("install.md"), "/install/");
        assert_eq!(url("examples/hbd.md"), "/examples/hbd/");
        assert_eq!(url("examples/README.md"), "/examples/");
    }
}
