//! End-to-end tests for `topnet validate`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn topnet(config: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_topnet"))
        .arg("-c")
        .arg(config)
        .arg("validate")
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
        fs::create_dir_all(dir.join("projects")).expect("create temp dir");
        Self(dir)
    }

    fn write(&self, rel: &str, contents: &str) -> PathBuf {
        let path = self.0.join(rel);
        fs::write(&path, contents).expect("write file");
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn example_estate_is_valid() {
    let config = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/estate/topnet.toml");
    let out = topnet(&config);
    let (stdout, stderr) = (text(&out.stdout), text(&out.stderr));
    assert!(out.status.success(), "stderr:\n{stderr}");
    assert!(
        stdout.starts_with("ok: 1 host, 3 projects, 8 services, 7 routes"),
        "stdout: {stdout}"
    );
    assert!(!stderr.contains("error:"), "stderr:\n{stderr}");
}

/// The real projects shown on topnetio.com's Examples pages.
#[test]
fn showcase_estate_is_valid() {
    let config = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/showcase/topnet.toml");
    let out = topnet(&config);
    let (stdout, stderr) = (text(&out.stdout), text(&out.stderr));
    assert!(out.status.success(), "stderr:\n{stderr}");
    assert!(
        stdout.starts_with("ok: 1 host, 3 projects, 6 services, 6 routes"),
        "stdout: {stdout}"
    );
    assert!(!stderr.contains("error:"), "stderr:\n{stderr}");
}

#[test]
fn reports_file_and_key_path_and_fails() {
    let dir = TempDir::new("validate-invalid");
    let root = dir.write(
        "topnet.toml",
        "version = 1\ninclude = [\"projects/*.toml\"]\n\n[hosts.vps1]\nssh = \"deploy@vps1\"\n",
    );
    dir.write(
        "projects/bad.toml",
        "project = \"bad\"\nhost = \"vps1\"\n\n[services.nats]\nimage = \"nats:2.10\"\n",
    );

    let out = topnet(&root);
    let stderr = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "stderr:\n{stderr}");
    assert!(
        stderr.contains("bad.toml: services.nats.image: image `nats:2.10` is not fully qualified"),
        "stderr:\n{stderr}"
    );
    assert!(
        stderr.contains("help: write `docker.io/library/nats:2.10`"),
        "stderr:\n{stderr}"
    );
    assert!(stderr.contains("failed: 1 error"), "stderr:\n{stderr}");
}

#[test]
fn reports_a_missing_root_config() {
    let dir = TempDir::new("validate-missing");
    let out = topnet(&dir.0.join("nope.toml"));
    let stderr = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr.contains("nope.toml: cannot read file"),
        "stderr:\n{stderr}"
    );
}

#[test]
fn init_writes_a_valid_estate_and_never_overwrites() {
    let dir = TempDir::new("init");
    let estate = dir.0.join("estate");
    let init = || {
        Command::new(env!("CARGO_BIN_EXE_topnet"))
            .arg("init")
            .arg(&estate)
            .output()
            .expect("run topnet init")
    };

    let out = init();
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(
        text(&out.stdout).contains("created"),
        "{}",
        text(&out.stdout)
    );

    let out = topnet(&estate.join("topnet.toml"));
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "ok: 1 host, 1 project, 2 services, 1 route\n"
    );

    let out = init();
    assert!(!out.status.success());
    assert!(
        text(&out.stderr).contains("not overwriting"),
        "{}",
        text(&out.stderr)
    );
}

#[test]
fn unfinished_commands_exit_with_2() {
    for command in ["plan", "apply", "destroy", "doctor", "status"] {
        let out = Command::new(env!("CARGO_BIN_EXE_topnet"))
            .arg(command)
            .output()
            .expect("run topnet");
        assert_eq!(out.status.code(), Some(2), "{command}");
        let stderr = text(&out.stderr);
        assert!(stderr.contains("not available yet"), "{command}: {stderr}");
        assert!(
            stderr.contains(&format!("`topnet {command}`")),
            "{command}: {stderr}"
        );
    }
}

#[test]
fn prints_shell_completions() {
    let out = Command::new(env!("CARGO_BIN_EXE_topnet"))
        .args(["completions", "bash"])
        .output()
        .expect("run topnet completions");
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(text(&out.stdout).contains("topnet"));
}
