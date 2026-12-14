//! End-to-end tests for `topnet-site build`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn build(repo: &Path, out: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_topnet-site"))
        .arg("build")
        .arg("--repo")
        .arg(repo)
        .arg("--out")
        .arg(out)
        .output()
        .expect("run topnet-site")
}

/// A scratch directory under the system temp dir, removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("topnet-site-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }

    fn write(&self, rel: &str, contents: &str) {
        let path = self.0.join(rel);
        fs::create_dir_all(path.parent().unwrap()).expect("create dir");
        fs::write(path, contents).expect("write file");
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn builds_the_real_site() {
    let tmp = TempDir::new("real");
    let out = tmp.0.join("site");
    let result = build(&repo(), &out);
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(result.status.success(), "stderr:\n{stderr}");

    let home = fs::read_to_string(out.join("index.html")).unwrap();
    assert!(home.contains("<title>topnetio</title>"));
    assert!(home.contains("<svg"), "the logo is inlined");
    // Render output for the showcase estate is generated, not pasted.
    assert!(
        home.contains("topnetio--web"),
        "rendered compose is inlined"
    );

    let hbd = fs::read_to_string(out.join("examples/hbd/index.html")).unwrap();
    assert!(hbd.contains(r#"aria-current="page">hbd.clxrity.xyz</a>"#));
    assert!(hbd.contains("hl-property"));
    assert!(hbd.contains(r#"rel="prev""#) && hbd.contains(r#"rel="next""#));

    for file in ["404.html", "style.css", "logo.svg", "favicon.svg"] {
        assert!(out.join(file).is_file(), "{file}");
    }
    let favicon = fs::read_to_string(out.join("favicon.svg")).unwrap();
    assert!(!favicon.contains("currentColor"));

    // A rebuild replaces its own output.
    assert!(build(&repo(), &out).status.success());
}

fn mini_repo(tmp: &TempDir, readme: &str) {
    tmp.write(
        "docs/SUMMARY.md",
        "# Summary\n\n[Home](README.md)\n- [Other](other.md)\n",
    );
    tmp.write("docs/README.md", readme);
    tmp.write("docs/other.md", "# Other\n\n## Real heading\n");
    tmp.write(
        "site/layout.html",
        "<title>{{title}}</title>{{logo}}{{nav}}{{content}}{{pager}}",
    );
    tmp.write(
        "site/static/logo.svg",
        "<svg fill=\"currentColor\"></svg>\n",
    );
}

#[test]
fn broken_links_and_anchors_fail_the_build() {
    let tmp = TempDir::new("broken");
    mini_repo(
        &tmp,
        "# Home\n\n[gone](gone.md) [bad anchor](other.md#nope) [file](../missing.txt)\n",
    );
    let out = tmp.0.join("out");
    let result = build(&tmp.0, &out);
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(!result.status.success());
    assert!(stderr.contains("3 problem(s)"), "stderr:\n{stderr}");
    assert!(stderr.contains("gone.md"), "stderr:\n{stderr}");
    assert!(stderr.contains("#nope"), "stderr:\n{stderr}");
    assert!(stderr.contains("missing.txt"), "stderr:\n{stderr}");
    assert!(!out.exists(), "nothing is written when a page is broken");
}

#[test]
fn unlisted_pages_fail_the_build() {
    let tmp = TempDir::new("orphan");
    mini_repo(&tmp, "# Home\n\n[ok](other.md#real-heading)\n");
    tmp.write("docs/stray.md", "# Stray\n");
    let result = build(&tmp.0, &tmp.0.join("out"));
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(!result.status.success());
    assert!(
        stderr.contains("stray.md is not listed"),
        "stderr:\n{stderr}"
    );
}

#[test]
fn refuses_to_replace_a_foreign_directory() {
    let tmp = TempDir::new("foreign");
    mini_repo(&tmp, "# Home\n");
    tmp.write("out/keep.txt", "mine");
    let result = build(&tmp.0, &tmp.0.join("out"));
    assert!(!result.status.success());
    assert!(tmp.0.join("out/keep.txt").exists());
}
