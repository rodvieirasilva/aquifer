//! TLS policy and destination address checks for outbound clients.
//!
//! Secure by default (`verify = true`), with explicit homelab escape hatches:
//! a private CA bundle, or disabling verification for self-signed hosts.

use std::net::IpAddr;

use ipnet::IpNet;

use crate::config::TlsConfig;
use crate::domain::manifest::TlsSpec;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectiveTls {
    pub verify: bool,
    pub ca_file: Option<String>,
}

/// Merge `[tls]` defaults with a resource's `tls:` block.
pub fn effective(global: &TlsConfig, spec: Option<&TlsSpec>) -> EffectiveTls {
    let mut out = EffectiveTls {
        verify: global.verify,
        ca_file: (!global.ca_file.is_empty()).then(|| global.ca_file.clone()),
    };
    if let Some(spec) = spec {
        if let Some(verify) = spec.verify {
            out.verify = verify;
        }
        if let Some(file) = &spec.ca_file {
            out.ca_file = Some(file.clone());
        }
    }
    out
}

/// Build a `reqwest` client with the merged TLS policy applied.
pub fn client_builder(tls: &EffectiveTls) -> anyhow::Result<reqwest::ClientBuilder> {
    let mut builder = reqwest::Client::builder();
    if !tls.verify {
        builder = builder.danger_accept_invalid_certs(true);
    }
    if let Some(file) = &tls.ca_file {
        let pem =
            std::fs::read(file).map_err(|err| anyhow::anyhow!("read CA bundle {file}: {err}"))?;
        let certificate = reqwest::Certificate::from_pem(&pem)?;
        builder = builder.add_root_certificate(certificate);
    }
    Ok(builder)
}

/// Is `ip` inside any of `cidrs`? An empty list allows everything.
pub fn ip_allowed(ip: IpAddr, cidrs: &[String]) -> bool {
    if cidrs.is_empty() {
        return true;
    }
    cidrs
        .iter()
        .filter_map(|cidr| cidr.parse::<IpNet>().ok())
        .any(|net| net.contains(&ip))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resource_overrides_global_tls() {
        let global = TlsConfig {
            verify: true,
            ca_file: "/etc/ca.pem".into(),
        };
        assert_eq!(
            effective(&global, None),
            EffectiveTls {
                verify: true,
                ca_file: Some("/etc/ca.pem".into())
            }
        );
        let spec = TlsSpec {
            verify: Some(false),
            ca_file: None,
        };
        assert_eq!(
            effective(&global, Some(&spec)),
            EffectiveTls {
                verify: false,
                ca_file: Some("/etc/ca.pem".into())
            }
        );
        let empty = TlsConfig {
            verify: true,
            ca_file: String::new(),
        };
        assert_eq!(effective(&empty, None).ca_file, None);
    }

    #[test]
    fn cidrs_are_enforced() {
        let allowed = vec!["10.0.0.0/8".to_string(), "fd00::/8".to_string()];
        assert!(ip_allowed("10.1.2.3".parse().unwrap(), &allowed));
        assert!(ip_allowed("fd00::1".parse().unwrap(), &allowed));
        assert!(!ip_allowed("127.0.0.1".parse().unwrap(), &allowed));
        // Empty means "no restriction" (homelab default).
        assert!(ip_allowed("127.0.0.1".parse().unwrap(), &[]));
        // Garbage entries are ignored, never treated as allow-all.
        assert!(!ip_allowed(
            "127.0.0.1".parse().unwrap(),
            &["not-a-cidr".to_string()]
        ));
    }

    #[test]
    fn insecure_clients_build() {
        let tls = EffectiveTls {
            verify: false,
            ca_file: None,
        };
        assert!(client_builder(&tls).is_ok());
    }
}
