//! References to secrets held in an external manager.

use std::fmt;
use std::str::FromStr;

/// A reference to a 1Password secret, written `op://vault/item/field` or
/// `op://vault/item/section/field`.
///
/// Config only ever holds the reference. The value is read at apply time.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SecretRef(String);

impl SecretRef {
    /// The reference as written, such as `op://topnetio/daily-set/session-secret`.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for SecretRef {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let Some(rest) = s.strip_prefix("op://") else {
            // Never echo the value: it may be a secret pasted in by mistake.
            return Err(
                "expected a 1Password reference like `op://vault/item/field` (value not shown)"
                    .to_owned(),
            );
        };
        let parts: Vec<&str> = rest.split('/').collect();
        let well_formed =
            (3..=4).contains(&parts.len()) && parts.iter().all(|p| !p.trim().is_empty());
        if !well_formed {
            return Err(format!(
                "`{s}` should have the form `op://vault/item/field` or `op://vault/item/section/field`"
            ));
        }
        Ok(Self(s.to_owned()))
    }
}

impl fmt::Display for SecretRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::SecretRef;

    #[test]
    fn accepts_three_and_four_segments() {
        assert!("op://vault/item/field".parse::<SecretRef>().is_ok());
        assert!("op://vault/item/section/field".parse::<SecretRef>().is_ok());
    }

    #[test]
    fn rejects_malformed_references() {
        assert!("op://vault/item".parse::<SecretRef>().is_err());
        assert!("op://vault//field".parse::<SecretRef>().is_err());
        assert!("op://a/b/c/d/e".parse::<SecretRef>().is_err());
    }

    #[test]
    fn never_echoes_a_literal_value() {
        let err = "hunter2".parse::<SecretRef>().unwrap_err();
        assert!(!err.contains("hunter2"), "{err}");
    }
}
