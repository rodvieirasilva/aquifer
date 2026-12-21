//! Pure policy evaluation plus a store-backed convenience wrapper.

use std::collections::BTreeMap;
use std::net::IpAddr;

use chrono::{DateTime, Timelike, Utc};
use ipnet::IpNet;
use serde::Serialize;
use serde_json::Value;

use crate::domain::manifest::{Condition, GrantSpec, PolicySpec};
use crate::error::AppResult;
use crate::store::Store;

#[derive(Debug, Clone, Default)]
pub struct Principal {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub namespace: String,
    pub roles: Vec<String>,
    pub attributes: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Default)]
pub struct ResourceRef {
    pub path: String,
    pub namespace: String,
    pub source: Option<String>,
    pub sensitive: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Context {
    pub source_ip: Option<IpAddr>,
    pub time: Option<DateTime<Utc>>,
    pub mfa: bool,
    pub via: Option<String>,
    /// Delivery protocol (`http`, `sse`, `websocket`, `mcp-http`, ...).
    pub protocol: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AccessRequest {
    pub principal: Principal,
    pub action: String,
    pub resource: ResourceRef,
    pub context: Context,
}

#[derive(Debug, Clone, Serialize)]
pub struct Decision {
    pub allowed: bool,
    pub reason: String,
    pub matched: Vec<String>,
    pub obligations: Vec<String>,
}

impl Decision {}

/// Evaluate grants and policies. Explicit deny wins, then permit, else deny.
pub fn evaluate(
    req: &AccessRequest,
    grants: &[(String, GrantSpec)],
    policies: &[(String, PolicySpec)],
) -> Decision {
    if req.principal.roles.iter().any(|r| r == "admin") {
        return Decision {
            allowed: true,
            reason: "admin role".into(),
            matched: vec!["role:admin".into()],
            obligations: vec!["audit".into()],
        };
    }

    let mut matched = Vec::new();
    let mut permitted = false;
    let mut denied: Option<String> = None;

    for (name, grant) in grants {
        if grant_matches(grant, req) {
            matched.push(format!("grant:{name}"));
            permitted = true;
        }
    }

    for (name, policy) in policies {
        if !policy.enabled || !policy_matches(policy, req) {
            continue;
        }
        matched.push(format!("policy:{name}"));
        match policy.effect.as_str() {
            "deny" => denied = Some(format!("denied by policy {name}")),
            "permit" => permitted = true,
            _ => {}
        }
    }

    if let Some(reason) = denied {
        return Decision {
            allowed: false,
            reason,
            matched,
            obligations: Vec::new(),
        };
    }
    if permitted {
        return Decision {
            allowed: true,
            reason: "permitted".into(),
            matched,
            obligations: Vec::new(),
        };
    }
    Decision {
        allowed: false,
        reason: "default deny".into(),
        matched,
        obligations: Vec::new(),
    }
}

/// Load grants and policies for the resource namespace, then evaluate.
pub fn authorize(store: &Store, req: &AccessRequest) -> AppResult<Decision> {
    let namespace = &req.resource.namespace;
    let grants = store
        .resource_list("Grant", Some(namespace))?
        .into_iter()
        .filter_map(|r| {
            serde_json::from_value::<GrantSpec>(r.spec)
                .ok()
                .map(|s| (r.name, s))
        })
        .collect::<Vec<_>>();
    let policies = store
        .resource_list("Policy", Some(namespace))?
        .into_iter()
        .filter_map(|r| {
            serde_json::from_value::<PolicySpec>(r.spec)
                .ok()
                .map(|s| (r.name, s))
        })
        .collect::<Vec<_>>();
    Ok(evaluate(req, &grants, &policies))
}

fn grant_matches(grant: &GrantSpec, req: &AccessRequest) -> bool {
    let by_consumer = grant
        .consumer
        .as_deref()
        .map(|c| c == req.principal.name)
        .unwrap_or(false);
    let by_role = grant
        .role
        .as_deref()
        .map(|r| req.principal.roles.iter().any(|role| role == r))
        .unwrap_or(false);
    if !(by_consumer || by_role) {
        return false;
    }
    let action_ok = grant.actions.iter().any(|a| a == &req.action || a == "*");
    action_ok && path_allows(&grant.resource, &req.resource.path)
}

fn policy_matches(policy: &PolicySpec, req: &AccessRequest) -> bool {
    let selector = &policy.principal;
    let consumer_ok = selector.consumers.is_empty()
        || selector.consumers.iter().any(|c| c == &req.principal.name);
    let kind_ok =
        selector.kinds.is_empty() || selector.kinds.iter().any(|k| k == &req.principal.kind);
    let role_ok = selector.roles.is_empty()
        || selector
            .roles
            .iter()
            .any(|r| req.principal.roles.contains(r));
    if !(consumer_ok && kind_ok && role_ok) {
        return false;
    }
    let action_ok =
        policy.action.is_empty() || policy.action.iter().any(|a| a == &req.action || a == "*");
    if !action_ok || !path_allows(&policy.resource.path, &req.resource.path) {
        return false;
    }
    policy.conditions.iter().all(|c| condition_matches(c, req))
}

/// Prefix-aware path matching: `apps/billing` and `apps/billing/*` both cover
/// `apps/billing/db`, but not `apps/billing-other`.
pub fn path_allows(pattern: &str, path: &str) -> bool {
    let pattern = pattern.trim();
    if pattern.is_empty() || pattern == "*" {
        return true;
    }
    let base = pattern
        .strip_suffix('*')
        .unwrap_or(pattern)
        .trim_end_matches('/');
    path == base || path.starts_with(&format!("{base}/"))
}

fn condition_matches(condition: &Condition, req: &AccessRequest) -> bool {
    match condition {
        Condition::SourceIpCidr { cidrs } => req
            .context
            .source_ip
            .map(|ip| {
                cidrs.iter().any(|c| {
                    c.parse::<IpNet>()
                        .map(|net| net.contains(&ip))
                        .unwrap_or(false)
                })
            })
            .unwrap_or(false),
        Condition::TimeWindow {
            start,
            end,
            offset_minutes,
        } => in_time_window(
            start,
            end,
            *offset_minutes,
            req.context.time.unwrap_or_else(Utc::now),
        ),
        Condition::ConsumerKind { kinds } => kinds.iter().any(|k| k == &req.principal.kind),
        Condition::AttributeEquals { key, value } => {
            req.principal.attributes.get(key) == Some(value)
        }
        Condition::Source { sources } => req
            .resource
            .source
            .as_ref()
            .map(|s| sources.contains(s))
            .unwrap_or(false),
        Condition::Protocol { protocols } => {
            protocols.is_empty()
                || req
                    .context
                    .protocol
                    .as_ref()
                    .map(|p| protocols.contains(p))
                    .unwrap_or(false)
        }
        Condition::Sensitive { value } => req.resource.sensitive == *value,
    }
}

fn in_time_window(start: &str, end: &str, offset_minutes: i32, now: DateTime<Utc>) -> bool {
    let Some(start) = parse_hhmm(start) else {
        return false;
    };
    let Some(end) = parse_hhmm(end) else {
        return false;
    };
    let shifted = now + chrono::Duration::minutes(offset_minutes as i64);
    let current = shifted.hour() * 60 + shifted.minute();
    if start <= end {
        current >= start && current < end
    } else {
        current >= start || current < end
    }
}

fn parse_hhmm(raw: &str) -> Option<u32> {
    let (h, m) = raw.split_once(':')?;
    let h: u32 = h.trim().parse().ok()?;
    let m: u32 = m.trim().parse().ok()?;
    (h < 24 && m < 60).then_some(h * 60 + m)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> AccessRequest {
        AccessRequest {
            principal: Principal {
                id: "default/Consumer/alice".into(),
                name: "alice".into(),
                kind: "human".into(),
                namespace: "default".into(),
                roles: vec!["reader".into()],
                attributes: BTreeMap::from([("team".into(), Value::String("billing".into()))]),
            },
            action: "read".into(),
            resource: ResourceRef {
                path: "apps/billing/db/password".into(),
                namespace: "default".into(),
                source: Some("vaultwarden".into()),
                sensitive: true,
            },
            context: Context {
                source_ip: Some("10.1.2.3".parse().unwrap()),
                time: Some(Utc::now()),
                ..Default::default()
            },
        }
    }

    fn grant(resource: &str, actions: &[&str]) -> GrantSpec {
        GrantSpec {
            consumer: Some("alice".into()),
            role: None,
            resource: resource.into(),
            actions: actions.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn path_matching_is_boundary_aware() {
        assert!(path_allows("apps/billing", "apps/billing/db"));
        assert!(path_allows("apps/billing/*", "apps/billing/db"));
        assert!(!path_allows("apps/billing", "apps/billing-other/db"));
        assert!(path_allows("*", "anything"));
        assert!(path_allows("apps/billing", "apps/billing"));
    }

    #[test]
    fn grant_allows_and_default_denies() {
        let req = request();
        let d = evaluate(
            &req,
            &[("g1".into(), grant("apps/billing", &["read"]))],
            &[],
        );
        assert!(d.allowed);
        let d = evaluate(&req, &[("g1".into(), grant("apps", &["write"]))], &[]);
        assert!(!d.allowed);
        assert_eq!(d.reason, "default deny");
    }

    #[test]
    fn deny_policy_overrides_grant() {
        let req = request();
        let deny = PolicySpec {
            effect: "deny".into(),
            principal: Default::default(),
            action: vec!["read".into()],
            resource: Default::default(),
            conditions: vec![Condition::SourceIpCidr {
                cidrs: vec!["10.0.0.0/8".into()],
            }],
            enabled: true,
        };
        let d = evaluate(
            &req,
            &[("g1".into(), grant("apps/billing", &["read"]))],
            &[("no-corp".into(), deny)],
        );
        assert!(!d.allowed);
        assert!(d.reason.contains("no-corp"));
    }

    #[test]
    fn conditions_evaluate() {
        let req = request();
        let permit = |condition: Condition| PolicySpec {
            effect: "permit".into(),
            principal: Default::default(),
            action: vec!["read".into()],
            resource: Default::default(),
            conditions: vec![condition],
            enabled: true,
        };
        let ok = evaluate(
            &req,
            &[],
            &[(
                "p".into(),
                permit(Condition::AttributeEquals {
                    key: "team".into(),
                    value: Value::String("billing".into()),
                }),
            )],
        );
        assert!(ok.allowed);
        let wrong_ip = evaluate(
            &req,
            &[],
            &[(
                "p".into(),
                permit(Condition::SourceIpCidr {
                    cidrs: vec!["192.168.0.0/16".into()],
                }),
            )],
        );
        assert!(!wrong_ip.allowed);
    }

    #[test]
    fn protocol_condition_is_typed_and_fails_closed() {
        let condition: Condition =
            serde_json::from_value(serde_json::json!({"type": "protocol", "protocols": ["sse"]}))
                .unwrap();
        assert!(matches!(condition, Condition::Protocol { .. }));

        let mut req = request();
        req.context.protocol = Some("websocket".into());
        let permit = |protocols: &[&str]| PolicySpec {
            effect: "permit".into(),
            action: vec!["read".into()],
            conditions: vec![Condition::Protocol {
                protocols: protocols.iter().map(|p| p.to_string()).collect(),
            }],
            enabled: true,
            ..Default::default()
        };
        assert!(evaluate(&req, &[], &[("p".into(), permit(&["websocket"]))]).allowed);
        assert!(!evaluate(&req, &[], &[("p".into(), permit(&["sse"]))]).allowed);
        // An empty list places no restriction.
        assert!(evaluate(&req, &[], &[("p".into(), permit(&[]))]).allowed);

        req.context.protocol = None;
        assert!(!evaluate(&req, &[], &[("p".into(), permit(&["websocket"]))]).allowed);
        assert!(evaluate(&req, &[], &[("p".into(), permit(&[]))]).allowed);
    }

    #[test]
    fn time_windows_handle_wraparound() {
        let at =
            |h: u32, m: u32| chrono::TimeZone::with_ymd_and_hms(&Utc, 2026, 1, 1, h, m, 0).unwrap();
        assert!(in_time_window("08:00", "20:00", 0, at(10, 0)));
        assert!(!in_time_window("08:00", "20:00", 0, at(21, 0)));
        assert!(in_time_window("22:00", "06:00", 0, at(23, 0)));
        assert!(in_time_window("22:00", "06:00", 0, at(2, 0)));
        assert!(!in_time_window("22:00", "06:00", 0, at(12, 0)));
    }

    #[test]
    fn prefix_matching_never_escapes_its_boundary() {
        for index in 0..50 {
            let prefix = format!("a/b{index}");
            assert!(path_allows(&prefix, &format!("{prefix}/x")));
            assert!(path_allows(&prefix, &prefix));
            assert!(!path_allows(&prefix, &format!("{prefix}x/y")));
            assert!(!path_allows(&prefix, "a"));
        }
    }
}
