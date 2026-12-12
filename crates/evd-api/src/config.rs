use std::net::SocketAddr;
use std::path::PathBuf;

use anyhow::Context;

#[derive(Clone, Debug)]
#[expect(dead_code, reason = "oidc login flow is not wired yet")]
pub struct OidcConfig {
    pub issuer: String,
    pub client_id: String,
    pub client_secret: String,
    pub allowed_domain: String,
}

#[derive(Clone, Debug)]
#[expect(dead_code, reason = "oidc login flow is not wired yet")]
pub enum AuthMode {
    Dev,
    Oidc(OidcConfig),
}

#[derive(Clone, Debug)]
pub struct ClickhouseConfig {
    pub url: String,
    pub user: String,
    pub password: String,
    pub database: String,
}

#[derive(Clone, Debug)]
pub struct Config {
    pub http_addr: SocketAddr,
    pub gateway_addr: SocketAddr,
    pub database_url: String,
    pub dashboard_dir: PathBuf,
    pub clickhouse: ClickhouseConfig,
    pub auth: AuthMode,
    pub apple_client_ids: Vec<String>,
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
                allowed_domain: std::env::var("EVD_OIDC_ALLOWED_DOMAIN").context("EVD_OIDC_ALLOWED_DOMAIN")?,
            }),
            Err(_) => AuthMode::Dev,
        };
        Ok(Self {
            http_addr: var_or("EVD_HTTP_ADDR", "0.0.0.0:8080").parse().context("EVD_HTTP_ADDR")?,
            gateway_addr: var_or("EVD_GATEWAY_ADDR", "0.0.0.0:7070").parse().context("EVD_GATEWAY_ADDR")?,
            database_url: var_or("EVD_DATABASE_URL", "sqlite://evd.db"),
            dashboard_dir: var_or("EVD_DASHBOARD_DIR", "apps/dashboard/dist").into(),
            clickhouse: ClickhouseConfig {
                url: var_or("EVD_CLICKHOUSE_URL", "http://localhost:8123"),
                user: var_or("EVD_CLICKHOUSE_USER", "evd"),
                password: var_or("EVD_CLICKHOUSE_PASSWORD", "evd"),
                database: var_or("EVD_CLICKHOUSE_DATABASE", "evd"),
            },
            auth,
            apple_client_ids: var_or(
                "EVD_APPLE_CLIENT_IDS",
                "sh.deadlock.mountainplease,sh.deadlock.mountainplease.dev",
            )
            .split(',')
            .map(|id| id.trim().to_owned())
            .collect(),
        })
    }
}
