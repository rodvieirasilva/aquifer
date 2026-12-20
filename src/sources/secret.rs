//! A secret value that refuses to print itself.

use zeroize::Zeroize;

#[derive(Clone)]
pub struct SecretValue {
    value: String,
    pub sensitive: bool,
    pub version: Option<String>,
}

impl SecretValue {
    pub fn new(value: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            sensitive: true,
            version: None,
        }
    }

    pub fn with_version(mut self, version: impl Into<String>) -> Self {
        self.version = Some(version.into());
        self
    }

    pub fn expose(&self) -> &str {
        &self.value
    }

    /// Move the plaintext out; the wrapper is left empty and zeroized on drop.
    pub fn into_exposed(mut self) -> String {
        std::mem::take(&mut self.value)
    }
}

impl std::fmt::Debug for SecretValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SecretValue([REDACTED])")
    }
}

impl Drop for SecretValue {
    fn drop(&mut self) {
        self.value.zeroize();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_never_leaks() {
        let secret = SecretValue::new("hunter2");
        assert_eq!(format!("{secret:?}"), "SecretValue([REDACTED])");
        assert_eq!(secret.expose(), "hunter2");
    }

    #[test]
    fn into_exposed_moves_the_value() {
        let secret = SecretValue::new("hunter2");
        assert_eq!(secret.into_exposed(), "hunter2");
    }
}
