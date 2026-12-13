use std::collections::BTreeSet;
use std::str::FromStr;

use evd_proto::v1::festivals_server::Festivals;
use evd_proto::v1::{
    CreateFestivalRequest, DeleteFestivalRequest, DeleteFestivalResponse, Festival, ListFestivalsRequest,
    ListFestivalsResponse, MapFormat, Period,
};
use prost_types::Timestamp;
use serde::Deserialize;
use sqlx::{SqliteConnection, SqlitePool};
use tonic::{Request, Response, Status};

use crate::grpc::{Api, internal};
use crate::places::parse_format;

const MAX_LOGO_BYTES: usize = 512 * 1024;
const MAX_APP_ID: usize = 155;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, sqlx::Type)]
#[sqlx(transparent)]
pub struct FestivalId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InvalidFestival {
    Name,
    Color,
    Logo,
    App,
    Period,
}

impl InvalidFestival {
    const fn user_message(self) -> &'static str {
        match self {
            Self::Name => "Use a name between 1 and 40 characters",
            Self::Color => "Colors look like #96a1dd",
            Self::Logo => "The logo has to be a PNG of up to 512 KB",
            Self::App => "App IDs look like com.example.myfestival",
            Self::Period => "The event has to end after it starts",
        }
    }
}

impl From<InvalidFestival> for Status {
    fn from(invalid: InvalidFestival) -> Self {
        Status::invalid_argument(invalid.user_message())
    }
}

#[derive(Debug, PartialEq, Eq, sqlx::Type)]
#[sqlx(transparent)]
struct FestivalName(String);

impl FromStr for FestivalName {
    type Err = InvalidFestival;

    fn from_str(raw: &str) -> Result<Self, InvalidFestival> {
        let name = raw.trim();
        (1..=40).contains(&name.chars().count()).ok_or(InvalidFestival::Name)?;
        Ok(Self(name.to_owned()))
    }
}

#[derive(Debug, PartialEq, Eq, sqlx::Type)]
#[sqlx(transparent)]
struct Color(String);

impl FromStr for Color {
    type Err = InvalidFestival;

    fn from_str(raw: &str) -> Result<Self, InvalidFestival> {
        let digits = raw.strip_prefix('#').ok_or(InvalidFestival::Color)?;
        (digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit())).ok_or(InvalidFestival::Color)?;
        Ok(Self(raw.to_ascii_lowercase()))
    }
}

#[derive(Debug, PartialEq, Eq, sqlx::Type)]
#[sqlx(transparent)]
struct Logo(Vec<u8>);

impl TryFrom<Vec<u8>> for Logo {
    type Error = InvalidFestival;

    fn try_from(image: Vec<u8>) -> Result<Self, InvalidFestival> {
        (image.len() <= MAX_LOGO_BYTES && parse_format(&image) == Some(MapFormat::Png)).ok_or(InvalidFestival::Logo)?;
        Ok(Self(image))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, sqlx::Type)]
#[sqlx(transparent)]
pub struct AppId(pub String);

impl FromStr for AppId {
    type Err = InvalidFestival;

    fn from_str(raw: &str) -> Result<Self, InvalidFestival> {
        let id = raw.trim();
        let has_parts = id.contains('.') && id.split('.').all(|part| !part.is_empty());
        let is_plain = id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.');
        (has_parts && is_plain && id.len() <= MAX_APP_ID).ok_or(InvalidFestival::App)?;
        Ok(Self(id.to_owned()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ValidPeriod {
    pub starts_at: i64,
    pub ends_at: i64,
}

impl ValidPeriod {
    pub const fn covers(self, other: Self) -> bool {
        self.starts_at <= other.starts_at && other.ends_at <= self.ends_at
    }

    pub const fn overlaps(self, other: Self) -> bool {
        self.starts_at < other.ends_at && other.starts_at < self.ends_at
    }
}

impl From<ValidPeriod> for Period {
    fn from(period: ValidPeriod) -> Self {
        let at = |seconds| Some(Timestamp { seconds, nanos: 0 });
        Self { starts_at: at(period.starts_at), ends_at: at(period.ends_at) }
    }
}

impl TryFrom<Period> for ValidPeriod {
    type Error = InvalidFestival;

    fn try_from(period: Period) -> Result<Self, InvalidFestival> {
        let Period { starts_at: Some(starts_at), ends_at: Some(ends_at) } = period else {
            return Err(InvalidFestival::Period);
        };
        (starts_at.seconds < ends_at.seconds).ok_or(InvalidFestival::Period)?;
        Ok(Self { starts_at: starts_at.seconds, ends_at: ends_at.seconds })
    }
}

#[derive(Debug, PartialEq, Eq)]
struct ValidFestival {
    name: FestivalName,
    primary: Color,
    highlight: Color,
    logo: Option<Logo>,
    apps: BTreeSet<AppId>,
    period: Option<ValidPeriod>,
}

impl TryFrom<CreateFestivalRequest> for ValidFestival {
    type Error = InvalidFestival;

    fn try_from(request: CreateFestivalRequest) -> Result<Self, InvalidFestival> {
        Ok(Self {
            name: request.name.parse()?,
            primary: request.primary_color.parse()?,
            highlight: request.highlight_color.parse()?,
            logo: request.logo.map(Logo::try_from).transpose()?,
            apps: request.app_ids.iter().map(|id| id.parse()).collect::<Result<_, _>>()?,
            period: request.period.map(ValidPeriod::try_from).transpose()?,
        })
    }
}

impl TryFrom<Festival> for ValidFestival {
    type Error = InvalidFestival;

    fn try_from(
        Festival { id: _, name, primary_color, highlight_color, logo, app_ids, period }: Festival,
    ) -> Result<Self, InvalidFestival> {
        CreateFestivalRequest { name, primary_color, highlight_color, logo, app_ids, period }.try_into()
    }
}

type FestivalRow = (u32, String, String, String, Option<Vec<u8>>, Option<i64>, Option<i64>);

async fn load_all(db: &SqlitePool) -> Result<Vec<Festival>, Status> {
    let apps: Vec<(u32, String)> =
        sqlx::query_as("SELECT festival_id, bundle_id FROM festival_apps ORDER BY festival_id, bundle_id")
            .fetch_all(db)
            .await
            .map_err(internal)?;
    let rows: Vec<FestivalRow> = sqlx::query_as(
        "SELECT id, name, primary_color, highlight_color, logo, starts_at, ends_at FROM festivals ORDER BY id",
    )
    .fetch_all(db)
    .await
    .map_err(internal)?;
    let festival = |(id, name, primary_color, highlight_color, logo, starts_at, ends_at): FestivalRow| Festival {
        app_ids: apps.iter().filter(|(festival, _)| *festival == id).map(|(_, app)| app.clone()).collect(),
        id,
        name,
        primary_color,
        highlight_color,
        logo,
        period: starts_at.zip(ends_at).map(|(starts_at, ends_at)| ValidPeriod { starts_at, ends_at }.into()),
    };
    Ok(rows.into_iter().map(festival).collect())
}

async fn load(db: &SqlitePool, FestivalId(id): FestivalId) -> Result<Festival, Status> {
    let mut festivals = load_all(db).await?;
    let at = festivals.iter().position(|festival| festival.id == id);
    at.map(|at| festivals.swap_remove(at)).ok_or_else(no_such_festival)
}

pub(crate) fn no_such_festival() -> Status {
    Status::not_found("This event doesn't exist")
}

pub(crate) fn check_festival(error: sqlx::Error) -> Status {
    match &error {
        sqlx::Error::Database(refused) if refused.is_foreign_key_violation() => no_such_festival(),
        _ => internal(error),
    }
}

async fn replace_apps(db: &mut SqliteConnection, festival: FestivalId, apps: BTreeSet<AppId>) -> Result<(), Status> {
    sqlx::query("DELETE FROM festival_apps WHERE festival_id = ?")
        .bind(festival)
        .execute(&mut *db)
        .await
        .map_err(internal)?;
    for app in apps {
        sqlx::query("INSERT INTO festival_apps (bundle_id, festival_id) VALUES (?, ?)")
            .bind(&app)
            .bind(festival)
            .execute(&mut *db)
            .await
            .map_err(|error| match &error {
                sqlx::Error::Database(refused) if refused.is_unique_violation() => {
                    Status::already_exists(format!("{} is already the app of another event", app.0))
                }
                _ => internal(error),
            })?;
    }
    Ok(())
}

pub async fn name_first(db: &SqlitePool, name: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE festivals SET name = ? WHERE id = 1 AND edited_at IS NULL").bind(name).execute(db).await?;
    Ok(())
}

#[tonic::async_trait]
impl Festivals for Api {
    async fn create(&self, request: Request<CreateFestivalRequest>) -> Result<Response<Festival>, Status> {
        let new = ValidFestival::try_from(request.into_inner())?;
        let mut tx = self.0.db.begin().await.map_err(internal)?;
        let id = sqlx::query_scalar(
            "INSERT INTO festivals (name, primary_color, highlight_color, logo, starts_at, ends_at)
             VALUES (?, ?, ?, ?, ?, ?) RETURNING id",
        )
        .bind(new.name)
        .bind(new.primary)
        .bind(new.highlight)
        .bind(new.logo)
        .bind(new.period.as_ref().map(|period| period.starts_at))
        .bind(new.period.as_ref().map(|period| period.ends_at))
        .fetch_one(&mut *tx)
        .await
        .map_err(internal)?;
        replace_apps(&mut tx, id, new.apps).await?;
        tx.commit().await.map_err(internal)?;
        Ok(Response::new(load(&self.0.db, id).await?))
    }

    async fn update(&self, request: Request<Festival>) -> Result<Response<Festival>, Status> {
        let request = request.into_inner();
        let id = request.id;
        let edited = ValidFestival::try_from(request)?;
        let mut tx = self.0.db.begin().await.map_err(internal)?;
        let id = sqlx::query_scalar(
            "UPDATE festivals
             SET name = ?, primary_color = ?, highlight_color = ?, logo = ?, starts_at = ?, ends_at = ?,
                 edited_at = CURRENT_TIMESTAMP
             WHERE id = ? RETURNING id",
        )
        .bind(edited.name)
        .bind(edited.primary)
        .bind(edited.highlight)
        .bind(edited.logo)
        .bind(edited.period.as_ref().map(|period| period.starts_at))
        .bind(edited.period.as_ref().map(|period| period.ends_at))
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(internal)?
        .ok_or_else(no_such_festival)?;
        replace_apps(&mut tx, id, edited.apps).await?;
        tx.commit().await.map_err(internal)?;
        Ok(Response::new(load(&self.0.db, id).await?))
    }

    async fn delete(
        &self,
        request: Request<DeleteFestivalRequest>,
    ) -> Result<Response<DeleteFestivalResponse>, Status> {
        let DeleteFestivalRequest { id } = request.into_inner();
        let mut tx = self.0.db.begin_with("BEGIN IMMEDIATE").await.map_err(internal)?;
        let festivals: Vec<u32> =
            sqlx::query_scalar("SELECT id FROM festivals").fetch_all(&mut *tx).await.map_err(internal)?;
        match festivals.as_slice() {
            festivals if !festivals.contains(&id) => return Err(no_such_festival()),
            [_] => return Err(Status::failed_precondition("This is the only event: create another one first")),
            _ => {}
        }
        for statement in [
            "DELETE FROM merchants WHERE festival_id = ?",
            "DELETE FROM groups WHERE festival_id = ?",
            "DELETE FROM bracelets WHERE festival_id = ?",
            "DELETE FROM attendees WHERE festival_id = ?",
            "DELETE FROM festival_apps WHERE festival_id = ?",
            "DELETE FROM places WHERE festival_id = ?",
            "DELETE FROM festival_maps WHERE festival_id = ?",
            "DELETE FROM festivals WHERE id = ?",
        ] {
            sqlx::query(statement).bind(id).execute(&mut *tx).await.map_err(internal)?;
        }
        tx.commit().await.map_err(internal)?;
        Ok(Response::new(DeleteFestivalResponse {}))
    }

    async fn list(&self, _: Request<ListFestivalsRequest>) -> Result<Response<ListFestivalsResponse>, Status> {
        Ok(Response::new(ListFestivalsResponse { festivals: load_all(&self.0.db).await? }))
    }
}

#[cfg(test)]
mod tests {
    use sqlx::AssertSqlSafe;
    use tonic::Code;

    use super::*;
    use crate::analytics::Analytics;
    use crate::apple::Apple;
    use crate::config::{Config, Database};
    use crate::state::AppState;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

    fn sea_please() -> CreateFestivalRequest {
        CreateFestivalRequest {
            name: " Sea Please ".into(),
            primary_color: "#00A0B0".into(),
            highlight_color: "#ffcc00".into(),
            logo: Some(PNG.to_vec()),
            app_ids: vec![" com.example.sea ".into(), "com.example.sea".into()],
            period: period(1_786_700_000, 1_786_900_000),
        }
    }

    fn period(starts_at: i64, ends_at: i64) -> Option<Period> {
        let at = |seconds| Some(Timestamp { seconds, nanos: 0 });
        Some(Period { starts_at: at(starts_at), ends_at: at(ends_at) })
    }

    #[test]
    fn app_ids_are_bundle_ids() {
        for id in ["com.example.my-festival2", "a.b"] {
            assert_eq!(id.parse(), Ok(AppId(id.into())));
        }
        for id in ["", "festival", "com..example", ".com", "com.example.", "com.example_app", "com.example/x", "a b.c"]
        {
            assert_eq!(id.parse::<AppId>(), Err(InvalidFestival::App), "{id}");
        }
    }

    #[test]
    fn festivals_need_a_short_name_two_colors_and_a_png() {
        let check = |request: CreateFestivalRequest| ValidFestival::try_from(request).map(drop);
        let named = |name: &str| check(CreateFestivalRequest { name: name.into(), ..sea_please() });
        assert_eq!(named(&"é".repeat(40)), Ok(()));
        assert_eq!(named(&"é".repeat(41)), Err(InvalidFestival::Name));
        assert_eq!(named("  "), Err(InvalidFestival::Name));

        for color in ["", "00a0b0", "#00a0b", "#00a0bg", "#00a0b0ff", "red"] {
            let request = CreateFestivalRequest { highlight_color: color.into(), ..sea_please() };
            assert_eq!(check(request), Err(InvalidFestival::Color), "{color}");
        }

        let with_logo = |logo: Vec<u8>| check(CreateFestivalRequest { logo: Some(logo), ..sea_please() });
        assert_eq!(with_logo(b"<svg></svg>".to_vec()), Err(InvalidFestival::Logo));
        assert_eq!(with_logo([PNG, &[0; MAX_LOGO_BYTES]].concat()), Err(InvalidFestival::Logo));
        assert_eq!(check(CreateFestivalRequest { logo: None, ..sea_please() }), Ok(()));
    }

    #[test]
    fn festivals_end_after_they_start() {
        let check = |period| ValidFestival::try_from(CreateFestivalRequest { period, ..sea_please() }).map(drop);
        assert_eq!(check(None), Ok(()));
        assert_eq!(check(period(100, 101)), Ok(()));
        assert_eq!(check(period(100, 100)), Err(InvalidFestival::Period));
        assert_eq!(check(period(101, 100)), Err(InvalidFestival::Period));
        let endless = Period { ends_at: None, ..period(100, 101).unwrap() };
        assert_eq!(check(Some(endless)), Err(InvalidFestival::Period));
    }

    async fn api() -> Api {
        let config = Config::from_env().unwrap();
        let db = Database::Demo.open().await.unwrap();
        let analytics = Analytics::spawn(&config.clickhouse);
        Api(AppState::new(db, analytics, Apple::default(), Default::default()))
    }

    async fn list(api: &Api) -> Vec<Festival> {
        api.list(Request::new(ListFestivalsRequest {})).await.unwrap().into_inner().festivals
    }

    #[tokio::test]
    async fn new_festivals_keep_their_look_and_come_after_the_first() {
        let api = api().await;
        let created = api.create(Request::new(sea_please())).await.unwrap().into_inner();

        let first = Festival {
            id: 1,
            name: "Mountain Please".into(),
            primary_color: "#96a1dd".into(),
            highlight_color: "#e0833c".into(),
            logo: None,
            app_ids: vec!["sh.deadlock.mountainplease".into(), "sh.deadlock.mountainplease.dev".into()],
            period: None,
        };
        let second = Festival {
            id: 2,
            name: "Sea Please".into(),
            primary_color: "#00a0b0".into(),
            highlight_color: "#ffcc00".into(),
            logo: Some(PNG.to_vec()),
            app_ids: vec!["com.example.sea".into()],
            period: period(1_786_700_000, 1_786_900_000),
        };
        assert_eq!(created, second);
        assert_eq!(list(&api).await, [first, second]);
    }

    #[tokio::test]
    async fn an_app_belongs_to_one_festival() {
        let api = api().await;
        let sea = api.create(Request::new(sea_please())).await.unwrap().into_inner();
        let [hill, _] = list(&api).await.try_into().unwrap();

        let both = Festival { app_ids: [hill.app_ids.clone(), sea.app_ids.clone()].concat(), ..hill.clone() };
        assert_eq!(api.update(Request::new(both.clone())).await.unwrap_err().code(), Code::AlreadyExists);
        assert_eq!(list(&api).await, [hill, sea.clone()]);

        api.update(Request::new(Festival { app_ids: Vec::new(), ..sea })).await.unwrap();
        assert_eq!(api.update(Request::new(both)).await.unwrap().into_inner().app_ids.len(), 3);
    }

    #[tokio::test]
    async fn the_first_festival_follows_the_config_until_it_is_edited() {
        let api = api().await;
        name_first(&api.0.db, "Hill Please").await.unwrap();
        let [first] = list(&api).await.try_into().unwrap();
        assert_eq!(first.name, "Hill Please");

        let edited = Festival {
            name: "Valley Please".into(),
            logo: Some(PNG.to_vec()),
            period: period(1_786_700_000, 1_786_900_000),
            ..first
        };
        assert_eq!(api.update(Request::new(edited.clone())).await.unwrap().into_inner(), edited);
        name_first(&api.0.db, "Hill Please").await.unwrap();
        assert_eq!(list(&api).await, std::slice::from_ref(&edited));

        let plain = Festival { logo: None, period: None, ..edited };
        api.update(Request::new(plain.clone())).await.unwrap();
        assert_eq!(list(&api).await, std::slice::from_ref(&plain));

        let refused = async |festival| api.update(Request::new(festival)).await.unwrap_err().code();
        assert_eq!(refused(Festival { id: 9, ..plain.clone() }).await, Code::NotFound);
        assert_eq!(refused(Festival { name: String::new(), ..plain }).await, Code::InvalidArgument);
    }

    #[tokio::test]
    async fn deleting_a_festival_takes_everything_of_it_and_nothing_of_the_others() {
        let api = api().await;
        let Festival { id, .. } = api.create(Request::new(sea_please())).await.unwrap().into_inner();
        let tables = [
            "places",
            "merchants",
            "items",
            "terminals",
            "charges",
            "charge_lines",
            "groups",
            "group_members",
            "group_invites",
            "photos",
            "attendee_codes",
            "attendees",
            "profiles",
            "sessions",
            "bracelets",
            "festival_maps",
            "performances",
            "interests",
        ];
        for (place, festival) in [(7, 1), (8, id)] {
            for statement in [
                "INSERT INTO places (id, name, kind, festival_id) VALUES (?1, 'Bar', 2, ?2)",
                "INSERT INTO merchants (id, festival_id, name, place_id) VALUES (?1, ?2, 'Beer', ?1)",
                "INSERT INTO items (merchant_id, name, price_cents) VALUES (?1, 'Beer', 500)",
                "INSERT INTO terminals (merchant_id, token_hash) VALUES (?1, ?2)",
                "INSERT INTO charges (merchant_id, amount_cents, bracelet_id) VALUES (?1, 500, 'A')",
                "INSERT INTO charge_lines (charge_id, item_id, name, price_cents, quantity)
                 SELECT id, 1, 'Beer', 500, 1 FROM charges WHERE merchant_id = ?1",
                "INSERT INTO groups (id, festival_id, name) VALUES (?1, ?2, 'Crew')",
                "INSERT INTO attendees (id, festival_id, apple_id) VALUES (?1, ?2, 'ana')",
                "INSERT INTO profiles (attendee_id, display_name, gender, country) VALUES (?1, 'Ana', 1, 'RO')",
                "INSERT INTO sessions (attendee_id, token_hash) VALUES (?1, ?2)",
                "INSERT INTO group_members (group_id, attendee_id, role) VALUES (?1, ?1, 2)",
                "INSERT INTO group_invites (group_id, code_hash) VALUES (?1, ?2)",
                "INSERT INTO attendee_codes (attendee_id, code_hash) VALUES (?1, ?2)",
                "INSERT INTO photos (attendee_id, jpeg) VALUES (?1, ?2)",
                "INSERT INTO bracelets (festival_id, id, display_name, attendee_id) VALUES (?2, 'A', 'Ana', ?1)",
                "INSERT INTO festival_maps (festival_id, image) VALUES (?2, '<svg></svg>')",
                "INSERT INTO performances (id, festival_id, artist, place_id, starts_at, ends_at)
                 VALUES (?1, ?2, 'Subcarpati', ?1, 0, 1)",
                "INSERT INTO interests (attendee_id, performance_id, remind_minutes_before) VALUES (?1, ?1, 30)",
            ] {
                sqlx::query(statement).bind(place).bind(festival).execute(&api.0.db).await.unwrap();
            }
        }
        let delete = async |id| api.delete(Request::new(DeleteFestivalRequest { id })).await.map(drop);

        delete(id).await.unwrap();

        assert_eq!(list(&api).await.iter().map(|festival| festival.id).collect::<Vec<_>>(), [1]);
        for table in tables {
            let count = AssertSqlSafe(format!("SELECT COUNT(*) FROM {table}"));
            assert_eq!(sqlx::query_scalar::<_, u32>(count).fetch_one(&api.0.db).await.unwrap(), 1, "{table}");
        }
        let owner: u32 = sqlx::query_scalar("SELECT festival_id FROM merchants").fetch_one(&api.0.db).await.unwrap();
        assert_eq!(owner, 1);

        assert_eq!(delete(id).await.unwrap_err().code(), Code::NotFound);
        assert_eq!(delete(1).await.unwrap_err().code(), Code::FailedPrecondition);
    }
}
