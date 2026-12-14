//! The whole build: read the summary, render every page, check links, write.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};

use crate::estates::Estates;
use crate::highlight::{Languages, escape};
use crate::markdown::{self, Context};
use crate::summary::{self, Entry, Item};

/// Marks a directory as ours, so a rebuild may replace it.
pub const MARKER: &str = ".topnet-site";

/// Where things are.
#[derive(Debug, Clone)]
pub struct Options {
    /// The repository root. Directives and repository links resolve from here.
    pub repo: PathBuf,
    /// The guide's directory, relative to `repo`.
    pub docs: String,
    /// `layout.html` and `static/`, relative to `repo`.
    pub theme: String,
    /// Where the site is written.
    pub out: PathBuf,
}

impl Options {
    /// The defaults for this repository: `docs/`, `site/`, `target/site`.
    pub fn for_repo(repo: &Path) -> Self {
        Self {
            repo: repo.to_owned(),
            docs: "docs".into(),
            theme: "site".into(),
            out: repo.join("target/site"),
        }
    }
}

/// Builds the site. Every broken link or failed directive is reported
/// together, and nothing is written unless all pages are clean.
pub fn build(opts: &Options) -> Result<usize> {
    let docs_dir = opts.repo.join(&opts.docs);
    let summary_text = fs::read_to_string(docs_dir.join("SUMMARY.md"))
        .with_context(|| format!("read {}", docs_dir.join("SUMMARY.md").display()))?;
    let items = summary::parse(&summary_text)?;
    let entries: Vec<&Entry> = items
        .iter()
        .filter_map(|i| match i {
            Item::Page(e) => Some(e),
            Item::Label(_) => None,
        })
        .collect();

    let mut errors = Vec::new();
    let mut pages = BTreeMap::new();
    for e in &entries {
        if pages.insert(e.src.clone(), summary::url(&e.src)).is_some() {
            errors.push(format!("SUMMARY.md lists {} twice", e.src));
        }
    }
    for orphan in markdown_files(&docs_dir)? {
        if orphan != "SUMMARY.md" && !pages.contains_key(&orphan) {
            errors.push(format!(
                "{}/{orphan} is not listed in SUMMARY.md",
                opts.docs
            ));
        }
    }

    let langs = Languages::new()?;
    let mut estates = Estates::new(&opts.repo);
    let mut ctx = Context {
        repo: &opts.repo,
        docs: &opts.docs,
        pages: &pages,
        langs: &langs,
        estates: &mut estates,
    };
    let mut rendered = BTreeMap::new();
    for e in &entries {
        let path = docs_dir.join(&e.src);
        let text = fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
        let page = markdown::render(&e.src, &text, &mut ctx);
        errors.extend(page.errors.iter().cloned());
        rendered.insert(e.src.clone(), page);
    }
    for (src, page) in &rendered {
        for (target, anchor) in &page.anchor_links {
            if !rendered[target].anchors.contains(anchor) {
                errors.push(format!("{src}: no heading `#{anchor}` in {target}"));
            }
        }
    }
    if !errors.is_empty() {
        bail!(
            "the site has {} problem(s):\n  {}",
            errors.len(),
            errors.join("\n  ")
        );
    }

    let theme = opts.repo.join(&opts.theme);
    let layout = fs::read_to_string(theme.join("layout.html"))
        .with_context(|| format!("read {}", theme.join("layout.html").display()))?;
    let logo_path = theme.join("static/logo.svg");
    let logo =
        fs::read_to_string(&logo_path).with_context(|| format!("read {}", logo_path.display()))?;
    let logo = logo.trim();
    prepare(&opts.out)?;
    for (i, e) in entries.iter().enumerate() {
        let url = &pages[&e.src];
        let prev = i.checked_sub(1).map(|j| entries[j]);
        let next = entries.get(i + 1).copied();
        let html = fill(
            &layout,
            &[
                ("title", &page_title(e, url)),
                ("logo", logo),
                ("path", url),
                ("nav", &nav(&items, Some(url))),
                ("content", &rendered[&e.src].html),
                ("pager", &pager(prev, next)),
            ],
        );
        write(
            &opts
                .out
                .join(url.trim_start_matches('/'))
                .join("index.html"),
            &html,
        )?;
    }
    let not_found = fill(
        &layout,
        &[
            ("title", "Not found · topnetio"),
            ("logo", logo),
            ("path", "/404.html"),
            ("nav", &nav(&items, None)),
            (
                "content",
                "<h1 id=\"not-found\">Not found</h1>\n<p>Nothing lives at this address. <a href=\"/\">Start from the top</a>.</p>\n",
            ),
            ("pager", ""),
        ],
    );
    write(&opts.out.join("404.html"), &not_found)?;
    copy_dir(&theme.join("static"), &opts.out)?;
    write(&opts.out.join("favicon.svg"), &favicon(logo))?;
    Ok(entries.len())
}

fn page_title(e: &Entry, url: &str) -> String {
    if url == "/" {
        "topnetio".to_owned()
    } else {
        format!("{} · topnetio", escape(&e.title))
    }
}

/// The tab icon: the logo, which draws in `currentColor`, in a fixed colour
/// that reads on light and dark tab bars.
pub fn favicon(logo: &str) -> String {
    logo.replace("currentColor", FAVICON_COLOR)
        .replace(" aria-hidden=\"true\"", "")
}

/// The favicon's colour: between the light and dark accents.
const FAVICON_COLOR: &str = "#557cb6";

/// Replaces each `{{key}}` in `template` once. Inserted text is not scanned
/// again, so page content may contain `{{` safely.
pub fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len() * 2);
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find("}}") {
            Some(end) => {
                let key = after[..end].trim();
                match values.iter().find(|(k, _)| *k == key) {
                    Some((_, v)) => out.push_str(v),
                    None => out.push_str(&rest[start..start + 2 + end + 2]),
                }
                rest = &after[end + 2..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// The nav list, with the current page marked.
pub fn nav(items: &[Item], current: Option<&str>) -> String {
    let mut html = String::from("<ul>\n");
    for item in items {
        match item {
            Item::Label(label) => {
                html.push_str(&format!("<li class=\"label\">{}</li>\n", escape(label)));
            }
            Item::Page(e) => {
                let url = summary::url(&e.src);
                let class = if e.depth > 0 {
                    format!(" class=\"d{}\"", e.depth.min(3))
                } else {
                    String::new()
                };
                let here = if current == Some(url.as_str()) {
                    " aria-current=\"page\""
                } else {
                    ""
                };
                html.push_str(&format!(
                    "<li{class}><a href=\"{url}\"{here}>{}</a></li>\n",
                    escape(&e.title)
                ));
            }
        }
    }
    html.push_str("</ul>");
    html
}

/// Previous and next links at the bottom of a page.
pub fn pager(prev: Option<&Entry>, next: Option<&Entry>) -> String {
    let link = |e: &Entry, rel: &str, label: &str| {
        format!(
            "<a rel=\"{rel}\" href=\"{}\"><small>{label}</small>{}</a>",
            summary::url(&e.src),
            escape(&e.title)
        )
    };
    let mut html = String::from("<nav class=\"pager\" aria-label=\"Previous and next page\">");
    match prev {
        Some(e) => html.push_str(&link(e, "prev", "Previous")),
        None => html.push_str("<span></span>"),
    }
    if let Some(e) = next {
        html.push_str(&link(e, "next", "Next"));
    }
    html.push_str("</nav>");
    html
}

/// Every `.md` file under `dir`, relative to it, with `/` separators.
fn markdown_files(dir: &Path) -> Result<Vec<String>> {
    let mut found = Vec::new();
    let mut stack = vec![dir.to_owned()];
    while let Some(d) = stack.pop() {
        for entry in fs::read_dir(&d).with_context(|| format!("read {}", d.display()))? {
            let path = entry?.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "md") {
                let rel = path.strip_prefix(dir).unwrap_or(&path);
                let parts: Vec<String> = rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect();
                found.push(parts.join("/"));
            }
        }
    }
    found.sort();
    Ok(found)
}

/// Creates `out`, or empties it if a previous build made it.
fn prepare(out: &Path) -> Result<()> {
    if out.exists() {
        let empty = fs::read_dir(out)?.next().is_none();
        if !empty && !out.join(MARKER).exists() {
            bail!(
                "{} exists and was not made by topnet-site; choose another --out",
                out.display()
            );
        }
        fs::remove_dir_all(out).with_context(|| format!("remove {}", out.display()))?;
    }
    fs::create_dir_all(out).with_context(|| format!("create {}", out.display()))?;
    fs::write(out.join(MARKER), "")?;
    Ok(())
}

fn write(path: &Path, contents: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    }
    fs::write(path, contents).with_context(|| format!("write {}", path.display()))
}

fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    for entry in fs::read_dir(from).with_context(|| format!("read {}", from.display()))? {
        let path = entry?.path();
        let dest = to.join(path.file_name().unwrap_or_default());
        if path.is_dir() {
            fs::create_dir_all(&dest)?;
            copy_dir(&path, &dest)?;
        } else {
            fs::copy(&path, &dest)
                .with_context(|| format!("copy {} to {}", path.display(), dest.display()))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_does_not_rescan_values() {
        assert_eq!(
            fill("<{{a}}|{{ b }}|{{c}}>", &[("a", "{{b}}"), ("b", "B")]),
            "<{{b}}|B|{{c}}>"
        );
    }

    #[test]
    fn nav_marks_current_and_depth() {
        let items =
            summary::parse("# Summary\n[Home](README.md)\n# Use\n- [A](a.md)\n  - [B](a/b.md)\n")
                .unwrap();
        let html = nav(&items, Some("/a/b/"));
        assert!(html.contains("<li class=\"label\">Use</li>"));
        assert!(
            html.contains("<li class=\"d1\"><a href=\"/a/b/\" aria-current=\"page\">B</a></li>")
        );
        assert!(html.contains("<li><a href=\"/a/\">A</a></li>"));
    }

    #[test]
    fn pager_has_prev_and_next() {
        let a = Entry {
            title: "A".into(),
            src: "a.md".into(),
            depth: 0,
        };
        let b = Entry {
            title: "B".into(),
            src: "README.md".into(),
            depth: 0,
        };
        let html = pager(Some(&b), Some(&a));
        assert!(html.contains(r#"<a rel="prev" href="/"><small>Previous</small>B</a>"#));
        assert!(html.contains(r#"<a rel="next" href="/a/">"#));
        assert!(pager(None, None).contains("<span></span>"));
    }
}
