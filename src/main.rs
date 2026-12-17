mod analytics;
mod api;
mod config;
mod sources;
mod store;

use std::sync::Arc;

use anyhow::{Context, Result};
use sqlx::postgres::PgPoolOptions;
use tower_http::{compression::CompressionLayer, trace::TraceLayer};
use tracing::info;
use tracing_subscriber::EnvFilter;

use crate::{config::Config, sources::Collector};

#[tokio::main]
async fn main() -> Result<()> {
    let _ = dotenvy::dotenv();
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,sqlx=warn")),
        )
        .init();

    let config = Arc::new(Config::from_env()?);
    if matches!(config.auth, config::AuthConfig::Disabled) {
        tracing::warn!(
            "sign-in is turned off. Anyone who can reach TallyMC can see your earnings."
        );
    }

    let pool = PgPoolOptions::new()
        .max_connections(8)
        .connect(&config.database_url)
        .await
        .context("connecting to the database")?;
    sqlx::migrate!().run(&pool).await.context("running migrations")?;

    let collector = Collector::new(pool.clone(), config.clone())?;
    if config.modrinth.is_none()
        && config.curseforge.cookie.is_none()
        && config.curseforge.api_key.is_none()
        && config.github_sponsors_token.is_none()
        && config.kofi_token.is_none()
    {
        tracing::warn!(
            "no sources are set up. Add MODRINTH_TOKEN, CURSEFORGE_API_KEY or CURSEFORGE_COOKIE."
        );
    }
    collector.clone().spawn_schedule();

    let app = api::router(api::AppState {
        pool,
        config: config.clone(),
        collector,
        public_cache: Default::default(),
    })
    .layer(CompressionLayer::new())
    .layer(TraceLayer::new_for_http());

    let listener = tokio::net::TcpListener::bind(config.bind).await?;
    info!("listening on http://{}", config.bind);
    axum::serve(listener, app).with_graceful_shutdown(shutdown()).await?;
    Ok(())
}

async fn shutdown() {
    let ctrl_c = tokio::signal::ctrl_c();
    #[cfg(unix)]
    {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("installing the SIGTERM handler");
        tokio::select! { _ = ctrl_c => {}, _ = term.recv() => {} }
    }
    #[cfg(not(unix))]
    let _ = ctrl_c.await;
}
