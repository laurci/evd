use std::collections::HashMap;
use std::str::FromStr;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use evd_proto::v1::attendees_server::Attendees;
use evd_proto::v1::{
    Attendee, AttendeeSchedule, AttendeeScheduleRequest, AttendeeStories, AttendeeStoriesRequest, AttendeeWallet,
    AudienceRequest, AudienceResponse, Bracelet, Cohort, Demographics, FestivalLook, Gender, ListAttendeesRequest,
    ListAttendeesResponse, MarkInterestedRequest, MeRequest, PairRequest, Person, PhotoRequest, PhotoResponse, Profile,
    SavePhotoRequest, ScheduledPerformance, Session, SignInRequest, SignOutRequest, SignOutResponse, Subject,
    TopUpPayment, TopUpRequest, UnmarkInterestedRequest, WalletRequest, WornBracelet, WrappedRequest, WrappedResponse,
};
use futures::{StreamExt, stream};
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use tokio::sync::broadcast::error::RecvError;
use tokio::time::interval;
use tonic::codegen::BoxStream;
use tonic::metadata::MetadataMap;
use tonic::{Request, Response, Status};

use crate::apple::SignIn;
use crate::festivals::{AppId, FestivalId};
use crate::grpc::{Api, internal, parse_bracelet};
use crate::jwt::TokenError;
use crate::photos::{self, Photo};
use crate::state::AppState;
use crate::{outbox, payments, schedule, stories, top_ups, wrapped};

// Sending is also how the API finds out that a phone is gone.
const WATCH_INTERVAL: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InvalidProfile {
    DisplayName,
    BirthYear,
    Gender,
    Country,
}

impl InvalidProfile {
    const fn user_message(self) -> &'static str {
        match self {
            Self::DisplayName => "Use a name between 1 and 40 characters",
            Self::BirthYear => "Enter the year you were born, like 1998",
            Self::Gender => "Unknown gender value",
            Self::Country => "Country must be a two-letter ISO code",
        }
    }
}

impl From<InvalidProfile> for Status {
    fn from(invalid: InvalidProfile) -> Self {
        Status::invalid_argument(invalid.user_message())
    }
}

#[derive(Debug, PartialEq, Eq, sqlx::Type)]
#[sqlx(transparent)]
struct DisplayName(String);

impl FromStr for DisplayName {
    type Err = InvalidProfile;

    fn from_str(raw: &str) -> Result<Self, InvalidProfile> {
        let name = raw.trim();
        (1..=40).contains(&name.chars().count()).ok_or(InvalidProfile::DisplayName)?;
        Ok(Self(name.to_owned()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, sqlx::Type)]
#[sqlx(transparent)]
struct BirthYear(u32);

impl TryFrom<u32> for BirthYear {
    type Error = InvalidProfile;

    fn try_from(year: u32) -> Result<Self, InvalidProfile> {
        (1900..=current_year()).contains(&year).ok_or(InvalidProfile::BirthYear)?;
        Ok(Self(year))
    }
}

#[derive(Debug, PartialEq, Eq)]
struct CountryCode(String);

impl FromStr for CountryCode {
    type Err = InvalidProfile;

    fn from_str(raw: &str) -> Result<Self, InvalidProfile> {
        match raw.as_bytes() {
            [b'A'..=b'Z', b'A'..=b'Z'] => Ok(Self(raw.to_owned())),
            _ => Err(InvalidProfile::Country),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct ValidProfile {
    display_name: DisplayName,
    birth_year: Option<BirthYear>,
    gender: Gender,
    country: Option<CountryCode>,
}

impl TryFrom<Profile> for ValidProfile {
    type Error = InvalidProfile;

    fn try_from(profile: Profile) -> Result<Self, InvalidProfile> {
        let Demographics { birth_year, gender, country } = profile.demographics.unwrap_or_default();
        Ok(Self {
            display_name: profile.display_name.parse()?,
            birth_year: birth_year.map(BirthYear::try_from).transpose()?,
            gender: Gender::try_from(gender).map_err(|_| InvalidProfile::Gender)?,
            country: (!country.is_empty()).then(|| country.parse()).transpose()?,
        })
    }
}

pub(crate) fn current_year() -> u32 {
    const MEAN_GREGORIAN_YEAR_SECS: u64 = 31_556_952;
    let since_epoch = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    u32::try_from(1970 + since_epoch / MEAN_GREGORIAN_YEAR_SECS).unwrap_or(u32::MAX)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, sqlx::Type)]
#[sqlx(transparent)]
pub(crate) struct AttendeeId(u32);

impl AttendeeId {
    pub(crate) const fn public(self) -> u32 {
        self.0
    }
}

impl From<evd_protocol::AttendeeId> for AttendeeId {
    fn from(evd_protocol::AttendeeId(id): evd_protocol::AttendeeId) -> Self {
        Self(id)
    }
}

pub(crate) struct SessionToken(pub(crate) String);

impl SessionToken {
    pub(crate) fn new() -> Result<Self, Status> {
        Self::generate().map_err(|error| {
            tracing::error!(%error, "no system randomness");
            Status::internal("internal error")
        })
    }

    fn generate() -> Result<Self, getrandom::Error> {
        let mut halves = [[0u8; 16]; 2];
        getrandom::fill(halves.as_flattened_mut())?;
        let [a, b] = halves.map(u128::from_be_bytes);
        Ok(Self(format!("{a:032x}{b:032x}")))
    }

    pub(crate) fn from_metadata(metadata: &MetadataMap) -> Option<Self> {
        let token = metadata.get("authorization")?.to_str().ok()?.strip_prefix("Bearer ")?;
        Some(Self(token.to_owned()))
    }

    pub(crate) fn hash(&self) -> Vec<u8> {
        Sha256::digest(self.0.as_bytes()).to_vec()
    }
}

fn sign_in_failed(error: TokenError) -> Status {
    let status = match error {
        TokenError::Keys(_) => Status::unavailable("Apple sign-in is unavailable right now"),
        TokenError::Token(_) => Status::unauthenticated("Apple sign-in didn't work. Try again."),
    };
    tracing::warn!(error = format!("{:#}", anyhow::Error::new(error)), "apple sign-in failed");
    status
}

pub(crate) async fn authenticate(db: &SqlitePool, metadata: &MetadataMap) -> Result<AttendeeId, Status> {
    let signed_out = || Status::unauthenticated("Sign in to continue");
    let token = SessionToken::from_metadata(metadata).ok_or_else(signed_out)?;
    sqlx::query_scalar(
        "SELECT attendee_id FROM sessions WHERE token_hash = ? AND created_at > datetime('now', '-90 days')",
    )
    .bind(token.hash())
    .fetch_optional(db)
    .await
    .map_err(internal)?
    .ok_or_else(signed_out)
}

async fn open_session(db: &SqlitePool, attendee_id: AttendeeId) -> Result<Session, Status> {
    let token = SessionToken::new()?;
    sqlx::query("INSERT INTO sessions (token_hash, attendee_id) VALUES (?, ?)")
        .bind(token.hash())
        .bind(attendee_id)
        .execute(db)
        .await
        .map_err(internal)?;
    Ok(Session { token: token.0, attendee: Some(load(db, attendee_id).await?) })
}

fn no_festival(AppId(app): AppId) -> Status {
    tracing::warn!(app, "sign-in from an app that belongs to no event");
    Status::failed_precondition(format!("{app} doesn't belong to an event yet. Add it in the event's settings."))
}

type ProfileRow = (String, Option<u32>, i32, String);

async fn load(db: &SqlitePool, attendee_id: AttendeeId) -> Result<Attendee, Status> {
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
    let photo_id = sqlx::query_scalar("SELECT id FROM photos WHERE attendee_id = ?")
        .bind(attendee_id)
        .fetch_optional(db)
        .await
        .map_err(internal)?;
    let (name, primary_color, highlight_color) = sqlx::query_as(
        "SELECT name, primary_color, highlight_color FROM festivals JOIN attendees ON festival_id = festivals.id
         WHERE attendees.id = ?",
    )
    .bind(attendee_id)
    .fetch_one(db)
    .await
    .map_err(internal)?;
    let bracelets =
        sqlx::query_scalar("SELECT id FROM bracelets WHERE attendee_id = ? ORDER BY paired_at DESC, rowid DESC")
            .bind(attendee_id)
            .fetch_all(db)
            .await
            .map_err(internal)?;
    let festival = Some(FestivalLook { name, primary_color, highlight_color });
    Ok(Attendee { profile, photo_id, festival, bracelets })
}

pub(crate) async fn pair(state: &AppState, request: Request<PairRequest>) -> Result<Bracelet, Status> {
    let db = &state.db;
    let attendee_id = authenticate(db, request.metadata()).await?;
    let bracelet = parse_bracelet(&request.into_inner().id)?;
    let (festival, display_name, birth_year, gender, country): (FestivalId, String, Option<u32>, i32, String) =
        sqlx::query_as(
            "SELECT festival_id, display_name, birth_year, gender, country
             FROM profiles JOIN attendees ON attendees.id = attendee_id WHERE attendee_id = ?",
        )
        .bind(attendee_id)
        .fetch_optional(db)
        .await
        .map_err(internal)?
        .ok_or_else(|| Status::failed_precondition("Finish your profile before pairing a bracelet"))?;
    let paired: Option<String> = sqlx::query_scalar(
        "INSERT INTO bracelets (festival_id, id, display_name, birth_year, gender, country, attendee_id)
         VALUES (?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (festival_id, id) DO UPDATE SET display_name = excluded.display_name, birth_year = excluded.birth_year,
             gender = excluded.gender, country = excluded.country, attendee_id = excluded.attendee_id,
             paired_at = CURRENT_TIMESTAMP
         WHERE bracelets.attendee_id IS NULL OR bracelets.attendee_id = excluded.attendee_id
         RETURNING id",
    )
    .bind(festival)
    .bind(bracelet.to_string())
    .bind(&display_name)
    .bind(birth_year)
    .bind(gender)
    .bind(&country)
    .bind(attendee_id)
    .fetch_optional(db)
    .await
    .map_err(internal)?;
    paired.ok_or_else(|| Status::already_exists("This bracelet is already paired to someone else"))?;
    tracing::info!(festival = festival.0, %bracelet, "bracelet paired");
    state.outbox.push(festival, bracelet, state.next_message_id(), outbox::paired(&display_name));
    state.changed(festival, &[Subject::Bracelets, Subject::Groups]);
    state.attendee_changed(attendee_id);
    Ok(Bracelet {
        id: bracelet.to_string(),
        display_name,
        demographics: Some(Demographics { birth_year, gender, country }),
        ..Default::default()
    })
}

#[tonic::async_trait]
impl Attendees for Api {
    async fn sign_in(&self, request: Request<SignInRequest>) -> Result<Response<Session>, Status> {
        let token = request.into_inner().apple_identity_token;
        let SignIn { person, app } = self.0.apple.verify(&token).await.map_err(sign_in_failed)?;
        let festival: FestivalId = sqlx::query_scalar("SELECT festival_id FROM festival_apps WHERE bundle_id = ?")
            .bind(&app)
            .fetch_optional(&self.0.db)
            .await
            .map_err(internal)?
            .ok_or_else(|| no_festival(app))?;
        let attendee_id = sqlx::query_scalar(
            "INSERT INTO attendees (festival_id, apple_id) VALUES (?, ?)
             ON CONFLICT (festival_id, apple_id) DO UPDATE SET apple_id = excluded.apple_id RETURNING id",
        )
        .bind(festival)
        .bind(person)
        .fetch_one(&self.0.db)
        .await
        .map_err(internal)?;
        self.0.changed(festival, &[Subject::Attendees]);
        Ok(Response::new(open_session(&self.0.db, attendee_id).await?))
    }

    async fn sign_out(&self, request: Request<SignOutRequest>) -> Result<Response<SignOutResponse>, Status> {
        if let Some(token) = SessionToken::from_metadata(request.metadata()) {
            sqlx::query("DELETE FROM sessions WHERE token_hash = ?")
                .bind(token.hash())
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

    async fn watch(&self, request: Request<MeRequest>) -> Result<Response<BoxStream<Attendee>>, Status> {
        let changed = self.0.changed_attendees.subscribe();
        let attendee_id = authenticate(&self.0.db, request.metadata()).await?;
        let updates = stream::unfold((changed, interval(WATCH_INTERVAL)), move |(mut changed, mut again)| async move {
            loop {
                tokio::select! {
                    _ = again.tick() => return Some(((), (changed, again))),
                    change = changed.recv() => match change {
                        Ok(other) if other != attendee_id => {}
                        Ok(_) | Err(RecvError::Lagged(_)) => return Some(((), (changed, again))),
                        Err(RecvError::Closed) => return None,
                    },
                }
            }
        });
        let db = self.0.db.clone();
        let metadata = request.into_parts().0;
        let attendees = updates.then(move |()| {
            let (db, metadata) = (db.clone(), metadata.clone());
            async move { load(&db, authenticate(&db, &metadata).await?).await }
        });
        Ok(Response::new(Box::pin(attendees)))
    }

    async fn save_profile(&self, request: Request<Profile>) -> Result<Response<Attendee>, Status> {
        let attendee_id = authenticate(&self.0.db, request.metadata()).await?;
        let profile = ValidProfile::try_from(request.into_inner())?;
        let mut tx = self.0.db.begin().await.map_err(internal)?;
        let renamed: Vec<String> =
            sqlx::query_scalar("SELECT id FROM bracelets WHERE attendee_id = ? AND display_name != ?")
                .bind(attendee_id)
                .bind(&profile.display_name)
                .fetch_all(&mut *tx)
                .await
                .map_err(internal)?;
        let greeting = outbox::paired(&profile.display_name.0);
        sqlx::query(
            "INSERT OR REPLACE INTO profiles (attendee_id, display_name, birth_year, gender, country)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(attendee_id)
        .bind(profile.display_name)
        .bind(profile.birth_year)
        .bind(i32::from(profile.gender))
        .bind(profile.country.map_or_default(|CountryCode(code)| code))
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
        sqlx::query(
            "UPDATE bracelets SET (display_name, birth_year, gender, country) =
                 (SELECT display_name, birth_year, gender, country FROM profiles WHERE attendee_id = ?1)
             WHERE attendee_id = ?1",
        )
        .bind(attendee_id)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
        let festival = sqlx::query_scalar("SELECT festival_id FROM attendees WHERE id = ?")
            .bind(attendee_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(internal)?;
        tx.commit().await.map_err(internal)?;
        for bracelet in renamed.iter().filter_map(|id| id.parse().ok()) {
            self.0.outbox.push(festival, bracelet, self.0.next_message_id(), greeting.clone());
        }
        self.0.changed(festival, &[Subject::Attendees, Subject::Bracelets]);
        self.0.attendee_changed(attendee_id);
        Ok(Response::new(load(&self.0.db, attendee_id).await?))
    }

    async fn save_photo(&self, request: Request<SavePhotoRequest>) -> Result<Response<Attendee>, Status> {
        let attendee_id = authenticate(&self.0.db, request.metadata()).await?;
        let photo = request.into_inner().photo.map(Photo::try_from).transpose()?;
        let festival = photos::replace(&self.0.db, attendee_id, photo).await?;
        self.0.changed(festival, &[Subject::Bracelets]);
        self.0.attendee_changed(attendee_id);
        Ok(Response::new(load(&self.0.db, attendee_id).await?))
    }

    async fn photo(&self, request: Request<PhotoRequest>) -> Result<Response<PhotoResponse>, Status> {
        let attendee = authenticate(&self.0.db, request.metadata()).await?;
        let photo = photos::seen_by(&self.0.db, attendee, &request.into_inner().id).await?;
        Ok(Response::new(PhotoResponse { photo }))
    }

    async fn schedule(&self, request: Request<AttendeeScheduleRequest>) -> Result<Response<AttendeeSchedule>, Status> {
        let attendee = authenticate(&self.0.db, request.metadata()).await?;
        Ok(Response::new(schedule::seen_by(&self.0.db, attendee).await?))
    }

    async fn stories(&self, request: Request<AttendeeStoriesRequest>) -> Result<Response<AttendeeStories>, Status> {
        let attendee = authenticate(&self.0.db, request.metadata()).await?;
        Ok(Response::new(stories::seen_by(&self.0, attendee, request.into_inner()).await?))
    }

    async fn wrapped(&self, request: Request<WrappedRequest>) -> Result<Response<WrappedResponse>, Status> {
        let attendee = authenticate(&self.0.db, request.metadata()).await?;
        Ok(Response::new(wrapped::of(&self.0, attendee, request.into_inner()).await?))
    }

    async fn wallet(&self, request: Request<WalletRequest>) -> Result<Response<AttendeeWallet>, Status> {
        let attendee = authenticate(&self.0.db, request.metadata()).await?;
        Ok(Response::new(payments::wallet(&self.0, attendee).await?))
    }

    async fn top_up(&self, request: Request<TopUpRequest>) -> Result<Response<TopUpPayment>, Status> {
        let attendee = authenticate(&self.0.db, request.metadata()).await?;
        Ok(Response::new(top_ups::start(&self.0, attendee, request.into_inner()).await?))
    }

    async fn mark_interested(
        &self,
        request: Request<MarkInterestedRequest>,
    ) -> Result<Response<ScheduledPerformance>, Status> {
        let attendee = authenticate(&self.0.db, request.metadata()).await?;
        Ok(Response::new(schedule::mark(&self.0, attendee, request.into_inner()).await?))
    }

    async fn unmark_interested(
        &self,
        request: Request<UnmarkInterestedRequest>,
    ) -> Result<Response<ScheduledPerformance>, Status> {
        let attendee = authenticate(&self.0.db, request.metadata()).await?;
        Ok(Response::new(schedule::unmark(&self.0, attendee, request.into_inner()).await?))
    }

    async fn audience(&self, request: Request<AudienceRequest>) -> Result<Response<AudienceResponse>, Status> {
        let festival = FestivalId(request.into_inner().festival_id);
        let accounts = sqlx::query_scalar("SELECT COUNT(*) FROM attendees WHERE festival_id = ?")
            .bind(festival)
            .fetch_one(&self.0.db)
            .await
            .map_err(internal)?;
        let rows: Vec<(Option<u32>, i32, String, u32)> = sqlx::query_as(
            "SELECT birth_year, gender, country, COUNT(*)
             FROM profiles JOIN attendees ON attendees.id = attendee_id WHERE festival_id = ? GROUP BY 1, 2, 3",
        )
        .bind(festival)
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

    async fn list(&self, request: Request<ListAttendeesRequest>) -> Result<Response<ListAttendeesResponse>, Status> {
        let festival = FestivalId(request.into_inner().festival_id);
        let worn: Vec<(u32, String, u32)> = sqlx::query_as(
            "SELECT attendee_id, id, battery_pct FROM bracelets WHERE festival_id = ? AND attendee_id IS NOT NULL
             ORDER BY paired_at, id",
        )
        .bind(festival)
        .fetch_all(&self.0.db)
        .await
        .map_err(internal)?;
        let mut bracelets: HashMap<u32, Vec<WornBracelet>> = HashMap::new();
        for (person, id, battery_pct) in worn {
            bracelets.entry(person).or_default().push(WornBracelet { id, battery_pct });
        }
        let memberships: Vec<(u32, u32)> = sqlx::query_as(
            "SELECT attendee_id, group_id FROM group_members JOIN groups ON groups.id = group_id WHERE festival_id = ?
             ORDER BY group_id",
        )
        .bind(festival)
        .fetch_all(&self.0.db)
        .await
        .map_err(internal)?;
        let mut groups: HashMap<u32, Vec<u32>> = HashMap::new();
        for (person, group) in memberships {
            groups.entry(person).or_default().push(group);
        }
        let rows: Vec<(u32, String, Option<u32>, i32, String, Option<String>)> = sqlx::query_as(
            "SELECT attendees.id, display_name, birth_year, gender, country, photos.id FROM attendees
             JOIN profiles ON profiles.attendee_id = attendees.id
             LEFT JOIN photos ON photos.attendee_id = attendees.id
             WHERE festival_id = ? ORDER BY attendees.id",
        )
        .bind(festival)
        .fetch_all(&self.0.db)
        .await
        .map_err(internal)?;
        let people = rows
            .into_iter()
            .map(|(id, display_name, birth_year, gender, country, photo_id)| Person {
                id,
                profile: Some(Profile {
                    display_name,
                    demographics: Some(Demographics { birth_year, gender, country }),
                }),
                photo_id,
                group_ids: groups.remove(&id).unwrap_or_default(),
                bracelets: bracelets.remove(&id).unwrap_or_default(),
            })
            .collect();
        Ok(Response::new(ListAttendeesResponse { people }))
    }
}

#[cfg(test)]
mod tests {
    use evd_proto::v1::bracelets_server::Bracelets;
    use evd_proto::v1::festivals_server::Festivals;
    use evd_proto::v1::payments_server::Payments;
    use evd_proto::v1::places_server::Places;
    use evd_proto::v1::{
        ClearPlacesRequest, CreateFestivalRequest, CreateMerchantRequest, DeletePlaceRequest, LinkTerminalRequest,
        ListBraceletsRequest, ListChargesRequest, Merchant, Place, PlaceKind, UnpairRequest,
    };
    use tokio::time::timeout;
    use tonic::Code;

    use super::*;
    use crate::analytics::Analytics;
    use crate::apple::testing::{APP, FakeApple};
    use crate::config::{Config, Database};
    use crate::state::AppState;

    async fn api(apple: &FakeApple) -> Api {
        let config = Config::from_env().unwrap();
        let db = Database::Demo.open().await.unwrap();
        sqlx::query("INSERT INTO festival_apps (bundle_id, festival_id) VALUES (?, 1)")
            .bind(APP)
            .execute(&db)
            .await
            .unwrap();
        Api(AppState::new(db, Analytics::spawn(&config.clickhouse), apple.verifier().await, Default::default()))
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
        let parse = |p: Profile| ValidProfile::try_from(p).map(|p| p.display_name.0);
        assert_eq!(parse(profile(" Ana ", None, Gender::Unspecified, "")), Ok("Ana".into()));
        assert_eq!(parse(profile("  ", None, Gender::Female, "RO")), Err(InvalidProfile::DisplayName));
        assert_eq!(parse(profile("Ana", Some(98), Gender::Female, "RO")), Err(InvalidProfile::BirthYear));
        assert_eq!(
            parse(profile("Ana", Some(current_year() + 2), Gender::Female, "RO")),
            Err(InvalidProfile::BirthYear)
        );
        assert_eq!(parse(profile("Ana", Some(1998), Gender::Female, "Romania")), Err(InvalidProfile::Country));
    }

    #[tokio::test]
    async fn profiles_outlive_sessions_and_sign_out_ends_only_one() {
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
    async fn a_bracelet_pairs_to_the_first_attendee_with_a_profile() {
        let apple = FakeApple::new();
        let api = api(&apple).await;
        let pair = |token: &str| signed(token, PairRequest { id: "E6:D0:AA:00:00:01".into() });
        let ana = sign_in(&api, &apple, "ana").await.token;
        let mihai = sign_in(&api, &apple, "mihai").await.token;

        let refused = super::pair(&api.0, pair(&ana)).await.unwrap_err();
        assert_eq!(refused.code(), Code::FailedPrecondition);

        api.save_profile(signed(&ana, profile("Ana", Some(1998), Gender::Female, "RO"))).await.unwrap();
        api.save_profile(signed(&mihai, profile("Mihai", None, Gender::Male, "RO"))).await.unwrap();
        assert_eq!(super::pair(&api.0, pair(&ana)).await.unwrap().display_name, "Ana");
        assert_eq!(super::pair(&api.0, pair(&ana)).await.unwrap().display_name, "Ana");
        assert_eq!(super::pair(&api.0, pair(&mihai)).await.unwrap_err().code(), Code::AlreadyExists);
        assert_eq!(
            super::pair(&api.0, Request::new(PairRequest { id: "E6:D0:AA:00:00:01".into() })).await.unwrap_err().code(),
            Code::Unauthenticated
        );
    }

    #[tokio::test]
    async fn whoever_is_watching_hears_at_once_that_their_bracelet_is_unpaired() {
        let apple = FakeApple::new();
        let api = api(&apple).await;
        let mut people = Vec::new();
        for (person, id) in [("ana", "E6:D0:AA:00:00:01"), ("mihai", "E6:D0:AA:00:00:02")] {
            let token = sign_in(&api, &apple, person).await.token;
            api.save_profile(signed(&token, profile(person, None, Gender::Unspecified, ""))).await.unwrap();
            super::pair(&api.0, signed(&token, PairRequest { id: id.into() })).await.unwrap();
            let mut updates = api.watch(signed(&token, MeRequest {})).await.unwrap().into_inner();
            assert_eq!(updates.next().await.unwrap().unwrap().bracelets, [id]);
            people.push((token, updates));
        }
        let [(ana, anas), (_, mihais)] = &mut people[..] else { panic!() };
        let soon = Duration::from_millis(500);

        let spare = "E6:D0:AA:00:00:03";
        super::pair(&api.0, signed(ana, PairRequest { id: spare.into() })).await.unwrap();
        let worn = timeout(soon, anas.next()).await.unwrap().unwrap().unwrap().bracelets;
        assert_eq!(worn, [spare, "E6:D0:AA:00:00:01"]);

        for (id, left) in [(spare, &["E6:D0:AA:00:00:01"][..]), ("E6:D0:AA:00:00:01", &[])] {
            let unpair = UnpairRequest { id: id.into(), festival_id: 1 };
            Bracelets::unpair(&api, Request::new(unpair)).await.unwrap();
            assert_eq!(timeout(soon, anas.next()).await.unwrap().unwrap().unwrap().bracelets, left);
        }
        assert!(timeout(soon, mihais.next()).await.is_err(), "nothing about Mihai changed");

        api.sign_out(signed(ana, SignOutRequest {})).await.unwrap();
        api.0.changed_attendees.send(AttendeeId(1)).unwrap();
        let refused = timeout(soon, anas.next()).await.unwrap().unwrap().unwrap_err();
        assert_eq!(refused.code(), Code::Unauthenticated);
        assert_eq!(api.watch(signed(ana, MeRequest {})).await.err().unwrap().code(), Code::Unauthenticated);
    }

    #[tokio::test]
    async fn a_changed_profile_reaches_the_bracelet_already_worn() {
        let apple = FakeApple::new();
        let api = api(&apple).await;
        let bracelets = async || {
            let request = Request::new(ListBraceletsRequest { festival_id: 1 });
            Bracelets::list(&api, request).await.unwrap().into_inner().bracelets
        };
        for (person, id) in [("ana", "E6:D0:AA:00:00:01"), ("mihai", "E6:D0:AA:00:00:02")] {
            let token = sign_in(&api, &apple, person).await.token;
            api.save_profile(signed(&token, profile(person, None, Gender::Unspecified, ""))).await.unwrap();
            super::pair(&api.0, signed(&token, PairRequest { id: id.into() })).await.unwrap();
        }
        let ana = sign_in(&api, &apple, "ana").await.token;
        let changed = profile("Ana-Maria", Some(1998), Gender::Female, "RO");
        api.save_profile(signed(&ana, changed.clone())).await.unwrap();

        let mut worn: Vec<_> = bracelets().await.into_iter().map(|b| (b.display_name, b.demographics)).collect();
        worn.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(worn[0], (changed.display_name, changed.demographics));
        assert_eq!(worn[1].0, "mihai");
    }

    #[tokio::test]
    async fn the_event_hears_about_every_change_to_what_its_dashboard_lists() {
        use evd_proto::v1::terminal_server::Terminal;

        let apple = FakeApple::new();
        let api = api(&apple).await;
        let other = CreateFestivalRequest {
            name: "Lakeside".into(),
            primary_color: "#e8a06f".into(),
            highlight_color: "#97d59b".into(),
            ..Default::default()
        };
        let other = FestivalId(Festivals::create(&api, Request::new(other)).await.unwrap().into_inner().id);
        let (here, there) = (api.0.live(FestivalId(1)), api.0.live(other));
        let heard = |expected: &[Subject], after: &str| assert_eq!(here.take_changes(), expected, "{after}");

        let ana = sign_in(&api, &apple, "ana").await.token;
        heard(&[Subject::Attendees], "signing up");
        api.save_profile(signed(&ana, profile("Ana", None, Gender::Unspecified, ""))).await.unwrap();
        heard(&[Subject::Attendees, Subject::Bracelets], "saving a profile");
        api.save_photo(signed(&ana, SavePhotoRequest { photo: None })).await.unwrap();
        heard(&[Subject::Bracelets], "changing the picture");
        let id = "E6:D0:AA:00:00:01".to_owned();
        Bracelets::pair(&api, signed(&ana, PairRequest { id: id.clone() })).await.unwrap();
        heard(&[Subject::Bracelets, Subject::Groups], "pairing");
        Bracelets::unpair(&api, Request::new(UnpairRequest { id, festival_id: 1 })).await.unwrap();
        heard(&[Subject::Bracelets, Subject::Groups], "unpairing");

        let place =
            Place { id: 7, name: "Bar".into(), kind: PlaceKind::Bar.into(), festival_id: 1, ..Default::default() };
        api.upsert(Request::new(place)).await.unwrap();
        heard(&[Subject::Places], "adding a place");
        let merchant = CreateMerchantRequest { name: "Becks".into(), place_id: 7, festival_id: 1 };
        let merchant = api.create_merchant(Request::new(merchant)).await.unwrap().into_inner();
        heard(&[Subject::Merchants], "adding a merchant");
        let link = LinkTerminalRequest { link_code: merchant.link_code };
        let terminal = api.link_terminal(Request::new(link)).await.unwrap().into_inner().token;
        heard(&[], "linking a terminal");
        let renamed = Merchant { name: "Becks bar".into(), ..Default::default() };
        api.save_merchant(signed(&terminal, renamed)).await.unwrap();
        heard(&[Subject::Merchants], "renaming a merchant");
        Places::delete(&api, Request::new(DeletePlaceRequest { id: 7 })).await.unwrap();
        heard(&[Subject::Merchants, Subject::Places, Subject::Schedule], "deleting a place");
        Places::delete(&api, Request::new(DeletePlaceRequest { id: 7 })).await.unwrap();
        heard(&[], "deleting a place that is gone");
        api.clear(Request::new(ClearPlacesRequest { festival_id: 1 })).await.unwrap();
        heard(&[Subject::Merchants, Subject::Places, Subject::Schedule], "clearing the places");
        assert_eq!(there.take_changes(), []);
    }

    #[tokio::test]
    async fn an_unpaired_bracelet_starts_over_with_its_next_wearer() {
        let apple = FakeApple::new();
        let api = api(&apple).await;
        let id = "E6:D0:AA:00:00:01";
        for (apple_id, name) in [("ana", "Ana"), ("mihai", "Mihai")] {
            let token = sign_in(&api, &apple, apple_id).await.token;
            api.save_profile(signed(&token, profile(name, None, Gender::Unspecified, ""))).await.unwrap();
            let paired = super::pair(&api.0, signed(&token, PairRequest { id: id.into() })).await.unwrap();
            assert_eq!(paired.display_name, name);

            let listed = Bracelets::list(&api, Request::new(ListBraceletsRequest { festival_id: 1 }))
                .await
                .unwrap()
                .into_inner();
            assert_eq!(listed.bracelets.len(), 1);
            let charges = api
                .list_charges(Request::new(ListChargesRequest {
                    bracelet: Some(id.into()),
                    festival_id: 1,
                    attendee_id: None,
                }))
                .await
                .unwrap();
            assert_eq!(charges.into_inner().charges, []);

            for statement in [
                "INSERT OR IGNORE INTO merchants (id, festival_id, name) VALUES (1, 1, 'Beer')",
                "INSERT INTO charges (merchant_id, amount_cents, bracelet_id) VALUES (1, 500, 'E6:D0:AA:00:00:01')",
            ] {
                sqlx::query(statement).execute(&api.0.db).await.unwrap();
            }
            api.unpair(Request::new(UnpairRequest { id: id.into(), festival_id: 1 })).await.unwrap();
        }
        let charges: u32 = sqlx::query_scalar("SELECT COUNT(*) FROM charges").fetch_one(&api.0.db).await.unwrap();
        assert_eq!(charges, 2);
    }

    #[tokio::test]
    async fn payments_stay_with_whoever_made_them() {
        use evd_proto::v1::create_charge_request::Amount;
        use evd_proto::v1::terminal_server::Terminal;
        use evd_proto::v1::{Basket, CreateChargeRequest, Item, LineItem, SettleChargeRequest};

        let apple = FakeApple::new();
        let api = api(&apple).await;
        let id = "E6:D0:AA:00:00:01";
        let merchant = CreateMerchantRequest { name: "Bar".into(), place_id: 0, festival_id: 1 };
        let merchant = api.create_merchant(Request::new(merchant)).await.unwrap().into_inner();
        let link = LinkTerminalRequest { link_code: merchant.link_code.clone() };
        let terminal = api.link_terminal(Request::new(link)).await.unwrap().into_inner().token;
        let menu = Merchant {
            items: vec![Item { id: 0, name: "Beer".into(), price_cents: 900, crew_note: None }],
            ..merchant
        };
        let beer = api.save_merchant(signed(&terminal, menu)).await.unwrap().into_inner().items.remove(0);
        let pay = async |quantity| {
            let lines = vec![LineItem { item_id: beer.id, quantity }];
            let charge = CreateChargeRequest { amount: Some(Amount::Basket(Basket { lines })) };
            let charge = api.create_charge(signed(&terminal, charge)).await.unwrap().into_inner();
            let settled = SettleChargeRequest { charge_id: charge.id, bracelet: id.into() };
            api.settle_charge(signed(&terminal, settled)).await.unwrap();
        };
        let wallet = async |token: &str| {
            let wallet = api.wallet(signed(token, WalletRequest {})).await.unwrap().into_inner();
            assert!(wallet.payments.iter().all(|paid| wallet.merchants[&paid.merchant_id] == "Bar"));
            wallet.payments.iter().map(|paid| paid.lines[0].quantity).collect::<Vec<_>>()
        };

        pay(9).await;
        let mut tokens = Vec::new();
        for (name, quantities) in [("Ana", [1, 2]), ("Mihai", [3, 4])] {
            let token = sign_in(&api, &apple, name).await.token;
            api.save_profile(signed(&token, profile(name, None, Gender::Unspecified, ""))).await.unwrap();
            super::pair(&api.0, signed(&token, PairRequest { id: id.into() })).await.unwrap();
            for quantity in quantities {
                pay(quantity).await;
            }
            api.unpair(Request::new(UnpairRequest { id: id.into(), festival_id: 1 })).await.unwrap();
            tokens.push(token);
        }
        assert_eq!(wallet(&tokens[0]).await, [2, 1]);
        assert_eq!(wallet(&tokens[1]).await, [4, 3]);
        assert_eq!(api.wallet(Request::new(WalletRequest {})).await.unwrap_err().code(), Code::Unauthenticated);

        sqlx::query("DELETE FROM attendees").execute(&api.0.db).await.unwrap();
        let nobodys: u32 = sqlx::query_scalar("SELECT COUNT(*) FROM charges WHERE attendee_id IS NULL")
            .fetch_one(&api.0.db)
            .await
            .unwrap();
        assert_eq!(nobodys, 5);
    }

    #[tokio::test]
    async fn every_event_has_its_own_app_and_shares_nobody() {
        let apple = FakeApple::new();
        let api = api(&apple).await;
        let id = "E6:D0:AA:00:00:01";
        let lakeside = CreateFestivalRequest {
            name: "Lakeside".into(),
            primary_color: "#00a0b0".into(),
            highlight_color: "#ffcc00".into(),
            logo: None,
            app_ids: vec!["com.example.lakeside".into()],
            period: None,
        };
        let lakeside = api.create(Request::new(lakeside)).await.unwrap().into_inner().id;
        let from = async |app, person| {
            let request = SignInRequest { apple_identity_token: apple.token_from(app, person) };
            api.sign_in(Request::new(request)).await.map(|session| session.into_inner())
        };
        assert_eq!(from("com.example.stranger", "ana").await.unwrap_err().code(), Code::FailedPrecondition);

        let here = from(APP, "ana").await.unwrap().token;
        let first = profile("Ana", Some(1998), Gender::Female, "RO");
        api.save_profile(signed(&here, first.clone())).await.unwrap();
        let there = from("com.example.lakeside", "ana").await.unwrap();
        assert_eq!(there.attendee.unwrap().profile, None);
        for (token, name) in
            [(&there.token, "Ana at the lake"), (&from("com.example.lakeside", "mihai").await.unwrap().token, "Mihai")]
        {
            api.save_profile(signed(token, profile(name, None, Gender::Unspecified, ""))).await.unwrap();
        }
        assert_eq!(api.me(signed(&here, MeRequest {})).await.unwrap().into_inner().profile, Some(first));

        let mihai = from("com.example.lakeside", "mihai").await.unwrap().token;
        for token in [&here, &mihai] {
            super::pair(&api.0, signed(token, PairRequest { id: id.into() })).await.unwrap();
        }
        let wearers = async |festival_id| -> Vec<String> {
            let listed = Bracelets::list(&api, Request::new(ListBraceletsRequest { festival_id })).await.unwrap();
            listed.into_inner().bracelets.into_iter().map(|bracelet| bracelet.display_name).collect()
        };
        assert_eq!(wearers(1).await, ["Ana"]);
        assert_eq!(wearers(lakeside).await, ["Mihai"]);
        let accounts = async |festival_id| {
            api.audience(Request::new(AudienceRequest { festival_id })).await.unwrap().into_inner().accounts
        };
        assert_eq!([accounts(1).await, accounts(lakeside).await, accounts(9).await], [1, 2, 0]);

        api.unpair(Request::new(UnpairRequest { id: id.into(), festival_id: lakeside })).await.unwrap();
        assert_eq!(wearers(1).await, ["Ana"]);
        assert!(wearers(lakeside).await.is_empty());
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
        let audience = api.audience(Request::new(AudienceRequest { festival_id: 1 })).await.unwrap().into_inner();
        assert_eq!(audience.accounts, 4);
        let mut sizes: Vec<_> = audience.cohorts.iter().map(|c| c.attendees).collect();
        sizes.sort_unstable();
        assert_eq!(sizes, [1, 2]);
    }
}
