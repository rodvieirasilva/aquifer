//! Outbound webhooks: notify services when their config changes.
//!
//! Webhook resources are read per event, so adding or editing one takes effect
//! immediately. Payloads contain event metadata only, never secret values.

use std::time::Duration;

use hmac::{Hmac, Mac};
use serde_json::json;
use sha2::Sha256;

use crate::domain::manifest::WebhookSpec;
use crate::server::events::Event;
use crate::server::state::AppState;

type HmacSha256 = Hmac<Sha256>;

/// Consume the event bus and fan events out to matching webhooks.
pub async fn run(state: AppState) {
    let mut receiver = state.events.subscribe();
    loop {
        match receiver.recv().await {
            Ok(event) => deliver(&state, &event).await,
            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
            Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
        }
    }
}

/// Spawn one delivery per matching, enabled webhook.
pub async fn deliver(state: &AppState, event: &Event) {
    let webhooks = match state.store.resource_list("Webhook", None) {
        Ok(webhooks) => webhooks,
        Err(err) => {
            tracing::warn!(error = %err, "cannot list webhooks");
            return;
        }
    };
    for resource in webhooks {
        let spec: WebhookSpec = match serde_json::from_value(resource.spec.clone()) {
            Ok(spec) => spec,
            Err(err) => {
                tracing::warn!(webhook = %resource.name, error = %err, "invalid webhook spec");
                continue;
            }
        };
        if !spec.enabled || !matches(&spec, event) {
            continue;
        }
        let state = state.clone();
        let event = event.clone();
        let name = resource.name.clone();
        tokio::spawn(async move {
            if let Err(err) = deliver_one(&state, &name, &spec, &event).await {
                tracing::warn!(webhook = %name, error = %err, "webhook delivery failed");
            }
        });
    }
}

/// Event kind (exact or `prefix*`) and path prefix filtering.
pub fn matches(spec: &WebhookSpec, event: &Event) -> bool {
    let kind_ok = spec.events.is_empty()
        || spec.events.iter().any(|pattern| {
            pattern == "*"
                || pattern == &event.kind
                || pattern
                    .strip_suffix('*')
                    .map(|prefix| event.kind.starts_with(prefix))
                    .unwrap_or(false)
        });
    if !kind_ok {
        return false;
    }
    match (&spec.prefix, &event.path) {
        (Some(prefix), Some(path)) => crate::policy::path_allows(prefix, path),
        _ => true,
    }
}

/// Deliver once with bounded retries. Returns an error after the last attempt.
pub async fn deliver_one(
    state: &AppState,
    name: &str,
    spec: &WebhookSpec,
    event: &Event,
) -> anyhow::Result<()> {
    let secret = spec
        .credential_ref
        .as_deref()
        .map(crate::sources::resolve_credential)
        .transpose()?;
    let delivery_id = uuid::Uuid::new_v4().to_string();
    let instance_id = state.store.setting_get("instance_id")?.unwrap_or_default();
    let context = template_context(name, &delivery_id, &instance_id, event);
    let payload_value = match spec
        .payload_template
        .as_deref()
        .filter(|t| !t.trim().is_empty())
    {
        Some(template) => {
            let rendered = render(template, &context);
            serde_json::from_str::<serde_json::Value>(&rendered).map_err(|err| {
                anyhow::anyhow!("payload_template is not valid JSON after rendering: {err}")
            })?
        }
        None => json!({
            "version": "1",
            "delivery_id": delivery_id,
            "instance_id": instance_id,
            "webhook": name,
            "event": event,
        }),
    };
    let payload = serde_json::to_vec(&payload_value)?;
    let signature = secret.as_deref().map(|secret| sign(secret, &payload));

    let client =
        crate::tls::client_builder(&crate::tls::effective(&state.config.tls, spec.tls.as_ref()))?
            .timeout(
                spec.timeout
                    .as_deref()
                    .and_then(crate::config::parse_duration)
                    .unwrap_or_else(|| state.config.webhook_timeout()),
            );
    let parsed = reqwest::Url::parse(&spec.url)?;
    let host = parsed
        .host_str()
        .ok_or_else(|| anyhow::anyhow!("webhook url has no host"))?
        .to_string();
    let port = parsed.port_or_known_default().unwrap_or(443);
    let cidrs = if spec.allowed_cidrs.is_empty() {
        state.config.webhooks.allowed_cidrs.clone()
    } else {
        spec.allowed_cidrs.clone()
    };
    let addresses: Vec<std::net::SocketAddr> = tokio::net::lookup_host((host.as_str(), port))
        .await
        .map_err(|err| anyhow::anyhow!("resolve {host}: {err}"))?
        .collect();
    let pinned = addresses
        .iter()
        .copied()
        .find(|address| crate::tls::ip_allowed(address.ip(), &cidrs))
        .ok_or_else(|| anyhow::anyhow!("{host} is not in the allowed CIDRs"))?;
    let client = client.resolve(&host, pinned).build()?;
    let attempts = spec.retries.unwrap_or(state.config.webhooks.retries).max(1);
    let mut last_error = None;
    for attempt in 0..attempts {
        let mut request = client
            .post(&spec.url)
            .header("content-type", "application/json")
            .header("x-aquifer-event", &event.kind)
            .header("x-aquifer-delivery", &delivery_id)
            .body(payload.clone());
        if let Some(signature) = &signature {
            request = request.header("x-aquifer-signature", format!("sha256={signature}"));
        }
        for (key, value) in &spec.headers {
            if !crate::domain::manifest::reserved_header(key) {
                request = request.header(key, render(value, &context));
            }
        }
        match request.send().await {
            Ok(response) if response.status().is_success() => return Ok(()),
            Ok(response) => last_error = Some(anyhow::anyhow!("HTTP {}", response.status())),
            Err(err) => last_error = Some(err.into()),
        }
        tokio::time::sleep(Duration::from_millis(100 * 2u64.pow(attempt))).await;
    }
    Err(last_error.unwrap_or_else(|| anyhow::anyhow!("delivery failed")))
}

/// HMAC-SHA256 of the exact request body, hex encoded.
pub fn sign(secret: &str, payload: &[u8]) -> String {
    let mut mac =
        HmacSha256::new_from_slice(secret.as_bytes()).expect("HMAC accepts any key length");
    mac.update(payload);
    mac.finalize()
        .into_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Values available to `{{...}}` in header values and payload templates.
pub fn template_context(
    webhook: &str,
    delivery_id: &str,
    instance_id: &str,
    event: &Event,
) -> std::collections::BTreeMap<String, String> {
    [
        ("webhook", webhook.to_string()),
        ("delivery_id", delivery_id.to_string()),
        ("instance_id", instance_id.to_string()),
        ("event.id", event.id.to_string()),
        ("event.kind", event.kind.clone()),
        ("event.namespace", event.namespace.clone()),
        ("event.path", event.path.clone().unwrap_or_default()),
        ("event.source", event.source.clone().unwrap_or_default()),
        ("event.at", event.at.clone()),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_string(), value))
    .collect()
}

/// Replace `{{key}}` placeholders; unknown placeholders are left untouched.
pub fn render(template: &str, context: &std::collections::BTreeMap<String, String>) -> String {
    let mut out = template.to_string();
    for (key, value) in context {
        out = out.replace(&format!("{{{{{key}}}}}"), value);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderMap;
    use axum::routing::post;

    fn event(path: Option<&str>) -> Event {
        Event {
            id: 1,
            kind: "item.changed".into(),
            namespace: "default".into(),
            path: path.map(str::to_string),
            source: Some("env".into()),
            at: "2026-01-01T00:00:00Z".into(),
        }
    }

    #[test]
    fn templates_render_known_keys_only() {
        let context = template_context("hook", "d1", "i1", &event(Some("apps/x")));
        assert_eq!(
            render("{{event.kind}} {{event.path}} {{webhook}}", &context),
            "item.changed apps/x hook"
        );
        assert_eq!(render("{{unknown}}", &context), "{{unknown}}");
    }

    #[tokio::test]
    async fn webhook_cidrs_are_enforced() {
        let state = AppState::for_tests();
        let spec = WebhookSpec {
            url: "http://127.0.0.1:1/hook".into(),
            allowed_cidrs: vec!["10.0.0.0/8".into()],
            ..Default::default()
        };
        let err = deliver_one(&state, "hook", &spec, &event(None))
            .await
            .unwrap_err();
        assert!(err.to_string().contains("allowed CIDRs"), "{err}");
    }

    #[test]
    fn matching_honours_kinds_and_prefixes() {
        let wildcard = WebhookSpec {
            events: vec!["item.*".into()],
            ..Default::default()
        };
        assert!(matches(&wildcard, &event(Some("apps/x"))));
        assert!(!matches(
            &wildcard,
            &Event {
                kind: "flag.changed".into(),
                ..event(None)
            }
        ));

        let scoped = WebhookSpec {
            prefix: Some("apps/billing".into()),
            ..Default::default()
        };
        assert!(matches(&scoped, &event(Some("apps/billing/db"))));
        assert!(!matches(&scoped, &event(Some("apps/other"))));
        // A metadata-only event cannot be path-filtered.
        assert!(matches(&scoped, &event(None)));

        let all = WebhookSpec::default();
        assert!(matches(&all, &event(None)));
    }

    #[tokio::test]
    async fn delivers_a_signed_payload_for_matching_events() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let app = axum::Router::new().route(
            "/hook",
            post(move |headers: HeaderMap, body: String| {
                let tx = tx.clone();
                async move {
                    let _ = tx.send((headers, body));
                    "ok"
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        let dir = tempfile::tempdir().unwrap();
        let secret_file = dir.path().join("secret");
        std::fs::write(&secret_file, "s3cret\n").unwrap();
        let state = AppState::for_tests();
        state
            .store
            .resource_upsert(
                "Webhook",
                "default",
                "hook",
                &serde_json::json!({
                    "url": format!("http://{addr}/hook"),
                    "credential_ref": format!("file:{}", secret_file.display()),
                    "events": ["item.*"],
                    "prefix": "apps"
                }),
            )
            .unwrap();

        deliver(&state, &event(Some("apps/billing/db"))).await;
        let (headers, body) = tokio::time::timeout(Duration::from_secs(5), rx.recv())
            .await
            .expect("webhook within 5s")
            .expect("payload");
        assert!(body.contains("\"kind\":\"item.changed\""));
        assert_eq!(
            headers
                .get("x-aquifer-signature")
                .unwrap()
                .to_str()
                .unwrap(),
            format!("sha256={}", sign("s3cret", body.as_bytes()))
        );
        assert_eq!(headers.get("x-aquifer-event").unwrap(), "item.changed");

        // Custom payload and headers, rendered from event placeholders.
        let custom = WebhookSpec {
            url: format!("http://{addr}/hook"),
            headers: std::collections::BTreeMap::from([(
                "x-owner".to_string(),
                "team-{{event.source}}".to_string(),
            )]),
            payload_template: Some(
                r#"{"kind":"{{event.kind}}","path":"{{event.path}}","hook":"{{webhook}}"}"#
                    .to_string(),
            ),
            ..Default::default()
        };
        deliver_one(&state, "hook", &custom, &event(Some("apps/billing/db")))
            .await
            .unwrap();
        let (headers, body) = tokio::time::timeout(Duration::from_secs(5), rx.recv())
            .await
            .expect("second webhook")
            .expect("payload");
        assert_eq!(headers.get("x-owner").unwrap(), "team-env");
        let body: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(
            body,
            serde_json::json!({"kind": "item.changed", "path": "apps/billing/db", "hook": "hook"})
        );

        // A non-matching path is not delivered.
        deliver(&state, &event(Some("other/x"))).await;
        assert!(
            tokio::time::timeout(Duration::from_millis(300), rx.recv())
                .await
                .is_err()
        );
    }
}
