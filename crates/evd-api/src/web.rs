use std::path::Path;
use std::pin::pin;

use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures::StreamExt;
use prost::Message as _;
use serde::Serialize;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;

use crate::config::AuthMode;
use crate::grpc;
use crate::state::AppState;

pub fn router(state: AppState, demos: Vec<(u32, AppState)>, dashboard_dir: &Path) -> Router {
    let dashboard = ServeDir::new(dashboard_dir).fallback(ServeFile::new(dashboard_dir.join("index.html")));
    let installation = Router::new()
        .route("/auth/me", get(me))
        .route("/auth/logout", post(logout))
        .with_state(state.clone())
        .merge(api(state));
    demos
        .into_iter()
        .fold(installation, |app, (festival, demo)| app.nest(&format!("/demo/{festival}"), api(demo)))
        .fallback_service(dashboard)
        .layer(TraceLayer::new_for_http())
}

fn api(state: AppState) -> Router {
    Router::new().route("/ws", get(events_ws)).with_state(state.clone()).merge(grpc::routes(state))
}

#[derive(Serialize)]
struct Me {
    email: String,
    name: String,
}

async fn me(State(state): State<AppState>) -> Response {
    match state.auth {
        AuthMode::Dev => Json(Me { email: "dev@localhost".into(), name: "Developer".into() }).into_response(),
        AuthMode::Oidc(_) => StatusCode::UNAUTHORIZED.into_response(),
    }
}

async fn logout() -> StatusCode {
    StatusCode::NO_CONTENT
}

async fn events_ws(State(state): State<AppState>, upgrade: WebSocketUpgrade) -> Response {
    upgrade.on_upgrade(move |socket| forward_events(socket, state))
}

async fn forward_events(mut socket: WebSocket, state: AppState) {
    let mut events = pin!(state.live_events());
    while let Some(event) = events.next().await {
        if socket.send(Message::Binary(event.encode_to_vec().into())).await.is_err() {
            return;
        }
    }
}
