use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{Query, Request, State};
use axum::http::header::{COOKIE, ORIGIN, SET_COOKIE};
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::middleware::Next;
use axum::response::{AppendHeaders, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use reqwest::Url;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;

use crate::attendees::SessionToken;
use crate::jwt::{self, TokenError};

const CALLBACK_PATH: &str = "/auth/callback";
const PROVIDER_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, PartialEq, Eq)]
pub enum Allowed {
    Email(String),
    Workspace(String),
}

#[derive(Debug, thiserror::Error)]
#[error("{0:?} is neither an email address nor a domain")]
pub struct NotAllowable(String);

impl FromStr for Allowed {
    type Err = NotAllowable;

    fn from_str(raw: &str) -> Result<Self, NotAllowable> {
        let entry = raw.trim().to_lowercase();
        match entry.split_once('@') {
            Some((user, domain)) if !user.is_empty() && domain.contains('.') => Ok(Self::Email(entry)),
            None if entry.contains('.') => Ok(Self::Workspace(entry)),
            _ => Err(NotAllowable(raw.to_owned())),
        }
    }
}

pub struct OidcConfig {
    pub issuer: String,
    pub client_id: String,
    pub client_secret: String,
    pub public_url: Url,
    pub allowed: Vec<Allowed>,
}

pub enum AuthMode {
    Dev,
    Oidc(OidcConfig),
}

#[derive(Debug, PartialEq, Eq, Serialize, sqlx::FromRow)]
struct Organizer {
    email: String,
    name: String,
    #[serde(skip)]
    workspace: Option<String>,
}

#[derive(Debug, thiserror::Error)]
enum LoginError {
    #[error("the login wasn't started in this browser, or too long ago")]
    Stale,
    #[error("the provider can't be reached")]
    Provider(#[from] reqwest::Error),
    #[error("the provider refused the login: {0}")]
    Refused(String),
    #[error(transparent)]
    Token(#[from] TokenError),
    #[error("the identity token is for another login")]
    Nonce,
    #[error("this account isn't on the list of organizers")]
    NotAllowed,
    #[error("no system randomness")]
    Random,
    #[error("database error")]
    Database(#[from] sqlx::Error),
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Problem {
    NotAllowed,
    Failed,
}

impl From<&LoginError> for Problem {
    fn from(error: &LoginError) -> Self {
        match error {
            LoginError::NotAllowed => Self::NotAllowed,
            LoginError::Stale
            | LoginError::Provider(_)
            | LoginError::Refused(_)
            | LoginError::Token(_)
            | LoginError::Nonce
            | LoginError::Random
            | LoginError::Database(_) => Self::Failed,
        }
    }
}

#[derive(Clone, Copy)]
enum Cookie {
    Login,
    Session,
}

impl Cookie {
    // With the __Host- prefix, browsers refuse these cookies from any other site, also one on a neighbouring subdomain.
    const fn name(self) -> &'static str {
        match self {
            Self::Login => "__Host-evd_login",
            Self::Session => "__Host-evd_session",
        }
    }

    const fn lasts(self) -> Duration {
        match self {
            Self::Login => Duration::from_mins(10),
            Self::Session => Duration::from_hours(7 * 24),
        }
    }

    fn set(self, SessionToken(value): &SessionToken) -> String {
        self.header(value, self.lasts())
    }

    fn clear(self) -> String {
        self.header("", Duration::ZERO)
    }

    fn header(self, value: &str, lasts: Duration) -> String {
        let (name, seconds) = (self.name(), lasts.as_secs());
        format!("{name}={value}; Path=/; Max-Age={seconds}; Secure; HttpOnly; SameSite=None")
    }

    fn read(self, headers: &HeaderMap) -> Option<SessionToken> {
        headers
            .get_all(COOKIE)
            .iter()
            .filter_map(|cookies| cookies.to_str().ok())
            .flat_map(|cookies| cookies.split("; "))
            .filter_map(|cookie| cookie.split_once('='))
            .find(|(name, _)| *name == self.name())
            .map(|(_, value)| SessionToken(value.to_owned()))
    }
}

fn digest(parts: &[&str]) -> String {
    URL_SAFE_NO_PAD.encode(parts.iter().fold(Sha256::new(), |hash, part| hash.chain_update(part)).finalize())
}

struct Attempt(SessionToken);

impl Attempt {
    fn state(&self) -> String {
        digest(&["state", self.verifier()])
    }

    fn nonce(&self) -> String {
        digest(&["nonce", self.verifier()])
    }

    fn challenge(&self) -> String {
        digest(&[self.verifier()])
    }

    fn verifier(&self) -> &str {
        &self.0.0
    }
}

#[derive(Deserialize)]
struct Provider {
    authorization_endpoint: String,
    token_endpoint: String,
    jwks_uri: String,
}

#[derive(Deserialize)]
struct Tokens {
    id_token: String,
}

#[derive(Deserialize)]
struct Claims {
    nonce: String,
    email: String,
    #[serde(default)]
    email_verified: bool,
    #[serde(default)]
    name: String,
    #[serde(rename = "hd")]
    workspace: Option<String>,
}

pub struct Oidc {
    config: OidcConfig,
    db: SqlitePool,
    http: reqwest::Client,
}

impl Oidc {
    fn admits(&self, organizer: &Organizer) -> bool {
        self.config.allowed.iter().any(|allowed| match allowed {
            Allowed::Email(email) => *email == organizer.email,
            Allowed::Workspace(domain) => organizer.workspace.as_ref() == Some(domain),
        })
    }

    fn public_url(&self, path: &str) -> Url {
        let home = &self.config.public_url;
        home.join(path).ok().filter(|url| url.origin() == home.origin()).unwrap_or_else(|| home.clone())
    }

    async fn provider(&self) -> reqwest::Result<Provider> {
        let issuer = self.config.issuer.trim_end_matches('/');
        let settings = format!("{issuer}/.well-known/openid-configuration");
        self.http.get(settings).send().await?.error_for_status()?.json().await
    }

    async fn start(&self, return_to: &str) -> Result<(Attempt, Url), LoginError> {
        let provider = self.provider().await?;
        let attempt = Attempt(SessionToken::new().map_err(|_| LoginError::Random)?);
        let request = self.http.get(provider.authorization_endpoint).query(&[
            ("response_type", "code"),
            ("client_id", &self.config.client_id),
            ("redirect_uri", self.public_url(CALLBACK_PATH).as_str()),
            ("scope", "openid email profile"),
            ("state", &format!("{}.{}", attempt.state(), self.public_url(return_to))),
            ("nonce", &attempt.nonce()),
            ("code_challenge", &attempt.challenge()),
            ("code_challenge_method", "S256"),
            ("prompt", "select_account"),
        ]);
        Ok((attempt, request.build()?.url().clone()))
    }

    async fn finish(&self, attempt: &Attempt, code: &str, state: &str) -> Result<(SessionToken, Url), LoginError> {
        let (state, return_to) = state.split_once('.').ok_or(LoginError::Stale)?;
        (state == attempt.state()).ok_or(LoginError::Stale)?;
        let provider = self.provider().await?;
        let reply = self
            .http
            .post(provider.token_endpoint)
            .form(&[
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", self.public_url(CALLBACK_PATH).as_str()),
                ("client_id", &self.config.client_id),
                ("client_secret", &self.config.client_secret),
                ("code_verifier", attempt.verifier()),
            ])
            .send()
            .await?;
        if reply.status().is_client_error() {
            return Err(LoginError::Refused(reply.text().await?));
        }
        let Tokens { id_token } = reply.error_for_status()?.json().await?;

        let mut validation = jwt::issued_by(&self.config.issuer);
        validation.set_audience(&[&self.config.client_id]);
        let claims: Claims = jwt::verify(&self.http, &provider.jwks_uri, &id_token, &validation).await?;
        (claims.nonce == attempt.nonce()).ok_or(LoginError::Nonce)?;
        let organizer =
            Organizer { email: claims.email.to_lowercase(), name: claims.name, workspace: claims.workspace };
        (claims.email_verified && self.admits(&organizer)).ok_or(LoginError::NotAllowed)?;
        Ok((self.open_session(&organizer).await?, self.public_url(return_to)))
    }

    async fn open_session(&self, organizer: &Organizer) -> Result<SessionToken, LoginError> {
        let token = SessionToken::new().map_err(|_| LoginError::Random)?;
        sqlx::query("DELETE FROM organizer_sessions WHERE created_at <= datetime('now', '-' || ? || ' seconds')")
            .bind(Cookie::Session.lasts().as_secs().cast_signed())
            .execute(&self.db)
            .await?;
        sqlx::query("INSERT INTO organizer_sessions (token_hash, email, name, workspace) VALUES (?, ?, ?, ?)")
            .bind(token.hash())
            .bind(&organizer.email)
            .bind(&organizer.name)
            .bind(&organizer.workspace)
            .execute(&self.db)
            .await?;
        Ok(token)
    }

    /// Browsers send the cookies along from any site, so this is what keeps other sites from using them.
    fn is_from_elsewhere(&self, headers: &HeaderMap) -> bool {
        let home = self.config.public_url.origin().ascii_serialization();
        headers.get(ORIGIN).is_some_and(|origin| origin.as_bytes() != home.as_bytes())
    }

    async fn signed_in(&self, headers: &HeaderMap) -> sqlx::Result<Option<Organizer>> {
        if self.is_from_elsewhere(headers) {
            return Ok(None);
        }
        let Some(token) = Cookie::Session.read(headers) else { return Ok(None) };
        let organizer: Option<Organizer> = sqlx::query_as(
            "SELECT email, name, workspace FROM organizer_sessions
             WHERE token_hash = ? AND created_at > datetime('now', '-' || ? || ' seconds')",
        )
        .bind(token.hash())
        .bind(Cookie::Session.lasts().as_secs().cast_signed())
        .fetch_optional(&self.db)
        .await?;
        Ok(organizer.filter(|organizer| self.admits(organizer)))
    }

    async fn sign_out(&self, headers: &HeaderMap) -> sqlx::Result<()> {
        if let Some(token) = Cookie::Session.read(headers) {
            sqlx::query("DELETE FROM organizer_sessions WHERE token_hash = ?")
                .bind(token.hash())
                .execute(&self.db)
                .await?;
        }
        Ok(())
    }

    fn explain(&self, error: LoginError) -> Response {
        let problem = Problem::from(&error);
        tracing::warn!(error = format!("{:#}", anyhow::Error::new(error)), "organizer login failed");
        let home = self.http.get(self.config.public_url.clone()).query(&[("sign_in", problem)]).build();
        let url = home.map_or_else(|_| self.config.public_url.clone(), |request| request.url().clone());
        (AppendHeaders([(SET_COOKIE, Cookie::Login.clear())]), Redirect::to(url.as_str())).into_response()
    }
}

#[derive(Clone)]
pub enum Organizers {
    Anyone,
    Oidc(Arc<Oidc>),
}

impl Organizers {
    pub fn new(auth: AuthMode, db: SqlitePool) -> reqwest::Result<Self> {
        match auth {
            AuthMode::Dev => Ok(Self::Anyone),
            AuthMode::Oidc(config) => {
                let http = reqwest::Client::builder().timeout(PROVIDER_TIMEOUT).build()?;
                Ok(Self::Oidc(Arc::new(Oidc { config, db, http })))
            }
        }
    }

    async fn signed_in(&self, headers: &HeaderMap) -> Result<Option<Organizer>, StatusCode> {
        match self {
            Self::Anyone => {
                Ok(Some(Organizer { email: "dev@localhost".into(), name: "Developer".into(), workspace: None }))
            }
            Self::Oidc(oidc) => oidc.signed_in(headers).await.map_err(database_error),
        }
    }
}

pub(crate) fn database_error(error: sqlx::Error) -> StatusCode {
    tracing::error!(%error, "database error");
    StatusCode::INTERNAL_SERVER_ERROR
}

enum Caller {
    App,
    Organizer,
}

impl From<&Uri> for Caller {
    fn from(uri: &Uri) -> Self {
        match uri.path().strip_prefix("/evd.v1.").and_then(|call| call.split_once('/')) {
            Some(
                ("Terminal" | "AttendeeGroups", _)
                | (
                    "Attendees",
                    "SignIn" | "SignOut" | "Me" | "Watch" | "SaveProfile" | "SavePhoto" | "Photo" | "Schedule"
                    | "MarkInterested" | "UnmarkInterested" | "Stories" | "Wrapped" | "Wallet" | "TopUp",
                )
                | ("Bracelets", "Pair")
                | ("Places", "List"),
            ) => Self::App,
            _ => Self::Organizer,
        }
    }
}

pub async fn guard(State(organizers): State<Organizers>, request: Request, next: Next) -> Result<Response, StatusCode> {
    match Caller::from(request.uri()) {
        Caller::App => {}
        Caller::Organizer => {
            organizers.signed_in(request.headers()).await?.ok_or(StatusCode::UNAUTHORIZED)?;
        }
    }
    Ok(next.run(request).await)
}

pub fn routes(organizers: Organizers) -> Router {
    Router::new()
        .route("/auth/me", get(me))
        .route("/auth/login", get(login))
        .route(CALLBACK_PATH, get(callback))
        .route("/auth/logout", post(logout))
        .with_state(organizers)
}

async fn me(State(organizers): State<Organizers>, headers: HeaderMap) -> Result<Json<Organizer>, StatusCode> {
    organizers.signed_in(&headers).await?.map(Json).ok_or(StatusCode::UNAUTHORIZED)
}

#[derive(Deserialize)]
struct Login {
    #[serde(default)]
    return_to: String,
}

async fn login(State(organizers): State<Organizers>, Query(Login { return_to }): Query<Login>) -> Response {
    let Organizers::Oidc(oidc) = organizers else { return Redirect::to("/").into_response() };
    match oidc.start(&return_to).await {
        Ok((Attempt(secret), url)) => {
            (AppendHeaders([(SET_COOKIE, Cookie::Login.set(&secret))]), Redirect::to(url.as_str())).into_response()
        }
        Err(error) => oidc.explain(error),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Refusal {
    AccessDenied,
    #[serde(untagged)]
    Other(String),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Answer {
    Granted { code: String, state: String },
    Refused { error: Refusal },
}

async fn callback(State(organizers): State<Organizers>, headers: HeaderMap, Query(answer): Query<Answer>) -> Response {
    let Organizers::Oidc(oidc) = organizers else { return Redirect::to("/").into_response() };
    let (code, state) = match answer {
        Answer::Granted { code, state } => (code, state),
        Answer::Refused { error: Refusal::AccessDenied } => return Redirect::to("/").into_response(),
        Answer::Refused { error: Refusal::Other(error) } => return oidc.explain(LoginError::Refused(error)),
    };
    let Some(attempt) = Cookie::Login.read(&headers).map(Attempt) else { return oidc.explain(LoginError::Stale) };
    match oidc.finish(&attempt, &code, &state).await {
        Ok((token, url)) => {
            let cookies = [(SET_COOKIE, Cookie::Login.clear()), (SET_COOKIE, Cookie::Session.set(&token))];
            (AppendHeaders(cookies), Redirect::to(url.as_str())).into_response()
        }
        Err(error) => oidc.explain(error),
    }
}

async fn logout(State(organizers): State<Organizers>, headers: HeaderMap) -> Result<Response, StatusCode> {
    if let Organizers::Oidc(oidc) = &organizers {
        (!oidc.is_from_elsewhere(&headers)).ok_or(StatusCode::FORBIDDEN)?;
        oidc.sign_out(&headers).await.map_err(database_error)?;
    }
    Ok((StatusCode::NO_CONTENT, AppendHeaders([(SET_COOKIE, Cookie::Session.clear())])).into_response())
}

#[cfg(test)]
mod tests {
    use axum::Form;
    use axum::http::header::LOCATION;
    use serde_json::{Value, json};

    use super::*;
    use crate::analytics::Analytics;
    use crate::apple::Apple;
    use crate::config::Database;
    use crate::demo::FIRST;
    use crate::festivals::FestivalId;
    use crate::history::SimulatedHistory;
    use crate::jwt::testing::{Signer, now, serve};
    use crate::state::AppState;
    use crate::web;

    const HOME: &str = "https://evd.example.com";
    const CLIENT: &str = "dashboard";

    async fn provider(signer: Signer) -> String {
        let keys = signer.keys();
        let token = async move |Form(form): Form<Value>| {
            let mut claims: Value = serde_json::from_str(form["code"].as_str().unwrap()).unwrap();
            (digest(&[form["code_verifier"].as_str().unwrap()]) == claims["challenge"])
                .ok_or(StatusCode::BAD_REQUEST)?;
            claims["exp"] = (now() + 600).into();
            Ok::<_, StatusCode>(Json(json!({ "id_token": signer.sign(&claims) })))
        };
        let settings = async |headers: HeaderMap| {
            let issuer = format!("http://{}", headers["host"].to_str().unwrap());
            Json(json!({
                "authorization_endpoint": format!("{issuer}/authorize"),
                "token_endpoint": format!("{issuer}/token"),
                "jwks_uri": format!("{issuer}/keys"),
            }))
        };
        let router = Router::new()
            .route("/.well-known/openid-configuration", get(settings))
            .route("/keys", get(async || Json(keys)))
            .route("/token", post(token));
        serve(router).await
    }

    struct Dashboard {
        url: String,
        issuer: String,
        http: reqwest::Client,
    }

    impl Dashboard {
        async fn open(allowed: &str) -> Self {
            let issuer = provider(Signer::new()).await;
            let config = OidcConfig {
                issuer: issuer.clone(),
                client_id: CLIENT.into(),
                client_secret: "secret".into(),
                public_url: HOME.parse().unwrap(),
                allowed: allowed.split(',').map(|entry| entry.parse().unwrap()).collect(),
            };
            let state = async || {
                let analytics = Analytics::Simulated(SimulatedHistory::new(FIRST));
                AppState::new(Database::Demo.open().await.unwrap(), analytics, Apple::default(), Default::default())
            };
            let state = (state().await, state().await);
            let organizers = Organizers::new(AuthMode::Oidc(config), state.0.db.clone()).unwrap();
            let router = web::router(state.0, vec![(FestivalId(2), state.1)], organizers, "nowhere".as_ref());
            let http = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().unwrap();
            Self { url: serve(router).await, issuer, http }
        }

        async fn get(&self, path: &str, cookie: &str) -> reqwest::Response {
            self.http.get(format!("{}{path}", self.url)).header(COOKIE, cookie).send().await.unwrap()
        }

        async fn call(&self, call: &str, cookie: &str, origin: &str) -> StatusCode {
            let request = self.http.post(format!("{}{call}", self.url)).header(COOKIE, cookie).header(ORIGIN, origin);
            let request = request.header("content-type", "application/grpc-web+proto").body(vec![0; 5]);
            request.send().await.unwrap().status()
        }

        async fn start(&self, return_to: &str) -> Started {
            let reply = self.get(&format!("/auth/login?return_to={return_to}"), "").await;
            let url: Url = location(&reply).parse().unwrap();
            let param = |name| url.query_pairs().find(|(key, _)| key == name).unwrap().1.into_owned();
            let claims = json!({
                "iss": self.issuer, "aud": CLIENT, "sub": "1", "name": "Ana",
                "nonce": param("nonce"), "challenge": param("code_challenge"),
            });
            Started { cookie: cookie(&reply, Cookie::Login), state: param("state"), claims }
        }

        async fn finish(&self, Started { cookie, state, claims }: &Started) -> reqwest::Response {
            let query = [("code", claims.to_string()), ("state", state.clone())];
            let request = self.http.get(format!("{}{CALLBACK_PATH}", self.url)).query(&query);
            request.header(COOKIE, cookie).send().await.unwrap()
        }

        async fn sign_in(&self, person: Value) -> reqwest::Response {
            self.finish(&self.start("/").await.with(person)).await
        }
    }

    struct Started {
        cookie: String,
        state: String,
        claims: Value,
    }

    impl Started {
        fn with(mut self, person: Value) -> Self {
            self.claims.as_object_mut().unwrap().extend(person.as_object().unwrap().clone());
            self
        }
    }

    fn location(reply: &reqwest::Response) -> &str {
        reply.headers()[LOCATION].to_str().unwrap()
    }

    fn cookie(reply: &reqwest::Response, cookie: Cookie) -> String {
        let set = reply.headers().get_all(SET_COOKIE).iter().map(|set| set.to_str().unwrap());
        set.filter_map(|set| set.split(';').next()).find(|set| set.starts_with(cookie.name())).unwrap_or("").to_owned()
    }

    fn ana() -> Value {
        json!({ "email": "Ana@example.com", "email_verified": true })
    }

    #[tokio::test]
    async fn only_the_listed_people_get_in() {
        let dashboard = Dashboard::open("ana@Example.com, festival.org").await;
        for person in [ana(), json!({ "email": "vlad@festival.org", "email_verified": true, "hd": "festival.org" })] {
            let reply = dashboard.sign_in(person.clone()).await;
            assert_eq!(location(&reply), format!("{HOME}/"), "{person}");
            let me = dashboard.get("/auth/me", &cookie(&reply, Cookie::Session)).await;
            let email = person["email"].as_str().unwrap().to_lowercase();
            assert_eq!(me.json::<Value>().await.unwrap(), json!({ "email": email, "name": "Ana" }));
        }
        for person in [
            json!({ "email": "vlad@example.com", "email_verified": true, "hd": "example.com" }),
            json!({ "email": "ana@example.com", "email_verified": false }),
            json!({ "email": "ana@example.com" }),
            json!({ "email": "vlad@festival.org", "email_verified": true }),
        ] {
            let reply = dashboard.sign_in(person.clone()).await;
            assert_eq!(location(&reply), format!("{HOME}/?sign_in=not-allowed"), "{person}");
            assert_eq!(cookie(&reply, Cookie::Session), "", "{person}");
        }
    }

    #[tokio::test]
    async fn a_login_only_counts_where_it_was_started_and_for_this_dashboard() {
        let dashboard = Dashboard::open("ana@example.com").await;
        let failed = format!("{HOME}/?sign_in=failed");
        let started = async || dashboard.start("/").await.with(ana());
        for (why, login) in [
            ("no cookie", Started { cookie: String::new(), ..started().await }),
            ("another browser's cookie", Started { cookie: started().await.cookie, ..started().await }),
            ("another login's token", started().await.with(json!({ "nonce": "another" }))),
            ("another app's token", started().await.with(json!({ "aud": "another" }))),
            ("another provider's token", started().await.with(json!({ "iss": "https://example.com" }))),
            ("refused by the provider", started().await.with(json!({ "challenge": "another" }))),
        ] {
            let reply = dashboard.finish(&login).await;
            assert_eq!(location(&reply), failed, "{why}");
            assert_eq!(cookie(&reply, Cookie::Session), "", "{why}");
        }
        assert_eq!(location(&dashboard.get("/auth/callback?error=server_error", "").await), failed);
        assert_eq!(location(&dashboard.get("/auth/callback?error=access_denied", "").await), "/");
    }

    #[tokio::test]
    async fn only_organizers_reach_the_dashboards_calls_and_the_apps_keep_theirs() {
        let dashboard = Dashboard::open("ana@example.com").await;
        let session = cookie(&dashboard.sign_in(ana()).await, Cookie::Session);
        for call in [
            "/evd.v1.Attendees/Audience",
            "/evd.v1.Attendees/List",
            "/evd.v1.Bracelets/List",
            "/evd.v1.Bracelets/Unpair",
            "/evd.v1.Festivals/List",
            "/evd.v1.Festivals/Delete",
            "/evd.v1.Groups/List",
            "/evd.v1.Messaging/Subscribe",
            "/evd.v1.Payments/ListMerchants",
            "/evd.v1.Places/Clear",
            "/evd.v1.Schedule/List",
            "/evd.v1.Schedule/Replace",
            "/demo/2/evd.v1.Bracelets/List",
        ] {
            assert_eq!(dashboard.call(call, "", HOME).await, StatusCode::UNAUTHORIZED, "{call}");
            let stolen = dashboard.call(call, &session, "https://evil.example.com").await;
            assert_eq!(stolen, StatusCode::UNAUTHORIZED, "{call}");
            assert_eq!(dashboard.call(call, &session, HOME).await, StatusCode::OK, "{call}");
        }
        for path in ["/ws?festival=1", "/demo/2/ws?festival=1", "/photos/1", "/demo/2/photos/1", "/auth/me"] {
            assert_eq!(dashboard.get(path, "").await.status(), StatusCode::UNAUTHORIZED, "{path}");
            assert_ne!(dashboard.get(path, &session).await.status(), StatusCode::UNAUTHORIZED, "{path}");
        }
        for call in [
            "/evd.v1.Attendees/SignIn",
            "/evd.v1.Attendees/Me",
            "/evd.v1.Attendees/Watch",
            "/evd.v1.Attendees/Schedule",
            "/evd.v1.Attendees/Wallet",
            "/evd.v1.Attendees/TopUp",
            "/evd.v1.Attendees/SavePhoto",
            "/evd.v1.Attendees/Photo",
            "/evd.v1.AttendeeGroups/List",
            "/evd.v1.Bracelets/Pair",
            "/evd.v1.Places/List",
            "/evd.v1.Terminal/LinkTerminal",
            "/evd.v1.Terminal/CreateCharge",
        ] {
            assert_eq!(dashboard.call(call, "", HOME).await, StatusCode::OK, "{call}");
        }

        let elsewhere = dashboard.call("/auth/logout", &session, "https://evil.example.com").await;
        assert_eq!(elsewhere, StatusCode::FORBIDDEN);
        assert_eq!(dashboard.get("/auth/me", &session).await.status(), StatusCode::OK);

        let signed_out = dashboard.http.post(format!("{}/auth/logout", dashboard.url)).header(COOKIE, &session);
        assert_eq!(signed_out.send().await.unwrap().status(), StatusCode::NO_CONTENT);
        assert_eq!(dashboard.get("/auth/me", &session).await.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn people_return_to_the_page_they_came_for_but_never_to_another_site() {
        let dashboard = Dashboard::open("ana@example.com").await;
        for (asked, opened) in [
            ("/users/E6:D0%3Fa=b", "/users/E6:D0?a=b"),
            ("https://evil.example.com/", "/"),
            ("//evil.example.com/", "/"),
            ("/%5Cevil.example.com/", "/"),
            ("/.//evil.example.com/", "//evil.example.com/"),
            ("javascript:alert(1)", "/"),
            ("", "/"),
        ] {
            let reply = dashboard.finish(&dashboard.start(asked).await.with(ana())).await;
            assert_eq!(location(&reply), format!("{HOME}{opened}"), "{asked}");
        }
    }

    #[test]
    fn the_list_takes_addresses_and_domains() {
        let parse = |raw: &str| raw.parse::<Allowed>().ok();
        assert_eq!(parse(" Ana@Example.com "), Some(Allowed::Email("ana@example.com".into())));
        assert_eq!(parse("Festival.org"), Some(Allowed::Workspace("festival.org".into())));
        for wrong in ["", "ana", "@festival.org", "ana@", "ana@festival"] {
            assert_eq!(parse(wrong), None, "{wrong}");
        }
    }
}
