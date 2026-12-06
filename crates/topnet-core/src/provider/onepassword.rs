//! The built-in `1password` secrets provider: references are `op://` URLs.
//!
//! This is the validation side. Resolving values through the `op` CLI is
//! `topnet_secrets::onepassword`.

use super::SecretsProvider;
use crate::secret_ref::SecretRef;

/// 1Password, through the `op` CLI. References are written
/// `op://vault/item/field` or `op://vault/item/section/field`.
#[derive(Debug, Clone, Copy, Default)]
pub struct OnePassword;

impl SecretsProvider for OnePassword {
    fn name(&self) -> &str {
        "1password"
    }

    fn label(&self) -> &str {
        "1Password"
    }

    fn scheme(&self) -> &str {
        "op"
    }

    fn example(&self) -> &str {
        "op://vault/item/field"
    }

    fn check_ref(&self, reference: &SecretRef) -> Result<(), String> {
        let parts: Vec<&str> = reference.path().split('/').collect();
        let well_formed =
            (3..=4).contains(&parts.len()) && parts.iter().all(|p| !p.trim().is_empty());
        if well_formed {
            Ok(())
        } else {
            Err(format!(
                "`{reference}` should have the form `op://vault/item/field` or `op://vault/item/section/field`"
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::OnePassword;
    use crate::provider::SecretsProvider;

    fn check(s: &str) -> Result<(), String> {
        OnePassword.check_ref(&s.parse().unwrap())
    }

    #[test]
    fn accepts_three_and_four_segments() {
        assert!(check("op://vault/item/field").is_ok());
        assert!(check("op://vault/item/section/field").is_ok());
    }

    #[test]
    fn rejects_malformed_references() {
        assert!(check("op://vault/item").is_err());
        assert!(check("op://vault//field").is_err());
        assert!(check("op://a/b/c/d/e").is_err());
    }
}
