//! Data-plane commands: read, run, events, flag, policy, source, federation.

use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr};

use anyhow::{Context as _, anyhow, bail};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio_stream::StreamExt;

use super::{
    CliContext, EventsArgs, FederationArgs, FederationCommand, FlagArgs, FlagCommand, PolicyArgs,
    PolicyCommand, ReadArgs, RunArgs, SourceArgs, SourceCommand,
};
use crate::auth::AuthContext;
use crate::domain::manifest::{FlagSpec, SourceSpec};
use crate::flags::{EvalContext, evaluate};
use crate::server::auth::{principal_for_consumer, principal_from_auth};
use crate::server::routes::data::{decide, join_path, read_entry};
use crate::server::state::AppState;
use crate::sources::build;

fn local_state(context: &CliContext) -> anyhow::Result<AppState> {
    let local = context.open_local()?;
    let mut config = local.config;
    config.auth.bootstrap_admin = false;
    let (state, _) = AppState::from_store(config, local.store)?;
    Ok(state)
}

pub async fn read(context: &CliContext, args: ReadArgs) -> anyhow::Result<()> {
    let state = local_state(context)?;
    let auth = AuthContext::synthetic_admin();
    let namespace = args.namespace.as_deref().unwrap_or("default");
    let principal = match &args.consumer {
        Some(consumer) => principal_for_consumer(&state.store, namespace, consumer)?,
        None => principal_from_auth(&auth),
    };
    let mut tags = BTreeMap::new();
    for pair in &args.tag {
        let (key, value) = pair
            .split_once('=')
            .ok_or_else(|| anyhow!("--tag must be key=value"))?;
        tags.insert(key.to_string(), value.to_string());
    }
    let entry = read_entry(
        &state,
        &auth,
        &principal,
        &args.path,
        IpAddr::V4(Ipv4Addr::LOCALHOST),
        args.reason.as_deref(),
        &tags,
        "cli",
    )
    .await;
    match entry.value {
        Some(value) if args.output == "json" => {
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "path": entry.path, "value": value, "source": entry.source,
                    "version": entry.version, "sensitive": entry.sensitive,
                }))?
            );
            Ok(())
        }
        Some(value) => {
            println!("{value}");
            Ok(())
        }
        None => bail!("{}: {}", entry.path, entry.reason),
    }
}

pub async fn run(context: &CliContext, args: RunArgs) -> anyhow::Result<()> {
    if args.command.is_empty() {
        bail!("usage: aquifer run --consumer NAME -- <command...>");
    }
    let state = local_state(context)?;
    let namespace = args.namespace.as_deref().unwrap_or("default");
    let principal = principal_for_consumer(&state.store, namespace, &args.consumer)?;
    let mut envs: BTreeMap<String, String> = BTreeMap::new();

    for source in state.store.resource_list("Source", Some(namespace))? {
        let spec: SourceSpec = serde_json::from_value(source.spec.clone()).unwrap_or_default();
        if !crate::protocols::allowed(&state.config.protocols.enabled, &spec.protocols, "cli") {
            continue;
        }
        let prefix = spec.prefix.unwrap_or_default();
        let adapter = match build(&source, &state.config.tls) {
            Ok(adapter) => adapter,
            Err(err) => {
                eprintln!("skip source {}: {err}", source.name);
                continue;
            }
        };
        if adapter.kind() == "aquifer" {
            continue;
        }
        let keys = match adapter.list("").await {
            Ok(keys) => keys,
            Err(err) => {
                eprintln!("skip source {}: {err}", source.name);
                continue;
            }
        };
        for key in keys {
            let path = join_path(&prefix, &key);
            let decision = decide(
                &state,
                &principal,
                &path,
                &source.name,
                true,
                "read",
                IpAddr::V4(Ipv4Addr::LOCALHOST),
                "cli",
            )?;
            if !decision.allowed {
                continue;
            }
            if let Ok(secret) = adapter.read(&key).await {
                envs.insert(
                    env_name(&path, args.prefix.as_deref()),
                    secret.expose().to_string(),
                );
            }
        }
    }

    eprintln!(
        "injecting {} variables for consumer {}",
        envs.len(),
        principal.name
    );
    let program = &args.command[0];
    let mut command = tokio::process::Command::new(program);
    command.args(&args.command[1..]);
    for (key, value) in &envs {
        command.env(key, value);
    }
    let status = command
        .status()
        .await
        .with_context(|| format!("run {program}"))?;
    std::process::exit(status.code().unwrap_or(1));
}

fn env_name(path: &str, prefix: Option<&str>) -> String {
    let path = prefix
        .and_then(|prefix| path.strip_prefix(prefix))
        .unwrap_or(path);
    path.trim_matches('/')
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect()
}

pub async fn events(args: EventsArgs) -> anyhow::Result<()> {
    let server = args
        .server
        .ok_or_else(|| anyhow!("--server or AQUIFER_SERVER is required"))?;
    let token = std::env::var("AQUIFER_TOKEN")
        .map_err(|_| anyhow!("AQUIFER_TOKEN is required for events"))?;
    let mut url = format!("{}/v1/events", server.trim_end_matches('/'));
    if let Some(prefix) = args.prefix {
        url = format!("{url}?prefix={prefix}");
    }
    let response = reqwest::Client::new()
        .get(&url)
        .bearer_auth(token)
        .header("accept", "text/event-stream")
        .send()
        .await?;
    if !response.status().is_success() {
        bail!("{url}: HTTP {}", response.status());
    }
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        print!("{}", String::from_utf8_lossy(&chunk));
        use std::io::Write;
        std::io::stdout().flush()?;
    }
    Ok(())
}

pub async fn flag(context: &CliContext, args: FlagArgs) -> anyhow::Result<()> {
    let state = local_state(context)?;
    match args.command {
        FlagCommand::Eval {
            flag,
            consumer,
            kind,
            attribute,
        } => {
            let principal = match consumer {
                Some(consumer) => principal_for_consumer(&state.store, "default", &consumer)?,
                None => principal_from_auth(&AuthContext::synthetic_admin()),
            };
            let resource = state
                .store
                .resource_get("Flag", &principal.namespace, &flag)?
                .ok_or_else(|| anyhow!("flag {flag} not found"))?;
            let spec: FlagSpec = serde_json::from_value(resource.spec)?;
            let mut attributes = principal.attributes.clone();
            for pair in attribute {
                let (key, value) = pair
                    .split_once('=')
                    .ok_or_else(|| anyhow!("attribute must be key=value"))?;
                attributes.insert(key.to_string(), Value::String(value.to_string()));
            }
            let evaluation = evaluate(
                &flag,
                &spec,
                &EvalContext {
                    consumer: principal.name.clone(),
                    kind: kind.unwrap_or(principal.kind.clone()),
                    namespace: principal.namespace.clone(),
                    attributes,
                },
            );
            println!("{}", serde_json::to_string_pretty(&evaluation)?);
        }
        FlagCommand::List { namespace } => {
            let namespace = namespace.unwrap_or_else(|| "default".into());
            for flag in state.store.resource_list("Flag", Some(&namespace))? {
                println!("{}\t{}", flag.name, flag.updated_at);
            }
        }
    }
    Ok(())
}

pub async fn policy(context: &CliContext, args: PolicyArgs) -> anyhow::Result<()> {
    let state = local_state(context)?;
    match args.command {
        PolicyCommand::Check {
            action,
            path,
            consumer,
            source,
            ip,
        } => {
            let principal = match consumer {
                Some(consumer) => principal_for_consumer(&state.store, "default", &consumer)?,
                None => principal_from_auth(&AuthContext::synthetic_admin()),
            };
            let ip: IpAddr = ip
                .as_deref()
                .map(str::parse)
                .transpose()?
                .unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
            let decision = decide(
                &state,
                &principal,
                &path,
                source.as_deref().unwrap_or("cli"),
                true,
                &action,
                ip,
                "cli",
            )?;
            println!("{}", serde_json::to_string_pretty(&decision)?);
            if !decision.allowed {
                std::process::exit(3);
            }
        }
        PolicyCommand::Test { file } => {
            #[derive(Deserialize)]
            struct Wrapper {
                cases: Vec<Case>,
            }
            #[derive(Deserialize)]
            struct Case {
                name: String,
                #[serde(default)]
                consumer: Option<String>,
                action: String,
                path: String,
                expect: bool,
            }
            let text = std::fs::read_to_string(&file)?;
            let wrapper: Wrapper = serde_yaml::from_str(&text)?;
            let mut failed = 0;
            for case in wrapper.cases {
                let principal = match &case.consumer {
                    Some(consumer) => principal_for_consumer(&state.store, "default", consumer)?,
                    None => principal_from_auth(&AuthContext::synthetic_admin()),
                };
                let decision = decide(
                    &state,
                    &principal,
                    &case.path,
                    "cli",
                    true,
                    &case.action,
                    IpAddr::V4(Ipv4Addr::LOCALHOST),
                    "cli",
                )?;
                let ok = decision.allowed == case.expect;
                if !ok {
                    failed += 1;
                }
                println!(
                    "{} {} (expected {}, got {}, {})",
                    if ok { "PASS" } else { "FAIL" },
                    case.name,
                    case.expect,
                    decision.allowed,
                    decision.reason
                );
            }
            if failed > 0 {
                bail!("{failed} policy case(s) failed");
            }
        }
    }
    Ok(())
}

pub async fn source(context: &CliContext, args: SourceArgs) -> anyhow::Result<()> {
    let state = local_state(context)?;
    match args.command {
        SourceCommand::List => {
            for source in state.store.resource_list("Source", None)? {
                println!(
                    "{}/{}\t{}",
                    source.namespace, source.name, source.updated_at
                );
            }
        }
        SourceCommand::Test { name } => {
            let sources = match name {
                Some(name) => vec![
                    state
                        .store
                        .resource_get("Source", "default", &name)?
                        .ok_or_else(|| anyhow!("source {name} not found"))?,
                ],
                None => state.store.resource_list("Source", None)?,
            };
            for source in sources {
                let adapter = match build(&source, &state.config.tls) {
                    Ok(adapter) => adapter,
                    Err(err) => {
                        println!("{}/{}\terror: {err}", source.namespace, source.name);
                        continue;
                    }
                };
                let health = adapter.probe().await;
                let keys = adapter.list("").await.map(|keys| keys.len()).unwrap_or(0);
                println!(
                    "{}/{}\t{}\t{} keys\t{}",
                    source.namespace,
                    source.name,
                    health.status,
                    keys,
                    health.message.unwrap_or_default()
                );
            }
        }
        SourceCommand::Sync => {
            crate::server::poller::poll_once(&state).await?;
            println!("sources polled");
        }
    }
    Ok(())
}

pub fn federation(context: &CliContext, args: FederationArgs) -> anyhow::Result<()> {
    let local = context.open_local()?;
    match args.command {
        FederationCommand::Peers { namespace } => {
            for peer in local
                .store
                .resource_list("FederationPeer", namespace.as_deref())?
            {
                println!(
                    "{}/{}\t{}",
                    peer.namespace,
                    peer.name,
                    serde_json::to_string(&peer.spec)?
                );
            }
        }
    }
    Ok(())
}
