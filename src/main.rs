//! Aquifer binary: parse arguments, initialize logging, dispatch to the CLI.

use aquifer::cli::Cli;
use clap::Parser;

#[tokio::main]
async fn main() {
    // Rust ignores SIGPIPE by default, so `aquifer ... | head` panics on EPIPE.
    // Restore the Unix default so pipelines terminate quietly like other CLIs.
    #[cfg(unix)]
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }

    let cli = Cli::parse();
    init_tracing(cli.log_level(), cli.log_format());

    if let Err(err) = aquifer::cli::run(cli).await {
        eprintln!("error: {err}");
        std::process::exit(1);
    }
}

/// Logs always go to stderr so `stdout` stays machine-readable (MCP, --json).
fn init_tracing(level: &str, format: &str) {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(level));
    let builder = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr);
    if format == "json" {
        builder.json().init();
    } else {
        builder.init();
    }
}
