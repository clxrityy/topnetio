//! End-to-end tests for `topnet render`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn example() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/estate/topnet.toml")
}

fn render(out: &Path, extra: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_topnet"))
        .arg("-c")
        .arg(example())
        .args(extra)
        .arg("render")
        .arg("--out")
        .arg(out)
        .output()
        .expect("run topnet")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A scratch directory under the system temp dir, removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("topnet-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn files_under(dir: &Path) -> Vec<String> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) {
        for entry in fs::read_dir(dir).expect("read dir") {
            let path = entry.expect("entry").path();
            if path.is_dir() {
                walk(base, &path, out);
            } else {
                let rel = path.strip_prefix(base).expect("under base");
                out.push(rel.display().to_string());
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

#[test]
fn renders_the_example_estate() {
    let tmp = TempDir::new("render-example");
    let out = tmp.0.join("out");
    let result = render(&out, &[]);
    assert!(result.status.success(), "stderr:\n{}", text(&result.stderr));
    assert!(
        text(&result.stdout).contains("rendered vps1: 11 files"),
        "stdout: {}",
        text(&result.stdout)
    );

    let files = files_under(&out);
    assert!(files.contains(&".topnet-render".to_owned()), "{files:?}");
    for expected in [
        "vps1/_host/compose.yaml",
        "vps1/_tunnel/ingress.json",
        "vps1/fixture/compose.yaml",
        "vps1/fixture/secrets/whoami.env",
    ] {
        assert!(
            files.contains(&expected.to_owned()),
            "{expected}: {files:?}"
        );
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = |p: &str| {
            fs::metadata(out.join(p))
                .expect("metadata")
                .permissions()
                .mode()
                & 0o777
        };
        assert_eq!(mode("vps1/fixture/secrets/whoami.env"), 0o600);
        assert_eq!(mode("vps1/fixture/secrets"), 0o700);
        assert_eq!(mode("vps1/_host/secrets/cloudflared.env"), 0o600);
        assert_eq!(mode("vps1/fixture/compose.yaml") & 0o600, 0o600);
    }

    // Rendering again replaces the previous output.
    fs::write(out.join("vps1/stale.txt"), "old").expect("write");
    let again = render(&out, &[]);
    assert!(again.status.success(), "stderr:\n{}", text(&again.stderr));
    assert!(!out.join("vps1/stale.txt").exists());
}

#[test]
fn filters_by_project() {
    let tmp = TempDir::new("render-project");
    let out = tmp.0.join("out");
    let all = render(&out, &[]);
    assert!(all.status.success(), "stderr:\n{}", text(&all.stderr));
    assert!(out.join("vps1/site/compose.yaml").exists());

    // `--project` rewrites the whole host directory, so the other projects'
    // earlier output on that host is gone afterwards.
    let result = render(&out, &["--project", "fixture"]);
    assert!(result.status.success(), "stderr:\n{}", text(&result.stderr));
    let files = files_under(&out.join("vps1"));
    assert!(files.iter().any(|f| f.starts_with("fixture/")), "{files:?}");
    assert!(files.iter().any(|f| f.starts_with("_host/")), "{files:?}");
    assert!(files.iter().any(|f| f.starts_with("_tunnel/")), "{files:?}");
    for other in ["site/", "app/"] {
        assert!(!files.iter().any(|f| f.starts_with(other)), "{files:?}");
    }

    let unknown = render(&out, &["--project", "nope"]);
    assert_eq!(unknown.status.code(), Some(1));
    assert!(text(&unknown.stderr).contains("unknown project `nope`"));
}

#[test]
fn filters_by_host() {
    let tmp = TempDir::new("render-host");
    let out = tmp.0.join("out");
    let result = render(&out, &["--host", "vps1"]);
    assert!(result.status.success(), "stderr:\n{}", text(&result.stderr));
    assert!(out.join("vps1/_host/compose.yaml").exists());

    let unknown = render(&out, &["--host", "nope"]);
    assert_eq!(unknown.status.code(), Some(1));
    assert!(
        text(&unknown.stderr).contains("unknown host `nope`"),
        "{}",
        text(&unknown.stderr)
    );
}
