//! CLI entry point and dispatch.

pub mod args;
pub mod data;
pub mod doctor;
pub mod manage;
pub mod schema_cmd;

pub use args::*;

use std::path::PathBuf;
use std::sync::Arc;

use crate::config::Config;
use crate::store::Store;

pub struct Local {
    pub config: Config,
    pub store: Arc<Store>,
}

pub struct CliContext {
    pub config_path: Option<PathBuf>,
}

impl Cli {
    pub fn log_level(&self) -> &str {
        self.log.as_deref().unwrap_or("info")
    }

    pub fn log_format(&self) -> &str {
        self.log_format.as_deref().unwrap_or("pretty")
    }
}

impl CliContext {
    pub fn load_config(&self) -> anyhow::Result<Config> {
        Config::load(self.config_path.as_deref())
    }

    pub fn open_local(&self) -> anyhow::Result<Local> {
        let config = self.load_config()?;
        let store = Arc::new(Store::open(&config.database.path)?);
        Ok(Local { config, store })
    }
}

pub async fn run(cli: Cli) -> anyhow::Result<()> {
    let context = CliContext {
        config_path: cli.config.clone(),
    };
    match cli.command {
        Command::Serve => crate::server::serve(context.load_config()?).await,
        Command::Init => manage::init(&context),
        Command::Apply(args) => manage::apply(&context, args, false),
        Command::Plan(args) => manage::apply(&context, args, true),
        Command::Export(args) => manage::export(&context, args),
        Command::Validate(args) => manage::validate(args),
        Command::Get(args) => manage::get(&context, args),
        Command::Delete(args) => manage::delete(&context, args),
        Command::Token(args) => manage::token(&context, args),
        Command::Read(args) => data::read(&context, args).await,
        Command::Run(args) => data::run(&context, args).await,
        Command::Events(args) => data::events(args).await,
        Command::Flag(args) => data::flag(&context, args).await,
        Command::Policy(args) => data::policy(&context, args).await,
        Command::Source(args) => data::source(&context, args).await,
        Command::Federation(args) => data::federation(&context, args),
        Command::Mcp => crate::mcp::run_stdio(context.load_config()?).await,
        Command::Doctor => doctor::doctor(&context).await,
        Command::Healthcheck(args) => doctor::healthcheck(&args.url).await,
        Command::Schema(args) => schema_cmd::run(args),
        Command::Completions(args) => {
            doctor::completions(args);
            Ok(())
        }
    }
}
