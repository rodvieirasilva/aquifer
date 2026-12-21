//! Local administration commands: init, apply/plan/export/validate, get, delete, token.

use std::collections::BTreeSet;
use std::path::Path;

use anyhow::{Context as _, bail};
use serde::Deserialize;

use super::{CliContext, DeleteArgs, ExportArgs, FileArgs, GetArgs, TokenArgs, TokenCommand};
use crate::domain::manifest::{
    API_VERSION, Manifest, ResourceKind, metadata_from_stored, validate as validate_manifest,
};
use crate::store::AuditEntry;

pub fn init(context: &CliContext) -> anyhow::Result<()> {
    let local = context.open_local()?;
    let (_, token) =
        crate::server::state::AppState::from_store(local.config.clone(), local.store.clone())?;
    println!("database:   {}", local.config.database.path.display());
    println!("bind:       {}", local.config.server.bind);
    println!("web dir:    {}", local.config.server.web_dir.display());
    println!(
        "master key: {}",
        local.config.security.master_key_file.display()
    );
    if let Some(token) = token {
        eprintln!("admin token (shown once, store it safely): {token}");
    }
    Ok(())
}

pub fn apply(context: &CliContext, args: FileArgs, dry_run: bool) -> anyhow::Result<()> {
    let manifests = read_manifests(&args.path)?;
    let local = context.open_local()?;
    let mut changed = 0;
    for manifest in &manifests {
        let kind = crate::schema::validate_resource(&local.store, manifest)?;
        let existing = local.store.resource_get(
            kind.as_str(),
            &manifest.metadata.namespace,
            &manifest.metadata.name,
        )?;
        let action = match &existing {
            None => "create",
            Some(resource)
                if resource.spec == manifest.spec
                    && resource.metadata == manifest.metadata.to_value() =>
            {
                "unchanged"
            }
            Some(_) => "update",
        };
        println!(
            "{action:9} {}/{}/{}",
            manifest.metadata.namespace,
            kind.as_str(),
            manifest.metadata.name
        );
        if !dry_run && action != "unchanged" {
            local.store.resource_upsert_full(
                kind.as_str(),
                &manifest.metadata.namespace,
                &manifest.metadata.name,
                &manifest.spec,
                &manifest.metadata.to_value(),
            )?;
            changed += 1;
        }
    }
    if !dry_run && args.prune {
        let pruned = prune(&local.store, &manifests)?;
        for id in &pruned {
            println!("pruned    {id}");
        }
        changed += pruned.len();
    }
    if !dry_run {
        local.store.audit_append(&AuditEntry {
            actor: "cli".into(),
            consumer: None,
            action: "apply".into(),
            resource: Some(args.path.to_string_lossy().to_string()),
            decision: "allow".into(),
            details: serde_json::json!({"changed": changed, "dry_run": false}),
            ..Default::default()
        })?;
    }
    Ok(())
}

fn prune(store: &crate::store::Store, manifests: &[Manifest]) -> anyhow::Result<Vec<String>> {
    let mut keep = BTreeSet::new();
    let mut scopes = BTreeSet::new();
    for manifest in manifests {
        keep.insert(manifest.metadata.name.clone());
        scopes.insert((manifest.metadata.namespace.clone(), manifest.kind.clone()));
    }
    let mut pruned = Vec::new();
    for (namespace, kind) in scopes {
        for resource in store.resource_list(&kind, Some(&namespace))? {
            if !keep.contains(&resource.name) {
                store.resource_delete(&kind, &namespace, &resource.name)?;
                pruned.push(resource.id());
            }
        }
    }
    Ok(pruned)
}

pub fn export(context: &CliContext, args: ExportArgs) -> anyhow::Result<()> {
    let local = context.open_local()?;
    let mut manifests = Vec::new();
    for kind in [
        "Namespace",
        "Source",
        "Consumer",
        "Role",
        "Grant",
        "Policy",
        "Item",
        "Flag",
        "FederationPeer",
        "Webhook",
        "Retention",
        "McpUpstream",
    ] {
        for resource in local.store.resource_list(kind, args.namespace.as_deref())? {
            manifests.push(Manifest {
                api_version: API_VERSION.into(),
                kind: resource.kind,
                metadata: metadata_from_stored(
                    &resource.name,
                    &resource.namespace,
                    &resource.metadata,
                ),
                spec: resource.spec,
            });
        }
    }
    match args.output.as_str() {
        "json" => println!("{}", serde_json::to_string_pretty(&manifests)?),
        _ => {
            for (index, manifest) in manifests.iter().enumerate() {
                if index > 0 {
                    println!("---");
                }
                print!("{}", serde_yaml::to_string(manifest)?);
            }
        }
    }
    Ok(())
}

pub fn validate(args: FileArgs) -> anyhow::Result<()> {
    let manifests = read_manifests(&args.path)?;
    let mut errors = 0;
    for (index, manifest) in manifests.iter().enumerate() {
        if let Err(err) = validate_manifest(manifest) {
            eprintln!("manifest {index}: {err}");
            errors += 1;
        }
    }
    if errors > 0 {
        bail!("{errors} invalid manifest(s)");
    }
    println!("{} manifest(s) valid", manifests.len());
    Ok(())
}

pub fn get(context: &CliContext, args: GetArgs) -> anyhow::Result<()> {
    let local = context.open_local()?;
    let kind = parse_kind(&args.kind)?;
    let namespace = args.namespace.unwrap_or_else(|| "default".into());
    if let Some(name) = args.name {
        let resource = local
            .store
            .resource_get(kind.as_str(), &namespace, &name)?
            .with_context(|| format!("{namespace}/{}/{name}", kind.as_str()))?;
        print_resources(&[resource], &args.output)
    } else {
        let resources = local.store.resource_list(kind.as_str(), Some(&namespace))?;
        print_resources(&resources, &args.output)
    }
}

pub fn delete(context: &CliContext, args: DeleteArgs) -> anyhow::Result<()> {
    let local = context.open_local()?;
    let kind = parse_kind(&args.kind)?;
    let namespace = args.namespace.unwrap_or_else(|| "default".into());
    if local
        .store
        .resource_delete(kind.as_str(), &namespace, &args.name)?
    {
        println!("deleted {namespace}/{}/{}", kind.as_str(), args.name);
        Ok(())
    } else {
        bail!("not found: {namespace}/{}/{}", kind.as_str(), args.name)
    }
}

pub fn token(context: &CliContext, args: TokenArgs) -> anyhow::Result<()> {
    let local = context.open_local()?;
    match args.command {
        TokenCommand::Create {
            consumer,
            namespace,
            kind,
            scopes,
            ttl,
        } => {
            local
                .store
                .resource_get("Consumer", &namespace, &consumer)?
                .with_context(|| format!("consumer {namespace}/{consumer} does not exist"))?;
            let scopes = if scopes.is_empty() {
                vec!["read".to_string()]
            } else {
                scopes
            };
            let ttl = match ttl.as_deref() {
                Some(raw) => Some(
                    crate::config::parse_duration(raw)
                        .ok_or_else(|| anyhow::anyhow!("invalid --ttl"))?,
                ),
                None => None,
            };
            let issued =
                crate::auth::issue_token(&local.store, &consumer, &namespace, &kind, &scopes, ttl)?;
            println!("{}", issued.token);
            eprintln!("token shown once; metadata:");
            eprintln!(
                "{}",
                serde_json::to_string_pretty(&issued.credential.public())?
            );
        }
        TokenCommand::List { consumer } => {
            let credentials = local.store.credential_list(consumer.as_deref())?;
            println!(
                "{}",
                serde_json::to_string_pretty(
                    &credentials.iter().map(|c| c.public()).collect::<Vec<_>>()
                )?
            );
        }
        TokenCommand::Revoke { prefix } => {
            let revoked = local.store.credential_revoke(&prefix)?;
            println!(
                "{}",
                serde_json::json!({"revoked": revoked, "prefix": prefix})
            );
        }
    }
    Ok(())
}

pub fn read_manifest_values(path: &Path) -> anyhow::Result<Vec<(String, serde_json::Value)>> {
    let files = collect_files(path)?;
    let mut values = Vec::new();
    for file in files {
        let text =
            std::fs::read_to_string(&file).with_context(|| format!("read {}", file.display()))?;
        for document in serde_yaml::Deserializer::from_str(&text) {
            let value = serde_json::Value::deserialize(document)
                .with_context(|| format!("parse {}", file.display()))?;
            values.push((file.display().to_string(), value));
        }
    }
    Ok(values)
}

pub fn read_manifests(path: &Path) -> anyhow::Result<Vec<Manifest>> {
    let mut manifests = Vec::new();
    for (file, value) in read_manifest_values(path)? {
        if let Err(errors) = crate::schema::validate_value(&value) {
            bail!("{file}: invalid manifest: {}", errors.join("; "));
        }
        let manifest: Manifest =
            serde_json::from_value(value).with_context(|| format!("parse {file}"))?;
        manifests.push(manifest);
    }
    Ok(manifests)
}

fn collect_files(path: &Path) -> anyhow::Result<Vec<std::path::PathBuf>> {
    if path.is_file() {
        return Ok(vec![path.to_path_buf()]);
    }
    if !path.is_dir() {
        bail!("{} does not exist", path.display());
    }
    let mut files = Vec::new();
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if matches!(
                path.extension().and_then(|e| e.to_str()),
                Some("yaml" | "yml" | "json")
            ) {
                files.push(path);
            }
        }
    }
    files.sort();
    Ok(files)
}

fn parse_kind(raw: &str) -> anyhow::Result<ResourceKind> {
    ResourceKind::parse(raw).with_context(|| format!("unknown kind '{raw}'"))
}

fn print_resources(resources: &[crate::store::Resource], output: &str) -> anyhow::Result<()> {
    match output {
        "json" => println!("{}", serde_json::to_string_pretty(resources)?),
        "yaml" => print!("{}", serde_yaml::to_string(resources)?),
        _ => {
            println!(
                "{:<14} {:<12} {:<24} {:>4}  UPDATED",
                "KIND", "NAMESPACE", "NAME", "REV"
            );
            for resource in resources {
                println!(
                    "{:<14} {:<12} {:<24} {:>4}  {}",
                    resource.kind,
                    resource.namespace,
                    resource.name,
                    resource.revision,
                    resource.updated_at
                );
            }
        }
    }
    Ok(())
}
