use std::path::Path;
use std::pin::pin;
use std::sync::Arc;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::http::header::{CACHE_CONTROL, HeaderValue, X_CONTENT_TYPE_OPTIONS};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Router, middleware};
use futures::StreamExt;
use prost::Message as _;
use serde::Deserialize;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::set_header::SetResponseHeaderLayer;
use tower_http::trace::TraceLayer;

use crate::festivals::FestivalId;
use crate::groups;
use crate::grpc;
use crate::live::Live;
use crate::organizers::{self, Organizers};
use crate::state::AppState;
use crate::{media, photos};

pub fn router(
    state: AppState,
    demos: Vec<(FestivalId, AppState)>,
    organizers: Organizers,
    dashboard_dir: &Path,
) -> Router {
    let dashboard = ServeDir::new(dashboard_dir).fallback(ServeFile::new(dashboard_dir.join("index.html")));
    let api = |state| api(state).route_layer(middleware::from_fn_with_state(organizers.clone(), organizers::guard));
    let invites = Router::new().route("/join/{app}/{code}", get(groups::invite_page)).with_state(state.db.clone());
    let uploads = uploads(&state);
    let installation = organizers::routes(organizers.clone()).merge(invites).merge(uploads).merge(api(state));
    demos
        .into_iter()
        .fold(installation, |app, (FestivalId(festival), demo)| app.nest(&format!("/demo/{festival}"), api(demo)))
        .fallback_service(dashboard)
        .layer(TraceLayer::new_for_http())
}

/// A path always stands for the same file, and only whoever may see it is told the path.
fn uploads(state: &AppState) -> Router {
    let header = |name, value| SetResponseHeaderLayer::overriding(name, HeaderValue::from_static(value));
    Router::new()
        .nest_service(media::PATH, ServeDir::new(&state.media_dir).append_index_html_on_directories(false))
        .layer(header(CACHE_CONTROL, "private, max-age=86400, immutable"))
        .layer(header(X_CONTENT_TYPE_OPTIONS, "nosniff"))
}

fn api(state: AppState) -> Router {
    Router::new()
        .route("/ws", get(events_ws))
        .route("/photos/{id}", get(photos::show))
        .with_state(state.clone())
        .merge(grpc::routes(state))
}

#[derive(Deserialize)]
struct Watched {
    festival: u32,
}

async fn events_ws(
    State(state): State<AppState>,
    Query(Watched { festival }): Query<Watched>,
    upgrade: WebSocketUpgrade,
) -> Response {
    match state.find_live(FestivalId(festival)).await {
        Ok(Some(live)) => upgrade.on_upgrade(move |socket| forward_events(socket, live)),
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(error) => {
            tracing::error!(%error, "database error");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

async fn forward_events(mut socket: WebSocket, live: Arc<Live>) {
    let mut events = pin!(live.subscribe());
    while let Some(event) = events.next().await {
        if socket.send(Message::Binary(event.encode_to_vec().into())).await.is_err() {
            return;
        }
    }
}
