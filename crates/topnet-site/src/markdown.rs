//! One Markdown page to HTML: heading ids, link rewriting, highlighted code
//! and the `include` / `render` directives.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use pulldown_cmark::{CodeBlockKind, CowStr, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use crate::estates::Estates;
use crate::highlight::{Languages, escape};

/// Where GitHub shows files of this repository that are not pages.
pub const REPO_URL: &str = "https://github.com/clxrityy/topnetio";
/// The branch those links point at.
pub const BRANCH: &str = "master";

/// What rendering a page needs from the rest of the build.
pub struct Context<'a> {
    /// The repository root.
    pub repo: &'a Path,
    /// The docs directory, relative to the repository root (`docs`).
    pub docs: &'a str,
    /// Every page: its source file (relative to `docs`) and its URL.
    pub pages: &'a BTreeMap<String, String>,
    /// Highlighters.
    pub langs: &'a Languages,
    /// Example estates for the `render` directive.
    pub estates: &'a mut Estates,
}

/// A rendered page.
#[derive(Debug, Default)]
pub struct Page {
    /// The page body.
    pub html: String,
    /// The `id`s of its headings.
    pub anchors: BTreeSet<String>,
    /// Links to anchors in pages, checked once every page is rendered:
    /// (target page source, anchor).
    pub anchor_links: Vec<(String, String)>,
    /// Problems found: broken links, missing files, failed directives.
    pub errors: Vec<String>,
}

/// Renders the page at `src` (relative to the docs directory).
pub fn render(src: &str, text: &str, ctx: &mut Context<'_>) -> Page {
    let mut page = Page::default();
    let mut opts = Options::empty();
    opts.insert(Options::ENABLE_TABLES);
    opts.insert(Options::ENABLE_STRIKETHROUGH);

    let mut out: Vec<Event<'_>> = Vec::new();
    let mut events = Parser::new_ext(text, opts);
    while let Some(event) = events.next() {
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                let inner =
                    take_until(&mut events, |e| matches!(e, Event::End(TagEnd::Heading(_))));
                let inner = rewrite_links(inner, src, ctx, &mut page);
                let id = unique(slug(&plain_text(&inner)), &mut page.anchors);
                let mut body = String::new();
                pulldown_cmark::html::push_html(&mut body, inner.into_iter());
                let n = level_number(level);
                out.push(Event::Html(CowStr::from(format!(
                    "<h{n} id=\"{id}\">{body}</h{n}>\n"
                ))));
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                let code: String =
                    take_until(&mut events, |e| matches!(e, Event::End(TagEnd::CodeBlock)))
                        .into_iter()
                        .filter_map(|e| match e {
                            Event::Text(t) => Some(t.into_string()),
                            _ => None,
                        })
                        .collect();
                let info = match kind {
                    CodeBlockKind::Fenced(info) => info.into_string(),
                    CodeBlockKind::Indented => String::new(),
                };
                let html = code_block(&info, &code, ctx).unwrap_or_else(|e| {
                    page.errors.push(format!("{src}: ```{info}: {e:#}"));
                    String::new()
                });
                out.push(Event::Html(CowStr::from(html)));
            }
            other => out.extend(rewrite_links(vec![other], src, ctx, &mut page)),
        }
    }
    pulldown_cmark::html::push_html(&mut page.html, out.into_iter());
    page
}

/// Collects events up to (not including) the matching end, which is consumed.
fn take_until<'a>(
    events: &mut impl Iterator<Item = Event<'a>>,
    is_end: impl Fn(&Event<'a>) -> bool,
) -> Vec<Event<'a>> {
    let mut inner = Vec::new();
    for e in events.by_ref() {
        if is_end(&e) {
            break;
        }
        inner.push(e);
    }
    inner
}

fn level_number(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

fn plain_text(events: &[Event<'_>]) -> String {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Text(t) | Event::Code(t) => Some(t.as_ref()),
            _ => None,
        })
        .collect()
}

/// A GitHub-style heading id: lowercase, spaces to `-`, punctuation dropped.
pub fn slug(text: &str) -> String {
    text.trim()
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            ' ' => Some('-'),
            c if c.is_alphanumeric() || c == '-' || c == '_' => Some(c),
            _ => None,
        })
        .collect()
}

fn unique(base: String, taken: &mut BTreeSet<String>) -> String {
    let mut id = base.clone();
    let mut n = 1;
    while taken.contains(&id) {
        id = format!("{base}-{n}");
        n += 1;
    }
    taken.insert(id.clone());
    id
}

fn rewrite_links<'a>(
    events: Vec<Event<'a>>,
    src: &str,
    ctx: &Context<'_>,
    page: &mut Page,
) -> Vec<Event<'a>> {
    events
        .into_iter()
        .map(|e| match e {
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                id,
            }) => {
                let dest = match resolve(&dest_url, src, ctx) {
                    Ok(Target::Url(url)) => url,
                    Ok(Target::Page {
                        url,
                        page: target,
                        anchor,
                    }) => {
                        if let Some(anchor) = anchor {
                            page.anchor_links.push((target, anchor));
                        }
                        url
                    }
                    Err(e) => {
                        page.errors.push(format!("{src}: link `{dest_url}`: {e}"));
                        dest_url.into_string()
                    }
                };
                Event::Start(Tag::Link {
                    link_type,
                    dest_url: CowStr::from(dest),
                    title,
                    id,
                })
            }
            other => other,
        })
        .collect()
}

/// Where a link goes once rewritten.
#[derive(Debug, PartialEq, Eq)]
pub enum Target {
    /// Somewhere outside the site's pages; nothing more to check.
    Url(String),
    /// A page of the site, possibly at an anchor checked later.
    Page {
        /// The rewritten link.
        url: String,
        /// The target page's source.
        page: String,
        /// The anchor, if any.
        anchor: Option<String>,
    },
}

/// Rewrites a link found in the page at `src`.
///
/// Links to other pages (`install.md#x`) become their URLs (`/install/#x`).
/// Links to other files in the repository become GitHub links. External and
/// absolute links are kept.
pub fn resolve(dest: &str, src: &str, ctx: &Context<'_>) -> Result<Target, String> {
    if dest.contains("://") || dest.starts_with("mailto:") || dest.starts_with('/') {
        return Ok(Target::Url(dest.to_owned()));
    }
    let (path, anchor) = match dest.split_once('#') {
        Some((p, a)) => (p, Some(a.to_owned())),
        None => (dest, None),
    };
    if path.is_empty() {
        let url = format!("#{}", anchor.clone().unwrap_or_default());
        return Ok(Target::Page {
            url,
            page: src.to_owned(),
            anchor,
        });
    }
    let base = match src.rsplit_once('/') {
        Some((dir, _)) => format!("{}/{dir}", ctx.docs),
        None => ctx.docs.to_owned(),
    };
    let full = normalize(&format!("{base}/{path}"))
        .ok_or_else(|| "goes outside the repository".to_owned())?;
    let docs_prefix = format!("{}/", ctx.docs);
    if let Some(page_src) = full.strip_prefix(&docs_prefix)
        && page_src.ends_with(".md")
    {
        let Some(url) = ctx.pages.get(page_src) else {
            return Err(format!("`{page_src}` is not listed in SUMMARY.md"));
        };
        let with_anchor = match &anchor {
            Some(a) => format!("{url}#{a}"),
            None => url.clone(),
        };
        return Ok(Target::Page {
            url: with_anchor,
            page: page_src.to_owned(),
            anchor,
        });
    }
    let on_disk = ctx.repo.join(&full);
    let kind = if on_disk.is_dir() {
        "tree"
    } else if on_disk.is_file() {
        "blob"
    } else {
        return Err(format!("`{full}` does not exist"));
    };
    let mut url = format!("{REPO_URL}/{kind}/{BRANCH}/{full}");
    if let Some(a) = anchor {
        url = format!("{url}#{a}");
    }
    Ok(Target::Url(url))
}

/// Resolves `.` and `..` in a `/`-separated relative path. `None` if it climbs
/// above its start.
pub fn normalize(path: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            p => parts.push(p),
        }
    }
    Some(parts.join("/"))
}

/// Renders a fenced block: plain code, or an `include` / `render` directive.
fn code_block(info: &str, code: &str, ctx: &mut Context<'_>) -> anyhow::Result<String> {
    let mut words = info.split_whitespace();
    let first = words.next().unwrap_or("");
    let args: Vec<&str> = words.collect();
    match first {
        "include" => {
            let [path] = args[..] else {
                anyhow::bail!("expected `include <path>`");
            };
            let text = std::fs::read_to_string(ctx.repo.join(path))
                .map_err(|e| anyhow::anyhow!("cannot read {path}: {e}"))?;
            let lang = Languages::for_path(path);
            Ok(figure(path, lang, &ctx.langs.html(lang, &text)?))
        }
        "render" => {
            let [estate, file] = args[..] else {
                anyhow::bail!("expected `render <estate dir> <host>/<file>`");
            };
            let text = ctx.estates.file(estate, file)?;
            let lang = Languages::for_path(file);
            let caption = format!(".topnet/out/{file}");
            Ok(figure(&caption, lang, &ctx.langs.html(lang, &text)?))
        }
        lang => {
            let lang = if lang.is_empty() { "text" } else { lang };
            Ok(format!(
                "<pre><code class=\"language-{}\">{}</code></pre>\n",
                escape(lang),
                ctx.langs.html(lang, code)?
            ))
        }
    }
}

/// A code block with a file name above it.
fn figure(caption: &str, lang: &str, body: &str) -> String {
    format!(
        "<figure class=\"file\"><figcaption>{}</figcaption><pre><code class=\"language-{lang}\">{body}</code></pre></figure>\n",
        escape(caption)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_ctx<T>(f: impl FnOnce(&mut Context<'_>) -> T) -> T {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let pages = BTreeMap::from([
            ("README.md".to_owned(), "/".to_owned()),
            ("install.md".to_owned(), "/install/".to_owned()),
            ("examples/hbd.md".to_owned(), "/examples/hbd/".to_owned()),
        ]);
        let langs = Languages::new().unwrap();
        let mut estates = Estates::new(&repo);
        let mut ctx = Context {
            repo: &repo,
            docs: "docs",
            pages: &pages,
            langs: &langs,
            estates: &mut estates,
        };
        f(&mut ctx)
    }

    #[test]
    fn rewrites_page_links() {
        with_ctx(|ctx| {
            assert_eq!(
                resolve("install.md#dnf", "README.md", ctx),
                Ok(Target::Page {
                    url: "/install/#dnf".into(),
                    page: "install.md".into(),
                    anchor: Some("dnf".into())
                })
            );
            assert_eq!(
                resolve("../install.md", "examples/hbd.md", ctx),
                Ok(Target::Page {
                    url: "/install/".into(),
                    page: "install.md".into(),
                    anchor: None
                })
            );
        });
    }

    #[test]
    fn repo_files_go_to_github_and_must_exist() {
        with_ctx(|ctx| {
            assert_eq!(
                resolve("../Cargo.toml", "README.md", ctx),
                Ok(Target::Url(format!("{REPO_URL}/blob/{BRANCH}/Cargo.toml")))
            );
            assert_eq!(
                resolve("../crates", "README.md", ctx),
                Ok(Target::Url(format!("{REPO_URL}/tree/{BRANCH}/crates")))
            );
            assert!(resolve("../nope.txt", "README.md", ctx).is_err());
            assert!(resolve("missing.md", "README.md", ctx).is_err());
            assert!(resolve("../../../x", "README.md", ctx).is_err());
        });
    }

    #[test]
    fn keeps_external_links() {
        with_ctx(|ctx| {
            assert_eq!(
                resolve("https://x.dev/a.md", "README.md", ctx),
                Ok(Target::Url("https://x.dev/a.md".into()))
            );
        });
    }

    #[test]
    fn headings_get_unique_ids_and_links_are_reported() {
        let page = with_ctx(|ctx| {
            render(
                "README.md",
                "# Hi `there`\n\n## Hi there\n\n[x](gone.md) [y](install.md#a)\n\n```toml\na = 1\n```\n",
                ctx,
            )
        });
        assert!(
            page.html
                .contains(r#"<h1 id="hi-there">Hi <code>there</code></h1>"#),
            "{}",
            page.html
        );
        assert!(
            page.html.contains(r#"<h2 id="hi-there-1">"#),
            "{}",
            page.html
        );
        assert!(page.html.contains(r#"href="/install/#a""#));
        assert!(page.html.contains("hl-property"));
        assert_eq!(page.errors.len(), 1, "{:?}", page.errors);
        assert_eq!(page.anchor_links, vec![("install.md".into(), "a".into())]);
    }

    #[test]
    fn bad_directives_are_errors() {
        let page = with_ctx(|ctx| {
            render(
                "README.md",
                "```include nope.toml\n```\n\n```render\n```\n",
                ctx,
            )
        });
        assert_eq!(page.errors.len(), 2, "{:?}", page.errors);
    }

    #[test]
    fn slugs() {
        assert_eq!(
            slug("The estate root: topnet.toml"),
            "the-estate-root-topnettoml"
        );
        assert_eq!(slug("Fedora, RHEL"), "fedora-rhel");
    }
}
