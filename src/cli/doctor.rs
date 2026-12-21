//! Diagnostics and shell completions.

use clap::CommandFactory;

use super::{Cli, CliContext, CompletionsArgs};
use crate::sources::build;
use crate::store::Store;

pub async fn doctor(context: &CliContext) -> anyhow::Result<()> {
    println!(
        "aquifer {} ({})",
        env!("CARGO_PKG_VERSION"),
        option_env!("AQUIFER_GIT_SHA").unwrap_or("dev")
    );

    let config = context.load_config()?;
    println!("config: ok (bind {})", config.server.bind);

    let store = Store::open(&config.database.path)?;
    store.ping()?;
    println!("database: ok ({})", config.database.path.display());

    let key = &config.security.master_key_file;
    if key.exists() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(key)?.permissions().mode() & 0o777;
            println!(
                "master key: {} (mode {mode:o}){}",
                key.display(),
                if mode & 0o077 != 0 {
                    " WARNING: group/world accessible"
                } else {
                    ""
                }
            );
        }
        #[cfg(not(unix))]
        println!("master key: {}", key.display());
    } else {
        println!("master key: missing ({})", key.display());
    }

    println!(
        "web dir: {} ({})",
        config.server.web_dir.display(),
        if config.server.web_dir.exists() {
            "present"
        } else {
            "not built"
        }
    );

    for source in store.resource_list("Source", None)? {
        match build(&source, &config.tls) {
            Ok(adapter) => {
                let health = adapter.probe().await;
                println!(
                    "source {}/{}: {} {}",
                    source.namespace,
                    source.name,
                    health.status,
                    health.message.unwrap_or_default()
                );
            }
            Err(err) => println!("source {}/{}: error: {err}", source.namespace, source.name),
        }
    }
    Ok(())
}

pub fn completions(args: CompletionsArgs) {
    let mut command = Cli::command();
    clap_complete::generate(args.shell, &mut command, "aquifer", &mut std::io::stdout());
}

/// Container healthcheck: exit 0 when `/healthz` answers 2xx.
pub async fn healthcheck(url: &str) -> anyhow::Result<()> {
    let url = format!("{}/healthz", url.trim_end_matches('/'));
    let response = reqwest::get(&url).await?;
    if response.status().is_success() {
        Ok(())
    } else {
        anyhow::bail!("{url}: HTTP {}", response.status())
    }
}
