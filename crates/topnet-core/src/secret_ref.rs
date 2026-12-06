//! References to secrets held in an external manager.

use std::fmt;
use std::str::FromStr;

/// A reference to a secret, written `<scheme>://<path>`, such as
/// `op://vault/item/field` for 1Password.
///
/// Config only ever holds the reference. The value is read at apply time by a
/// [`crate::apply::SecretResolver`].
///
/// Parsing checks only the generic shape: a scheme of lowercase letters,
/// digits, `+`, `-` or `.` that starts with a letter, then `://`, then a
/// non-empty path without whitespace. The secrets provider whose
/// [`scheme`](crate::provider::SecretsProvider::scheme) matches checks the
/// path during validation.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SecretRef {
    text: String,
    scheme_len: usize,
}

impl SecretRef {
    /// The reference as written, such as `op://infra/app/session-secret`.
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// The scheme, such as `op`.
    pub fn scheme(&self) -> &str {
        &self.text[..self.scheme_len]
    }

    /// Everything after `://`, such as `infra/app/session-secret`.
    pub fn path(&self) -> &str {
        &self.text[self.scheme_len + 3..]
    }
}

impl FromStr for SecretRef {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        // Never echo the value in an error: it may be a secret pasted in by mistake.
        let Some((scheme, path)) = s.split_once("://") else {
            return Err(
                "expected a secret reference such as `op://vault/item/field` (value not shown)"
                    .to_owned(),
            );
        };
        let scheme_ok = scheme.starts_with(|c: char| c.is_ascii_lowercase())
            && scheme
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "+-.".contains(c));
        if !scheme_ok {
            return Err(
                "a secret reference must start with a lowercase scheme such as `op://` (value not shown)"
                    .to_owned(),
            );
        }
        if path.is_empty() || path.contains(char::is_whitespace) {
            return Err(format!(
                "`{scheme}://` must be followed by a path without spaces (value not shown)"
            ));
        }
        Ok(Self {
            text: s.to_owned(),
            scheme_len: scheme.len(),
        })
    }
}

impl fmt::Display for SecretRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

#[cfg(test)]
mod tests {
    use super::SecretRef;

    #[test]
    fn splits_scheme_and_path() {
        let r: SecretRef = "op://vault/item/field".parse().unwrap();
        assert_eq!(r.scheme(), "op");
        assert_eq!(r.path(), "vault/item/field");
        assert_eq!(r.as_str(), "op://vault/item/field");

        let r: SecretRef = "vault+kv2://secret/data/app#token".parse().unwrap();
        assert_eq!(r.scheme(), "vault+kv2");
    }

    #[test]
    fn rejects_malformed_references() {
        assert!("op:/vault/item".parse::<SecretRef>().is_err());
        assert!("OP://vault/item".parse::<SecretRef>().is_err());
        assert!("1p://vault/item".parse::<SecretRef>().is_err());
        assert!("op://".parse::<SecretRef>().is_err());
        assert!("op://vault/my item".parse::<SecretRef>().is_err());
    }

    #[test]
    fn never_echoes_a_literal_value() {
        for value in ["hunter2", "Hunter2://x", "op://hunter 2"] {
            let err = value.parse::<SecretRef>().unwrap_err();
            assert!(!err.contains("hunter"), "{err}");
        }
    }
}
