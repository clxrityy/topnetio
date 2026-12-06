//! A transport for this machine, for hosts where topnet runs on the host
//! itself, and for tests against a local Docker.

use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::process::{Command, Stdio};

use topnet_core::apply::{self, Output, ProviderError, Transport};

/// Runs commands and writes files on the machine topnet runs on.
#[derive(Debug, Clone, Copy, Default)]
pub struct LocalTransport;

impl Transport for LocalTransport {
    fn target(&self) -> &str {
        "localhost"
    }

    fn run(&self, command: &apply::Command, stdin: Option<&[u8]>) -> Result<Output, ProviderError> {
        let fail = |e: io::Error| {
            ProviderError::new(format!("cannot run `{}`", command.program)).with_source(e)
        };
        let mut child = Command::new(&command.program)
            .args(&command.args)
            .stdin(if stdin.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(fail)?;
        if let (Some(input), Some(mut pipe)) = (stdin, child.stdin.take()) {
            pipe.write_all(input).map_err(fail)?;
        }
        let out = child.wait_with_output().map_err(fail)?;
        Ok(Output::new(out.status.code(), out.stdout, out.stderr))
    }

    fn put_file(&self, path: &str, contents: &[u8], mode: u32) -> Result<(), ProviderError> {
        let path = Path::new(path);
        let fail = |e: io::Error| {
            ProviderError::new(format!("cannot write {}", path.display())).with_source(e)
        };
        let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) else {
            return Err(ProviderError::new(format!(
                "{} has no parent directory",
                path.display()
            )));
        };
        let dir_mode = if mode & 0o077 == 0 { 0o700 } else { 0o755 };
        create_dir_all(dir, dir_mode).map_err(fail)?;

        // Write next to the target, then rename: readers never see half a file.
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let tmp = dir.join(format!(".{name}.topnet-{}", std::process::id()));
        let written = write_new(&tmp, contents, mode).and_then(|()| fs::rename(&tmp, path));
        if written.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        written.map_err(fail)
    }

    fn read_file(&self, path: &str) -> Result<Option<Vec<u8>>, ProviderError> {
        match fs::read(path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(ProviderError::new(format!("cannot read {path}")).with_source(e)),
        }
    }
}

#[cfg(unix)]
fn create_dir_all(dir: &Path, mode: u32) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new().recursive(true).mode(mode).create(dir)
}

#[cfg(not(unix))]
fn create_dir_all(dir: &Path, _mode: u32) -> io::Result<()> {
    fs::create_dir_all(dir)
}

/// Creates `path` with `mode` from the start, so a secret is never readable
/// by others, even briefly.
#[cfg(unix)]
fn write_new(path: &Path, contents: &[u8], mode: u32) -> io::Result<()> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(path)?;
    // The umask may have cleared bits from `mode`; set it exactly.
    file.set_permissions(fs::Permissions::from_mode(mode))?;
    file.write_all(contents)?;
    file.sync_all()
}

#[cfg(not(unix))]
fn write_new(path: &Path, contents: &[u8], _mode: u32) -> io::Result<()> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(contents)?;
    file.sync_all()
}

#[cfg(all(test, unix))]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    use topnet_core::apply::{Command, Transport};

    use super::LocalTransport;

    #[test]
    fn runs_commands_with_stdin() {
        let out = LocalTransport
            .run(
                &Command::new("sh").arg("-c").arg("tr a-z A-Z; exit 3"),
                Some(b"hi"),
            )
            .unwrap();
        assert_eq!(out.status, Some(3));
        assert_eq!(out.stdout, b"HI");
        assert!(!out.success());

        let err = LocalTransport
            .run(&Command::new("/nonexistent/program"), None)
            .unwrap_err();
        assert_eq!(err.to_string(), "cannot run `/nonexistent/program`");
    }

    #[test]
    fn writes_files_atomically_with_their_mode() {
        let dir = std::env::temp_dir().join(format!("topnet-local-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let secret = dir.join("app/secrets/web.env");
        let secret = secret.to_str().unwrap();

        LocalTransport.put_file(secret, b"A=1\n", 0o600).unwrap();
        LocalTransport.put_file(secret, b"A=2\n", 0o600).unwrap();
        assert_eq!(LocalTransport.read_file(secret).unwrap().unwrap(), b"A=2\n");
        let mode = |p: &std::path::Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(secret.as_ref()), 0o600);
        assert_eq!(mode(&dir.join("app/secrets")), 0o700);
        // Only the target remains: no temporary files.
        assert_eq!(fs::read_dir(dir.join("app/secrets")).unwrap().count(), 1);

        let missing = dir.join("nope");
        assert_eq!(
            LocalTransport.read_file(missing.to_str().unwrap()).unwrap(),
            None
        );
        fs::remove_dir_all(&dir).unwrap();
    }
}
