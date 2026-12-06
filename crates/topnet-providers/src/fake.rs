//! In-memory providers for tests: a transport that records what it was asked
//! to do, and an ingress applier with scripted changes.

use std::collections::BTreeMap;
use std::sync::Mutex;

use topnet_core::apply::{
    Change, Command, IngressApplier, IngressInput, Output, ProviderError, Transport,
};

/// A transport that records commands and keeps files in memory.
///
/// Commands answer with the output registered for their program, or an empty
/// success.
#[derive(Debug, Default)]
pub struct FakeTransport {
    target: String,
    responses: BTreeMap<String, Output>,
    state: Mutex<State>,
}

#[derive(Debug, Default)]
struct State {
    commands: Vec<Command>,
    files: BTreeMap<String, (Vec<u8>, u32)>,
}

impl FakeTransport {
    /// A fake host called `target`.
    pub fn new(target: impl Into<String>) -> Self {
        Self {
            target: target.into(),
            ..Self::default()
        }
    }

    /// Answers every run of `program` with `output`.
    #[must_use]
    pub fn respond(mut self, program: impl Into<String>, output: Output) -> Self {
        self.responses.insert(program.into(), output);
        self
    }

    /// Every command run so far, in order.
    pub fn commands(&self) -> Vec<Command> {
        self.lock().commands.clone()
    }

    /// The contents and mode of a written file.
    pub fn file(&self, path: &str) -> Option<(Vec<u8>, u32)> {
        self.lock().files.get(path).cloned()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl Transport for FakeTransport {
    fn target(&self) -> &str {
        &self.target
    }

    fn run(&self, command: &Command, _stdin: Option<&[u8]>) -> Result<Output, ProviderError> {
        self.lock().commands.push(command.clone());
        Ok(self
            .responses
            .get(&command.program)
            .cloned()
            .unwrap_or_else(|| Output::new(Some(0), Vec::new(), Vec::new())))
    }

    fn put_file(&self, path: &str, contents: &[u8], mode: u32) -> Result<(), ProviderError> {
        self.lock()
            .files
            .insert(path.to_owned(), (contents.to_vec(), mode));
        Ok(())
    }

    fn read_file(&self, path: &str) -> Result<Option<Vec<u8>>, ProviderError> {
        Ok(self.lock().files.get(path).map(|(c, _)| c.clone()))
    }
}

/// An ingress applier whose remote state is a list of pending changes: `plan`
/// lists them, and `apply` makes them, after which there are none.
#[derive(Debug)]
pub struct FakeIngressApplier {
    provider: String,
    pending: Mutex<Vec<Change>>,
}

impl FakeIngressApplier {
    /// An applier for `provider` with these changes pending.
    pub fn new(provider: impl Into<String>, pending: Vec<Change>) -> Self {
        Self {
            provider: provider.into(),
            pending: Mutex::new(pending),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<Change>> {
        self.pending
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl IngressApplier for FakeIngressApplier {
    fn provider(&self) -> &str {
        &self.provider
    }

    fn plan(&self, _input: &IngressInput<'_>) -> Result<Vec<Change>, ProviderError> {
        Ok(self.lock().clone())
    }

    fn apply(&self, _input: &IngressInput<'_>) -> Result<Vec<Change>, ProviderError> {
        Ok(std::mem::take(&mut *self.lock()))
    }
}

#[cfg(test)]
mod tests {
    use topnet_core::apply::{Command, Output, Transport};

    use super::FakeTransport;

    #[test]
    fn records_commands_and_files() {
        let host = FakeTransport::new("vps1")
            .respond("docker", Output::new(Some(0), b"29.5".to_vec(), Vec::new()));
        let out = host
            .run(&Command::new("docker").arg("version"), None)
            .unwrap();
        assert_eq!(out.stdout, b"29.5");
        host.put_file("/opt/x/a.env", b"A=1", 0o600).unwrap();
        assert_eq!(host.commands()[0].args, ["version"]);
        assert_eq!(host.file("/opt/x/a.env"), Some((b"A=1".to_vec(), 0o600)));
        assert_eq!(host.read_file("/opt/x/b").unwrap(), None);
    }
}
