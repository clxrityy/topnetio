//! Golden test: render the example estate and compare every file with the
//! committed copy under `tests/golden/<host>/`.
//!
//! After an intended change, regenerate with
//! `TOPNET_UPDATE_GOLDEN=1 cargo test -p topnet-core --test render` (or
//! `make golden`) and review the diff.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use topnet_core::{Files, compile, load};

/// Reads the example estate from disk.
struct Disk;

impl Files for Disk {
    fn read_to_string(&self, path: &Path) -> io::Result<String> {
        fs::read_to_string(path)
    }

    fn list_dir(&self, dir: &Path) -> io::Result<Vec<PathBuf>> {
        let mut files = Vec::new();
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            if path.is_file() {
                files.push(path);
            }
        }
        Ok(files)
    }
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries {
        let path = entry.expect("read golden dir").path();
        if path.is_dir() {
            walk(&path, out);
        } else {
            out.push(path);
        }
    }
}

#[test]
fn example_estate_matches_golden_files() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = manifest.join("../../examples/estate/topnet.toml");
    let golden = manifest.join("tests/golden");
    let update = std::env::var_os("TOPNET_UPDATE_GOLDEN").is_some();

    let loaded = load(&root, &Disk);
    let estate = loaded.estate.expect("the example estate is valid");
    let rendered = compile(&estate);

    if update {
        let _ = fs::remove_dir_all(&golden);
    }

    let mut expected: Vec<PathBuf> = Vec::new();
    let mut mismatches: Vec<String> = Vec::new();
    for (host, output) in &rendered.hosts {
        for (path, file) in &output.files {
            let target = golden.join(host).join(path);
            expected.push(target.clone());
            if update {
                fs::create_dir_all(target.parent().expect("has parent")).expect("mkdir");
                fs::write(&target, &file.contents).expect("write golden");
                continue;
            }
            match fs::read_to_string(&target) {
                Ok(text) if text == file.contents => {}
                Ok(text) => mismatches.push(format!(
                    "{} differs:\n--- golden\n{text}\n--- rendered\n{}",
                    target.display(),
                    file.contents
                )),
                Err(_) => mismatches.push(format!("{} is missing", target.display())),
            }
        }
    }

    let mut present = Vec::new();
    walk(&golden, &mut present);
    for stale in present.iter().filter(|p| !expected.contains(p)) {
        mismatches.push(format!("{} is no longer rendered", stale.display()));
    }

    assert!(
        mismatches.is_empty(),
        "{}\n\nIf the change is intended, run `make golden` and review the diff.",
        mismatches.join("\n\n")
    );
}
