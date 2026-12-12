mod analytics;
mod apple;
mod attendees;
mod config;
mod gateway;
mod grpc;
mod state;
mod web;

use anyhow::Context;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use tracing_subscriber::EnvFilter;

use crate::apple::Apple;
use crate::config::Config;
use crate::state::AppState;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "evd_api=info,tower_http=info".into()))
        .init();

    let config = Config::from_env()?;

    let db = SqlitePoolOptions::new()
        .connect_with(config.database_url.parse::<SqliteConnectOptions>()?.create_if_missing(true))
        .await
        .context("opening database")?;
    sqlx::migrate!().run(&db).await.context("running migrations")?;

    let analytics = analytics::Analytics::spawn(&config.clickhouse);
    let state = AppState::new(db, analytics, config.auth.clone(), Apple::new(config.apple_client_ids.clone()));

    let gateway = tokio::net::TcpListener::bind(config.gateway_addr).await?;
    tracing::info!(addr = %config.gateway_addr, "basestation gateway listening");
    tokio::spawn(gateway::serve(gateway, state.clone()));

    let http = tokio::net::TcpListener::bind(config.http_addr).await?;
    tracing::info!(addr = %config.http_addr, "http + grpc listening");
    axum::serve(http, web::router(state, &config.dashboard_dir)).await?;
    Ok(())
}
