//! Clap definitions for the `aquifer` CLI.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(
    name = "aquifer",
    version,
    about = "Policy-aware delivery plane for secrets and configuration"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
    #[arg(long, global = true, env = "AQUIFER_LOG")]
    pub log: Option<String>,
    #[arg(long, global = true, env = "AQUIFER_LOG_FORMAT")]
    pub log_format: Option<String>,
    #[arg(long, global = true, env = "AQUIFER_CONFIG")]
    pub config: Option<PathBuf>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Run the Aquifer server.
    Serve,
    /// Create the database, master key and bootstrap admin token.
    Init,
    /// Apply manifests from a file or directory.
    Apply(FileArgs),
    /// Show what apply would change.
    Plan(FileArgs),
    /// Export all resources as manifests.
    Export(ExportArgs),
    /// Validate manifests without touching the database.
    Validate(FileArgs),
    /// Get one resource or list a kind.
    Get(GetArgs),
    /// Delete a resource.
    Delete(DeleteArgs),
    /// Manage API tokens.
    Token(TokenArgs),
    /// Read one secret or config path.
    Read(ReadArgs),
    /// Run a command with the environment a consumer may read.
    Run(RunArgs),
    /// Follow the server's SSE event stream.
    Events(EventsArgs),
    /// Inspect or evaluate feature flags.
    Flag(FlagArgs),
    /// Check or test policies.
    Policy(PolicyArgs),
    /// Inspect sources and their health.
    Source(SourceArgs),
    /// Inspect federation peers.
    Federation(FederationArgs),
    /// Run an MCP server over stdio.
    Mcp,
    /// Diagnose configuration, database, key permissions and sources.
    Doctor,
    /// Check a running server's /healthz endpoint (for containers).
    Healthcheck(HealthcheckArgs),
    /// Generate or validate against the manifest JSON Schema.
    Schema(SchemaArgs),
    /// Print shell completions.
    Completions(CompletionsArgs),
}

#[derive(Debug, Args)]
pub struct FileArgs {
    #[arg(short = 'f', long = "file", default_value = "aquifer")]
    pub path: PathBuf,
    #[arg(long)]
    pub prune: bool,
}

#[derive(Debug, Args)]
pub struct ExportArgs {
    #[arg(long)]
    pub namespace: Option<String>,
    #[arg(short = 'o', long, default_value = "yaml")]
    pub output: String,
}

#[derive(Debug, Args)]
pub struct GetArgs {
    pub kind: String,
    pub name: Option<String>,
    #[arg(long)]
    pub namespace: Option<String>,
    #[arg(short = 'o', long, default_value = "table")]
    pub output: String,
}

#[derive(Debug, Args)]
pub struct DeleteArgs {
    pub kind: String,
    pub name: String,
    #[arg(long)]
    pub namespace: Option<String>,
}

#[derive(Debug, Args)]
pub struct TokenArgs {
    #[command(subcommand)]
    pub command: TokenCommand,
}

#[derive(Debug, Subcommand)]
pub enum TokenCommand {
    /// Create a token (shown once).
    Create {
        #[arg(long)]
        consumer: String,
        #[arg(long, default_value = "default")]
        namespace: String,
        #[arg(long, default_value = "pat")]
        kind: String,
        #[arg(long, value_delimiter = ',')]
        scopes: Vec<String>,
        #[arg(long)]
        ttl: Option<String>,
    },
    /// List token metadata (never the token).
    List {
        #[arg(long)]
        consumer: Option<String>,
    },
    /// Revoke a token by prefix.
    Revoke { prefix: String },
}

#[derive(Debug, Args)]
pub struct ReadArgs {
    pub path: String,
    #[arg(long)]
    pub consumer: Option<String>,
    #[arg(long)]
    pub namespace: Option<String>,
    #[arg(long)]
    pub reason: Option<String>,
    /// Audit tag as key=value (repeatable).
    #[arg(long = "tag", value_name = "KEY=VALUE")]
    pub tag: Vec<String>,
    #[arg(short = 'o', long, default_value = "text")]
    pub output: String,
}

#[derive(Debug, Args)]
pub struct RunArgs {
    #[arg(long)]
    pub consumer: String,
    #[arg(long)]
    pub namespace: Option<String>,
    /// Strip this path prefix before building environment variable names.
    #[arg(long)]
    pub prefix: Option<String>,
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    pub command: Vec<String>,
}

#[derive(Debug, Args)]
pub struct EventsArgs {
    #[arg(long, env = "AQUIFER_SERVER")]
    pub server: Option<String>,
    #[arg(long)]
    pub prefix: Option<String>,
}

#[derive(Debug, Args)]
pub struct FlagArgs {
    #[command(subcommand)]
    pub command: FlagCommand,
}

#[derive(Debug, Subcommand)]
pub enum FlagCommand {
    /// Evaluate a flag for a consumer.
    Eval {
        flag: String,
        #[arg(long)]
        consumer: Option<String>,
        #[arg(long)]
        kind: Option<String>,
        /// Extra attributes as key=value (repeatable).
        #[arg(long)]
        attribute: Vec<String>,
    },
    /// List flags in a namespace.
    List {
        #[arg(long)]
        namespace: Option<String>,
    },
}

#[derive(Debug, Args)]
pub struct PolicyArgs {
    #[command(subcommand)]
    pub command: PolicyCommand,
}

#[derive(Debug, Subcommand)]
pub enum PolicyCommand {
    /// Ask for one decision.
    Check {
        action: String,
        path: String,
        #[arg(long)]
        consumer: Option<String>,
        #[arg(long)]
        source: Option<String>,
        #[arg(long)]
        ip: Option<String>,
    },
    /// Run a YAML/JSON file of cases: {cases: [{name, action, path, expect}]}.
    Test { file: PathBuf },
}

#[derive(Debug, Args)]
pub struct SourceArgs {
    #[command(subcommand)]
    pub command: SourceCommand,
}

#[derive(Debug, Subcommand)]
pub enum SourceCommand {
    List,
    /// Probe one source, or all when NAME is omitted.
    Test {
        name: Option<String>,
    },
    /// Poll every source once now.
    Sync,
}

#[derive(Debug, Args)]
pub struct FederationArgs {
    #[command(subcommand)]
    pub command: FederationCommand,
}

#[derive(Debug, Subcommand)]
pub enum FederationCommand {
    Peers {
        #[arg(long)]
        namespace: Option<String>,
    },
}

#[derive(Debug, Args)]
pub struct CompletionsArgs {
    pub shell: clap_complete::Shell,
}

#[derive(Debug, Args)]
pub struct HealthcheckArgs {
    #[arg(long, env = "AQUIFER_URL", default_value = "http://127.0.0.1:8766")]
    pub url: String,
}

#[derive(Debug, Args)]
pub struct SchemaArgs {
    #[command(subcommand)]
    pub command: SchemaCommand,
}

#[derive(Debug, Subcommand)]
pub enum SchemaCommand {
    /// Print the manifest JSON Schema.
    Show,
    /// Write the schema to a directory for editors and external tools.
    Export {
        #[arg(long, default_value = "schemas")]
        out: PathBuf,
    },
    /// Validate manifest files against the schema.
    Validate(FileArgs),
}
