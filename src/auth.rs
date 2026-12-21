//! Token generation, hashing and the authenticated caller context.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rand::Rng;
use sha2::{Digest, Sha256};

use crate::error::AppResult;
use crate::store::{Credential, NewCredential, Store};

const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";

pub struct TokenSecret {
    pub token: String,
    pub prefix: String,
    pub last4: String,
    pub hash: String,
}

/// Generate `aq_<prefix>_<32 random bytes>`. Only the hash is stored.
pub fn generate_token() -> TokenSecret {
    let mut rng = rand::thread_rng();
    let prefix: String = (0..8)
        .map(|_| ALPHABET[rng.gen_range(0..ALPHABET.len())] as char)
        .collect();
    let mut bytes = [0u8; 32];
    rng.fill(&mut bytes);
    let token = format!("aq_{prefix}_{}", URL_SAFE_NO_PAD.encode(bytes));
    let last4 = token[token.len() - 4..].to_string();
    let hash = hash_token(&token);
    TokenSecret {
        token,
        prefix,
        last4,
        hash,
    }
}

/// Tokens are high-entropy, so a single SHA-256 is sufficient for lookup.
pub fn hash_token(token: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(token.as_bytes()))
}

pub fn token_prefix(token: &str) -> Option<&str> {
    token.strip_prefix("aq_")?.split('_').next()
}

pub struct IssuedToken {
    pub token: String,
    pub credential: Credential,
}

/// Create a credential and return the plaintext token exactly once.
pub fn issue_token(
    store: &Store,
    consumer: &str,
    namespace: &str,
    kind: &str,
    scopes: &[String],
    ttl: Option<std::time::Duration>,
) -> AppResult<IssuedToken> {
    let secret = generate_token();
    let expires_at = ttl.map(|ttl| {
        let delta = chrono::Duration::from_std(ttl).unwrap_or_else(|_| chrono::Duration::zero());
        (chrono::Utc::now() + delta).to_rfc3339()
    });
    let credential = store.credential_create(NewCredential {
        consumer,
        namespace,
        kind,
        prefix: &secret.prefix,
        hash: &secret.hash,
        last4: &secret.last4,
        scopes,
        expires_at: expires_at.as_deref(),
    })?;
    Ok(IssuedToken {
        token: secret.token,
        credential,
    })
}

#[derive(Debug, Clone)]
pub struct AuthContext {
    pub consumer: String,
    pub kind: String,
    pub namespace: String,
    pub roles: Vec<String>,
    pub attributes: std::collections::BTreeMap<String, serde_json::Value>,
    pub scopes: Vec<String>,
    pub credential_id: String,
    /// Protocols the consumer may use; empty inherits `[protocols]`.
    pub protocols: Vec<String>,
}

impl AuthContext {
    pub fn is_admin(&self) -> bool {
        self.scopes.iter().any(|s| s == "admin") || self.roles.iter().any(|r| r == "admin")
    }

    pub fn is_peer(&self) -> bool {
        self.kind == "peer" || self.scopes.iter().any(|s| s.starts_with("peer:"))
    }

    pub fn peer_name(&self) -> Option<&str> {
        self.scopes.iter().find_map(|s| s.strip_prefix("peer:"))
    }

    pub fn can_manage(&self) -> bool {
        self.is_admin() || self.scopes.iter().any(|s| s == "write")
    }

    pub fn synthetic_admin() -> Self {
        Self {
            consumer: "local/admin".into(),
            kind: "human".into(),
            namespace: "default".into(),
            roles: vec!["admin".into()],
            attributes: Default::default(),
            scopes: vec!["admin".into(), "read".into(), "write".into()],
            credential_id: "local".into(),
            protocols: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_unique_and_parseable() {
        let a = generate_token();
        let b = generate_token();
        assert_ne!(a.token, b.token);
        assert_eq!(token_prefix(&a.token), Some(a.prefix.as_str()));
        assert_eq!(a.hash, hash_token(&a.token));
        assert_eq!(a.token.len() - 4, a.token.len() - 4);
        assert!(a.token.ends_with(&a.last4));
        assert_ne!(hash_token("one"), hash_token("two"));
    }

    #[test]
    fn admin_detection() {
        assert!(AuthContext::synthetic_admin().is_admin());
        let mut ctx = AuthContext::synthetic_admin();
        ctx.scopes.clear();
        ctx.roles.clear();
        assert!(!ctx.is_admin());
    }
}
