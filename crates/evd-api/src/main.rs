mod analytics;
mod apple;
mod attendance;
mod attendees;
mod config;
mod days;
mod demo;
mod festivals;
mod gateway;
mod groups;
mod grpc;
mod history;
mod jwt;
mod live;
mod locate;
mod media;
mod organizers;
mod outbox;
mod payments;
mod photos;
mod places;
mod reminders;
mod schedule;
mod state;
mod stories;
mod stripe;
mod terminal;
mod top_ups;
mod web;
mod wrapped;

use anyhow::Context;
use evd_proto::v1::InstallationSettings;
use tracing_subscriber::EnvFilter;

use crate::analytics::Analytics;
use crate::apple::Apple;
use crate::config::{Config, Database};
use crate::demo::{Demo, FIRST, Venue};
use crate::festivals::FestivalId;
use crate::history::SimulatedHistory;
use crate::organizers::Organizers;
use crate::state::AppState;
use crate::stripe::Stripe;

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

    let history = SimulatedHistory::new(FIRST);
    let analytics = if demo { Analytics::Simulated(history.clone()) } else { Analytics::spawn(&config.clickhouse) };
    let mut state = AppState::new(db, analytics, Apple::default(), settings);
    state.stripe = config.stripe.map(Stripe::new);
    std::fs::create_dir_all(&config.media_dir).context("creating EVD_MEDIA_DIR")?;
    state.media_dir = config.media_dir.into();
    if demo {
        tracing::warn!("demo mode: serving made-up data from memory");
        tokio::spawn(Demo::seed(state.clone(), history).await.context("seeding demo data")?.run());
    }

    let mut demos = Vec::new();
    for festival in config.demo_festivals.into_iter().map(FestivalId) {
        let history = SimulatedHistory::new(festival);
        let demo = state.demo(Database::Demo.open().await?, history.clone());
        let venue = Venue { festival, places: state.db.clone() };
        let crowd = Demo::seed_at(venue, demo.clone(), history).await.context("seeding a demo event")?;
        tokio::spawn(crowd.run());
        tokio::spawn(demo.clone().count_seconds());
        demos.push((festival, demo));
    }

    tokio::spawn(state.clone().count_seconds());
    tokio::spawn(reminders::watch(state.clone()));
    tokio::spawn(media::tidy(state.clone()));

    let gateway = tokio::net::TcpListener::bind(config.gateway_addr).await?;
    tracing::info!(addr = %config.gateway_addr, "basestation gateway listening");
    tokio::spawn(gateway::serve(gateway, state.clone()));

    let organizers = Organizers::new(config.auth, state.db.clone()).context("setting up the login")?;
    let http = tokio::net::TcpListener::bind(config.http_addr).await?;
    tracing::info!(addr = %config.http_addr, "http + grpc listening");
    axum::serve(http, web::router(state, demos, organizers, &config.dashboard_dir)).await?;
    Ok(())
}
