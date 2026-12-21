//! Policy checks and flag evaluation endpoints.

use std::collections::BTreeMap;
use std::net::SocketAddr;

use axum::extract::{ConnectInfo, State};
use axum::{Extension, Json};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::auth::AuthContext;
use crate::domain::manifest::FlagSpec;
use crate::error::{AppError, AppResult};
use crate::flags::{EvalContext, evaluate as evaluate_flag};
use crate::policy::{AccessRequest, Context, ResourceRef, authorize};
use crate::server::auth::principal_from_auth;
use crate::server::routes::audit;
use crate::server::routes::data::principal_for_request;
use crate::server::state::AppState;

#[derive(Debug, Clone, Deserialize)]
pub struct CheckRequest {
    pub consumer: Option<String>,
    pub namespace: Option<String>,
    pub action: String,
    pub path: String,
    pub source: Option<String>,
    #[serde(default)]
    pub sensitive: bool,
    pub ip: Option<String>,
    #[serde(default)]
    pub mfa: bool,
    /// Delivery protocol for `protocol` policy conditions; defaults to `http`.
    pub protocol: Option<String>,
}

impl CheckRequest {
    fn protocol(&self) -> String {
        self.protocol.clone().unwrap_or_else(|| "http".into())
    }
}

pub async fn policy_check(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(body): Json<CheckRequest>,
) -> AppResult<Json<Value>> {
    let principal = principal_for_request(
        &state,
        &auth,
        body.consumer.as_deref(),
        body.namespace.as_deref(),
    )?;
    let ip = body
        .ip
        .as_deref()
        .and_then(|ip| ip.parse().ok())
        .unwrap_or_else(|| addr.ip());
    let decision = authorize(
        &state.store,
        &AccessRequest {
            principal: principal.clone(),
            action: body.action.clone(),
            resource: ResourceRef {
                path: body.path.clone(),
                namespace: principal.namespace.clone(),
                source: body.source.clone(),
                sensitive: body.sensitive,
            },
            context: Context {
                source_ip: Some(ip),
                time: Some(chrono::Utc::now()),
                mfa: body.mfa,
                protocol: Some(body.protocol()),
                ..Default::default()
            },
        },
    )?;
    audit(
        &state,
        &auth,
        "policy.check",
        Some(&body.path),
        if decision.allowed { "allow" } else { "deny" },
        Some(&decision.reason),
        body.source.as_deref(),
        json!({"action": body.action, "consumer": principal.name, "matched": decision.matched}),
    )?;
    Ok(Json(
        json!({"decision": decision, "consumer": principal.name}),
    ))
}

#[derive(Debug, Deserialize)]
pub struct TestRequest {
    pub cases: Vec<TestCase>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TestCase {
    pub name: String,
    #[serde(flatten)]
    pub request: CheckRequest,
    pub expect: bool,
}

pub async fn policy_test(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<TestRequest>,
) -> AppResult<Json<Value>> {
    let mut results = Vec::new();
    let mut passed = 0;
    for case in &body.cases {
        let principal = principal_for_request(
            &state,
            &auth,
            case.request.consumer.as_deref(),
            case.request.namespace.as_deref(),
        )?;
        let decision = authorize(
            &state.store,
            &AccessRequest {
                principal: principal.clone(),
                action: case.request.action.clone(),
                resource: ResourceRef {
                    path: case.request.path.clone(),
                    namespace: principal.namespace.clone(),
                    source: case.request.source.clone(),
                    sensitive: case.request.sensitive,
                },
                context: Context {
                    source_ip: case.request.ip.as_deref().and_then(|ip| ip.parse().ok()),
                    time: Some(chrono::Utc::now()),
                    mfa: case.request.mfa,
                    protocol: Some(case.request.protocol()),
                    ..Default::default()
                },
            },
        )?;
        let ok = decision.allowed == case.expect;
        if ok {
            passed += 1;
        }
        results.push(json!({
            "name": case.name,
            "expected": case.expect,
            "actual": decision.allowed,
            "ok": ok,
            "reason": decision.reason,
        }));
    }
    Ok(Json(json!({
        "passed": passed,
        "failed": results.len() - passed,
        "results": results,
    })))
}

#[derive(Debug, Deserialize)]
pub struct FlagEvalRequest {
    pub flag: Option<String>,
    pub namespace: Option<String>,
    #[serde(default)]
    pub context: FlagContext,
}

#[derive(Debug, Default, Deserialize)]
pub struct FlagContext {
    pub consumer: Option<String>,
    pub kind: Option<String>,
    #[serde(default)]
    pub attributes: BTreeMap<String, Value>,
}

pub async fn flag_evaluate(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(body): Json<FlagEvalRequest>,
) -> AppResult<Json<Value>> {
    let namespace = body.namespace.unwrap_or_else(|| auth.namespace.clone());
    let context = EvalContext {
        consumer: body
            .context
            .consumer
            .unwrap_or_else(|| auth.consumer.clone()),
        kind: body.context.kind.unwrap_or_else(|| auth.kind.clone()),
        namespace: namespace.clone(),
        attributes: body.context.attributes,
    };
    let flags = match body.flag {
        Some(name) => vec![
            state
                .store
                .resource_get("Flag", &namespace, &name)?
                .ok_or_else(|| AppError::NotFound(format!("flag {namespace}/{name}")))?,
        ],
        None => state.store.resource_list("Flag", Some(&namespace))?,
    };
    let mut evaluations = Vec::new();
    for flag in flags {
        let spec: FlagSpec = serde_json::from_value(flag.spec.clone()).unwrap_or_default();
        evaluations.push(evaluate_flag(&flag.name, &spec, &context));
    }
    let _ = principal_from_auth(&auth);
    Ok(Json(json!({"evaluations": evaluations})))
}
