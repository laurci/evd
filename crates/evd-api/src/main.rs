mod analytics;
mod apple;
mod attendees;
mod config;
mod demo;
mod festivals;
mod gateway;
mod grpc;
mod history;
mod locate;
mod payments;
mod places;
mod state;
mod terminal;
mod web;

use anyhow::Context;
use evd_proto::v1::InstallationSettings;
use tracing_subscriber::EnvFilter;

use crate::analytics::Analytics;
use crate::apple::Apple;
use crate::config::{Config, Database};
use crate::demo::{Demo, Venue};
use crate::history::SimulatedHistory;
use crate::state::AppState;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "evd_api=info,tower_http=info".into()))
        .init();

    let config = Config::from_env()?;

    let demo = matches!(config.database, Database::Demo);
    let settings = InstallationSettings { demo, demo_festivals: config.demo_festivals.iter().copied().collect() };
    let db = config.database.open().await?;
    festivals::name_first(&db, &config.festival_name).await.context("naming the first festival")?;

    let history = SimulatedHistory::default();
    let analytics = if demo { Analytics::Simulated(history.clone()) } else { Analytics::spawn(&config.clickhouse) };
    let state = AppState::new(db, analytics, config.auth, Apple::new(config.apple_client_ids), settings);
    if demo {
        tracing::warn!("demo mode: serving made-up data from memory");
        tokio::spawn(Demo::seed(state.clone(), history).await.context("seeding demo data")?.run());
    }

    let mut demos = Vec::new();
    for festival in config.demo_festivals {
        let history = SimulatedHistory::default();
        let demo = state.demo(Database::Demo.open().await?, history.clone());
        let venue = Venue { festival, places: state.db.clone() };
        let crowd = Demo::seed_at(venue, demo.clone(), history).await.context("seeding a demo event")?;
        tokio::spawn(crowd.run());
        tokio::spawn(demo.clone().watch_for_lost_bracelets());
        tokio::spawn(demo.clone().report_readings());
        demos.push((festival, demo));
    }

    tokio::spawn(state.clone().watch_for_lost_bracelets());
    tokio::spawn(state.clone().report_readings());

    let gateway = tokio::net::TcpListener::bind(config.gateway_addr).await?;
    tracing::info!(addr = %config.gateway_addr, "basestation gateway listening");
    tokio::spawn(gateway::serve(gateway, state.clone()));

    let http = tokio::net::TcpListener::bind(config.http_addr).await?;
    tracing::info!(addr = %config.http_addr, "http + grpc listening");
    axum::serve(http, web::router(state, demos, &config.dashboard_dir)).await?;
    Ok(())
}
