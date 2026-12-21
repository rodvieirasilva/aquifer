//! HTTP server: Axum router, auth middleware, SSE hub and source poller.

pub mod auth;
pub mod event_tail;
pub mod events;
pub mod poller;
pub mod retention;
pub mod routes;
pub mod state;
pub mod webhook;

use crate::config::Config;

pub async fn serve(config: Config) -> anyhow::Result<()> {
    let (state, bootstrap) = state::AppState::new(config)?;
    if let Some(token) = bootstrap {
        eprintln!("──────────────────────────────────────────────────────────────");
        eprintln!(" Aquifer bootstrap admin token (shown once, store it safely):");
        eprintln!("   {token}");
        eprintln!(" Use it as: Authorization: Bearer <token>");
        eprintln!("──────────────────────────────────────────────────────────────");
    }

    let poller = tokio::spawn(poller::run(state.clone()));
    let tail = tokio::spawn(event_tail::run(state.clone()));
    let webhooks = state
        .config
        .webhooks
        .enabled
        .then(|| tokio::spawn(webhook::run(state.clone())));
    let retention = tokio::spawn(retention::run(state.clone()));
    let app = routes::router(state.clone());
    let listener = tokio::net::TcpListener::bind(&state.config.server.bind).await?;
    tracing::info!(bind = %state.config.server.bind, "aquifer listening");

    let result = axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await;
    poller.abort();
    tail.abort();
    if let Some(webhooks) = webhooks {
        webhooks.abort();
    }
    retention.abort();
    result?;
    Ok(())
}

async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut terminate = signal(SignalKind::terminate()).expect("install SIGTERM handler");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {},
            _ = terminate.recv() => {},
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
    tracing::info!("shutting down");
}
