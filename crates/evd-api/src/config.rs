use std::collections::BTreeSet;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::str::FromStr;

use anyhow::Context;
use sqlx::SqlitePool;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

use crate::organizers::{AuthMode, OidcConfig};
use crate::stripe::StripeConfig;

#[derive(Clone)]
pub struct ClickhouseConfig {
    pub url: String,
    pub user: String,
    pub password: String,
    pub database: String,
}

pub enum Database {
    Demo,
    File(Box<SqliteConnectOptions>),
}

impl Database {
    pub async fn open(self) -> anyhow::Result<SqlitePool> {
        let db = match self {
            // An in-memory database is gone once its last connection closes.
            Self::Demo => {
                SqlitePoolOptions::new()
                    .max_connections(1)
                    .idle_timeout(None)
                    .max_lifetime(None)
                    .connect("sqlite::memory:")
                    .await
            }
            Self::File(options) => SqlitePool::connect_with(*options).await,
        }
        .context("opening database")?;
        sqlx::migrate!().run(&db).await.context("running migrations")?;
        Ok(db)
    }
}

impl FromStr for Database {
    type Err = sqlx::Error;

    fn from_str(value: &str) -> Result<Self, sqlx::Error> {
        match value {
            "demo" => Ok(Self::Demo),
            url => Ok(Self::File(Box::new(url.parse::<SqliteConnectOptions>()?.create_if_missing(true)))),
        }
    }
}

pub struct Config {
    pub festival_name: String,
    pub http_addr: SocketAddr,
    pub gateway_addr: SocketAddr,
    pub database: Database,
    pub demo_festivals: BTreeSet<u32>,
    pub dashboard_dir: PathBuf,
    pub media_dir: PathBuf,
    pub clickhouse: ClickhouseConfig,
    pub auth: AuthMode,
    pub stripe: Option<StripeConfig>,
}

fn var_or(name: &str, default: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| default.to_owned())
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let auth = match std::env::var("EVD_OIDC_ISSUER") {
            Ok(issuer) => AuthMode::Oidc(OidcConfig {
                issuer,
                client_id: std::env::var("EVD_OIDC_CLIENT_ID").context("EVD_OIDC_CLIENT_ID")?,
                client_secret: std::env::var("EVD_OIDC_CLIENT_SECRET").context("EVD_OIDC_CLIENT_SECRET")?,
                public_url: std::env::var("EVD_PUBLIC_URL")
                    .context("EVD_PUBLIC_URL")?
                    .parse()
                    .context("EVD_PUBLIC_URL")?,
                allowed: std::env::var("EVD_OIDC_ALLOWED")
                    .context("EVD_OIDC_ALLOWED")?
                    .split(',')
                    .map(str::parse)
                    .collect::<Result<_, _>>()
                    .context("EVD_OIDC_ALLOWED")?,
            }),
            Err(_) => AuthMode::Dev,
        };
        let stripe = match std::env::var("EVD_STRIPE_SECRET_KEY") {
            Ok(secret_key) => Some(StripeConfig {
                secret_key: secret_key.parse().context("EVD_STRIPE_SECRET_KEY")?,
                publishable_key: std::env::var("EVD_STRIPE_PUBLISHABLE_KEY")
                    .context("EVD_STRIPE_PUBLISHABLE_KEY")?
                    .parse()
                    .context("EVD_STRIPE_PUBLISHABLE_KEY")?,
                currency: var_or("EVD_CURRENCY", "RON").parse().context("EVD_CURRENCY")?,
            }),
            Err(_) => None,
        };
        Ok(Self {
            festival_name: var_or("EVD_FESTIVAL_NAME", "Mountain Please"),
            http_addr: var_or("EVD_HTTP_ADDR", "0.0.0.0:8080").parse().context("EVD_HTTP_ADDR")?,
            gateway_addr: var_or("EVD_GATEWAY_ADDR", "0.0.0.0:7070").parse().context("EVD_GATEWAY_ADDR")?,
            database: var_or("EVD_DATABASE_URL", "sqlite://evd.db").parse().context("EVD_DATABASE_URL")?,
            demo_festivals: var_or("EVD_DEMO_EVENTS", "")
                .split_terminator(',')
                .map(|id| id.trim().parse())
                .collect::<Result<_, _>>()
                .context("EVD_DEMO_EVENTS")?,
            dashboard_dir: var_or("EVD_DASHBOARD_DIR", "apps/dashboard/dist").into(),
            media_dir: var_or("EVD_MEDIA_DIR", "media").into(),
            clickhouse: ClickhouseConfig {
                url: var_or("EVD_CLICKHOUSE_URL", "http://localhost:8123"),
                user: var_or("EVD_CLICKHOUSE_USER", "evd"),
                password: var_or("EVD_CLICKHOUSE_PASSWORD", "evd"),
                database: var_or("EVD_CLICKHOUSE_DATABASE", "evd"),
            },
            auth,
            stripe,
        })
    }
}
