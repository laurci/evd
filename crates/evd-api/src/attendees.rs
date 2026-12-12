use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

use evd_proto::v1::attendees_server::Attendees;
use evd_proto::v1::{
    Attendee, AudienceRequest, AudienceResponse, Cohort, Demographics, Gender, MeRequest, Profile, Session,
    SignInRequest, SignOutRequest, SignOutResponse,
};
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use tonic::metadata::MetadataMap;
use tonic::{Request, Response, Status};

use crate::apple::{AppleError, AppleId};
use crate::grpc::{Api, internal};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Invalid {
    DisplayName,
    BirthYear,
    Gender,
    Country,
}

impl fmt::Display for Invalid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::DisplayName => "Use a name between 1 and 40 characters",
            Self::BirthYear => "Enter the year you were born, like 1998",
            Self::Gender => "Unknown gender value",
            Self::Country => "Country must be a two-letter ISO code",
        })
    }
}

impl From<Invalid> for Status {
    fn from(invalid: Invalid) -> Self {
        Status::invalid_argument(invalid.to_string())
    }
}

impl From<AppleError> for Status {
    fn from(error: AppleError) -> Self {
        match error {
            AppleError::Unreachable(error) => {
                tracing::warn!(%error, "could not fetch apple's signing keys");
                Status::unavailable("Apple sign-in is unavailable right now")
            }
            AppleError::Rejected(error) => {
                tracing::warn!(%error, "rejected an apple identity token");
                Status::unauthenticated("Apple sign-in didn't work. Try again.")
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct ValidProfile {
    display_name: String,
    birth_year: Option<u32>,
    gender: Gender,
    country: String,
}

impl TryFrom<Profile> for ValidProfile {
    type Error = Invalid;

    fn try_from(profile: Profile) -> Result<Self, Invalid> {
        let Demographics { birth_year, gender, country } = profile.demographics.unwrap_or_default();
        let display_name = profile.display_name.trim().to_owned();
        if !(1..=40).contains(&display_name.chars().count()) {
            return Err(Invalid::DisplayName);
        }
        if birth_year.is_some_and(|year| !(1900..=current_year()).contains(&year)) {
            return Err(Invalid::BirthYear);
        }
        match country.as_bytes() {
            [] | [b'A'..=b'Z', b'A'..=b'Z'] => {}
            _ => return Err(Invalid::Country),
        }
        let gender = Gender::try_from(gender).map_err(|_| Invalid::Gender)?;
        Ok(Self { display_name, birth_year, gender, country })
    }
}

fn current_year() -> u32 {
    const MEAN_GREGORIAN_YEAR_SECS: u64 = 31_556_952;
    let since_epoch = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    u32::try_from(1970 + since_epoch / MEAN_GREGORIAN_YEAR_SECS).unwrap_or(u32::MAX)
}

fn token_hash(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

fn bearer(metadata: &MetadataMap) -> Option<&str> {
    metadata.get("authorization")?.to_str().ok()?.strip_prefix("Bearer ")
}

async fn authenticate(db: &SqlitePool, metadata: &MetadataMap) -> Result<i64, Status> {
    let signed_out = || Status::unauthenticated("Sign in to continue");
    let token = bearer(metadata).ok_or_else(signed_out)?;
    sqlx::query_scalar(
        "SELECT attendee_id FROM sessions WHERE token_hash = ? AND created_at > datetime('now', '-90 days')",
    )
    .bind(token_hash(token))
    .fetch_optional(db)
    .await
    .map_err(internal)?
    .ok_or_else(signed_out)
}

async fn open_session(db: &SqlitePool, attendee_id: i64) -> Result<Session, Status> {
    let mut secret = [0u8; 32];
    getrandom::fill(&mut secret).map_err(|error| {
        tracing::error!(%error, "no system randomness");
        Status::internal("internal error")
    })?;
    let token: String = secret.iter().map(|byte| format!("{byte:02x}")).collect();
    sqlx::query("INSERT INTO sessions (token_hash, attendee_id) VALUES (?, ?)")
        .bind(token_hash(&token))
        .bind(attendee_id)
        .execute(db)
        .await
        .map_err(internal)?;
    Ok(Session { token, attendee: Some(load(db, attendee_id).await?) })
}

type ProfileRow = (String, Option<u32>, i32, String);

async fn load(db: &SqlitePool, attendee_id: i64) -> Result<Attendee, Status> {
    let row: Option<ProfileRow> =
        sqlx::query_as("SELECT display_name, birth_year, gender, country FROM profiles WHERE attendee_id = ?")
            .bind(attendee_id)
            .fetch_optional(db)
            .await
            .map_err(internal)?;
    let profile = row.map(|(display_name, birth_year, gender, country)| Profile {
        display_name,
        demographics: Some(Demographics { birth_year, gender, country }),
    });
    Ok(Attendee { profile })
}

#[tonic::async_trait]
impl Attendees for Api {
    async fn sign_in(&self, request: Request<SignInRequest>) -> Result<Response<Session>, Status> {
        let AppleId(apple_id) = self.0.apple.verify(&request.into_inner().apple_identity_token).await?;
        let attendee_id = sqlx::query_scalar(
            "INSERT INTO attendees (apple_id) VALUES (?)
             ON CONFLICT (apple_id) DO UPDATE SET apple_id = excluded.apple_id RETURNING id",
        )
        .bind(apple_id)
        .fetch_one(&self.0.db)
        .await
        .map_err(internal)?;
        Ok(Response::new(open_session(&self.0.db, attendee_id).await?))
    }

    async fn sign_out(&self, request: Request<SignOutRequest>) -> Result<Response<SignOutResponse>, Status> {
        if let Some(token) = bearer(request.metadata()) {
            sqlx::query("DELETE FROM sessions WHERE token_hash = ?")
                .bind(token_hash(token))
                .execute(&self.0.db)
                .await
                .map_err(internal)?;
        }
        Ok(Response::new(SignOutResponse {}))
    }

    async fn me(&self, request: Request<MeRequest>) -> Result<Response<Attendee>, Status> {
        let attendee_id = authenticate(&self.0.db, request.metadata()).await?;
        Ok(Response::new(load(&self.0.db, attendee_id).await?))
    }

    async fn save_profile(&self, request: Request<Profile>) -> Result<Response<Attendee>, Status> {
        let attendee_id = authenticate(&self.0.db, request.metadata()).await?;
        let profile = ValidProfile::try_from(request.into_inner())?;
        sqlx::query(
            "INSERT OR REPLACE INTO profiles (attendee_id, display_name, birth_year, gender, country)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(attendee_id)
        .bind(profile.display_name)
        .bind(profile.birth_year)
        .bind(i32::from(profile.gender))
        .bind(profile.country)
        .execute(&self.0.db)
        .await
        .map_err(internal)?;
        Ok(Response::new(load(&self.0.db, attendee_id).await?))
    }

    async fn audience(&self, _: Request<AudienceRequest>) -> Result<Response<AudienceResponse>, Status> {
        let accounts =
            sqlx::query_scalar("SELECT COUNT(*) FROM attendees").fetch_one(&self.0.db).await.map_err(internal)?;
        let rows: Vec<(Option<u32>, i32, String, u32)> =
            sqlx::query_as("SELECT birth_year, gender, country, COUNT(*) FROM profiles GROUP BY 1, 2, 3")
                .fetch_all(&self.0.db)
                .await
                .map_err(internal)?;
        let cohorts = rows
            .into_iter()
            .map(|(birth_year, gender, country, attendees)| Cohort {
                demographics: Some(Demographics { birth_year, gender, country }),
                attendees,
            })
            .collect();
        Ok(Response::new(AudienceResponse { accounts, cohorts }))
    }
}

#[cfg(test)]
mod tests {
    use sqlx::sqlite::SqlitePoolOptions;
    use tonic::Code;

    use super::*;
    use crate::analytics::Analytics;
    use crate::apple::testing::FakeApple;
    use crate::config::Config;
    use crate::state::AppState;

    async fn api(apple: &FakeApple) -> Api {
        let config = Config::from_env().unwrap();
        let db = SqlitePoolOptions::new().max_connections(1).connect("sqlite::memory:").await.unwrap();
        sqlx::migrate!().run(&db).await.unwrap();
        Api(AppState::new(db, Analytics::spawn(&config.clickhouse), config.auth, apple.verifier().await))
    }

    async fn sign_in(api: &Api, apple: &FakeApple, apple_id: &str) -> Session {
        let request = SignInRequest { apple_identity_token: apple.token(apple_id) };
        api.sign_in(Request::new(request)).await.unwrap().into_inner()
    }

    fn signed<T>(token: &str, message: T) -> Request<T> {
        let mut request = Request::new(message);
        request.metadata_mut().insert("authorization", format!("Bearer {token}").parse().unwrap());
        request
    }

    fn profile(name: &str, birth_year: Option<u32>, gender: Gender, country: &str) -> Profile {
        Profile {
            display_name: name.into(),
            demographics: Some(Demographics { birth_year, gender: gender.into(), country: country.into() }),
        }
    }

    #[test]
    fn profiles_reject_bad_fields_and_allow_blanks() {
        let parse = |p: Profile| ValidProfile::try_from(p).map(|p| p.display_name);
        assert_eq!(parse(profile(" Ana ", None, Gender::Unspecified, "")), Ok("Ana".into()));
        assert_eq!(parse(profile("  ", None, Gender::Female, "RO")), Err(Invalid::DisplayName));
        assert_eq!(parse(profile("Ana", Some(98), Gender::Female, "RO")), Err(Invalid::BirthYear));
        assert_eq!(parse(profile("Ana", Some(current_year() + 2), Gender::Female, "RO")), Err(Invalid::BirthYear));
        assert_eq!(parse(profile("Ana", Some(1998), Gender::Female, "Romania")), Err(Invalid::Country));
    }

    #[tokio::test]
    async fn account_lifecycle() {
        let apple = FakeApple::new();
        let api = api(&apple).await;
        let first = sign_in(&api, &apple, "ana").await;
        assert_eq!(first.attendee.unwrap().profile, None);

        let saved = profile("Ana", Some(1998), Gender::Female, "RO");
        api.save_profile(signed(&first.token, saved.clone())).await.unwrap();
        let again = sign_in(&api, &apple, "ana").await;
        assert_eq!(again.attendee.unwrap().profile, Some(saved));
        assert_eq!(sign_in(&api, &apple, "mihai").await.attendee.unwrap().profile, None);

        api.sign_out(signed(&again.token, SignOutRequest {})).await.unwrap();
        assert_eq!(api.me(signed(&again.token, MeRequest {})).await.unwrap_err().code(), Code::Unauthenticated);
        assert!(api.me(signed(&first.token, MeRequest {})).await.is_ok());
    }

    #[tokio::test]
    async fn forged_apple_tokens_create_nothing() {
        let api = api(&FakeApple::new()).await;
        let request = SignInRequest { apple_identity_token: FakeApple::new().token("ana") };
        assert_eq!(api.sign_in(Request::new(request)).await.unwrap_err().code(), Code::Unauthenticated);
        let accounts: u32 = sqlx::query_scalar("SELECT COUNT(*) FROM attendees").fetch_one(&api.0.db).await.unwrap();
        assert_eq!(accounts, 0);
    }

    #[tokio::test]
    async fn expired_and_missing_sessions_are_refused() {
        let apple = FakeApple::new();
        let api = api(&apple).await;
        let token = sign_in(&api, &apple, "ana").await.token;
        sqlx::query("UPDATE sessions SET created_at = datetime('now', '-91 days')").execute(&api.0.db).await.unwrap();
        assert_eq!(api.me(signed(&token, MeRequest {})).await.unwrap_err().code(), Code::Unauthenticated);
        assert_eq!(api.me(Request::new(MeRequest {})).await.unwrap_err().code(), Code::Unauthenticated);
    }

    #[tokio::test]
    async fn audience_groups_profiles_by_demographics() {
        let apple = FakeApple::new();
        let api = api(&apple).await;
        for (apple_id, filled) in [
            ("a", Some(profile("A", Some(1998), Gender::Female, "RO"))),
            ("b", Some(profile("B", Some(1998), Gender::Female, "RO"))),
            ("c", Some(profile("C", None, Gender::Unspecified, ""))),
            ("d", None),
        ] {
            let token = sign_in(&api, &apple, apple_id).await.token;
            if let Some(filled) = filled {
                api.save_profile(signed(&token, filled)).await.unwrap();
            }
        }
        let audience = api.audience(Request::new(AudienceRequest {})).await.unwrap().into_inner();
        assert_eq!(audience.accounts, 4);
        let mut sizes: Vec<_> = audience.cohorts.iter().map(|c| c.attendees).collect();
        sizes.sort_unstable();
        assert_eq!(sizes, [1, 2]);
    }
}
