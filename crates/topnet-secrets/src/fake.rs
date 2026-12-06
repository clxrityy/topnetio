//! An in-memory resolver with fixed values, for tests.

use std::collections::BTreeMap;

use topnet_core::SecretRef;
use topnet_core::apply::{ProviderError, SecretResolver, SecretValue, Secrets};

/// Resolves references from a fixed map, for tests. A reference it has no
/// value for is an error, as it would be in a real secrets manager.
#[derive(Debug, Clone, Default)]
pub struct FakeResolver {
    scheme: String,
    values: BTreeMap<String, String>,
}

impl FakeResolver {
    /// A resolver for `<scheme>://` references with no values yet.
    pub fn new(scheme: impl Into<String>) -> Self {
        Self {
            scheme: scheme.into(),
            values: BTreeMap::new(),
        }
    }

    /// Adds the value for `reference`.
    #[must_use]
    pub fn with(mut self, reference: impl Into<String>, value: impl Into<String>) -> Self {
        self.values.insert(reference.into(), value.into());
        self
    }
}

impl SecretResolver for FakeResolver {
    fn scheme(&self) -> &str {
        &self.scheme
    }

    fn resolve(&self, references: &[SecretRef]) -> Result<Secrets, ProviderError> {
        references
            .iter()
            .map(|r| match self.values.get(r.as_str()) {
                Some(v) => Ok((r.clone(), SecretValue::new(v.clone()))),
                None => Err(ProviderError::new(format!("no value for `{r}`"))),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::FakeResolver;
    use topnet_core::apply::SecretResolver;

    #[test]
    fn resolves_known_references_and_rejects_others() {
        let fake = FakeResolver::new("op").with("op://v/i/f", "s3cret");
        let known = "op://v/i/f".parse().unwrap();
        let secrets = fake.resolve(&[known]).unwrap();
        assert_eq!(secrets.values().next().unwrap().expose(), "s3cret");

        let unknown = "op://v/i/other".parse().unwrap();
        let err = fake.resolve(&[unknown]).unwrap_err();
        assert_eq!(err.to_string(), "no value for `op://v/i/other`");
    }
}
