use std::str::FromStr;

use evd_proto::v1::festivals_server::Festivals;
use evd_proto::v1::{
    CreateFestivalRequest, DeleteFestivalRequest, DeleteFestivalResponse, Festival, ListFestivalsRequest,
    ListFestivalsResponse, MapFormat,
};
use sqlx::SqlitePool;
use tonic::{Request, Response, Status};

use crate::grpc::{Api, internal};
use crate::places::parse_format;

const MAX_LOGO_BYTES: usize = 512 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InvalidFestival {
    Name,
    Color,
    Logo,
}

impl InvalidFestival {
    const fn user_message(self) -> &'static str {
        match self {
            Self::Name => "Use a name between 1 and 40 characters",
            Self::Color => "Colors look like #96a1dd",
            Self::Logo => "The logo has to be a PNG of up to 512 KB",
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

#[derive(Debug, PartialEq, Eq)]
struct ValidFestival {
    name: FestivalName,
    primary: Color,
    highlight: Color,
    logo: Option<Logo>,
}

impl TryFrom<CreateFestivalRequest> for ValidFestival {
    type Error = InvalidFestival;

    fn try_from(request: CreateFestivalRequest) -> Result<Self, InvalidFestival> {
        Ok(Self {
            name: request.name.parse()?,
            primary: request.primary_color.parse()?,
            highlight: request.highlight_color.parse()?,
            logo: request.logo.map(Logo::try_from).transpose()?,
        })
    }
}

impl TryFrom<Festival> for ValidFestival {
    type Error = InvalidFestival;

    fn try_from(
        Festival { id: _, name, primary_color, highlight_color, logo }: Festival,
    ) -> Result<Self, InvalidFestival> {
        CreateFestivalRequest { name, primary_color, highlight_color, logo }.try_into()
    }
}

type FestivalRow = (u32, String, String, String, Option<Vec<u8>>);

fn festival((id, name, primary_color, highlight_color, logo): FestivalRow) -> Festival {
    Festival { id, name, primary_color, highlight_color, logo }
}

pub async fn name_first(db: &SqlitePool, name: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE festivals SET name = ? WHERE id = 1 AND edited_at IS NULL").bind(name).execute(db).await?;
    Ok(())
}

#[tonic::async_trait]
impl Festivals for Api {
    async fn create(&self, request: Request<CreateFestivalRequest>) -> Result<Response<Festival>, Status> {
        let new = ValidFestival::try_from(request.into_inner())?;
        let created = sqlx::query_as(
            "INSERT INTO festivals (name, primary_color, highlight_color, logo) VALUES (?, ?, ?, ?)
             RETURNING id, name, primary_color, highlight_color, logo",
        )
        .bind(new.name)
        .bind(new.primary)
        .bind(new.highlight)
        .bind(new.logo)
        .fetch_one(&self.0.db)
        .await
        .map_err(internal)?;
        Ok(Response::new(festival(created)))
    }

    async fn update(&self, request: Request<Festival>) -> Result<Response<Festival>, Status> {
        let request = request.into_inner();
        let id = request.id;
        let edited = ValidFestival::try_from(request)?;
        let saved = sqlx::query_as(
            "UPDATE festivals
             SET name = ?, primary_color = ?, highlight_color = ?, logo = ?, edited_at = CURRENT_TIMESTAMP
             WHERE id = ?
             RETURNING id, name, primary_color, highlight_color, logo",
        )
        .bind(edited.name)
        .bind(edited.primary)
        .bind(edited.highlight)
        .bind(edited.logo)
        .bind(id)
        .fetch_optional(&self.0.db)
        .await
        .map_err(internal)?
        .ok_or_else(|| Status::not_found("This event doesn't exist"))?;
        Ok(Response::new(festival(saved)))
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
            festivals if !festivals.contains(&id) => return Err(Status::not_found("This event doesn't exist")),
            [_] => return Err(Status::failed_precondition("This is the only event: create another one first")),
            _ => {}
        }
        for statement in [
            "UPDATE merchants SET place_id = NULL WHERE place_id IN (SELECT id FROM places WHERE festival_id = ?)",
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
        let rows: Vec<FestivalRow> =
            sqlx::query_as("SELECT id, name, primary_color, highlight_color, logo FROM festivals ORDER BY id")
                .fetch_all(&self.0.db)
                .await
                .map_err(internal)?;
        Ok(Response::new(ListFestivalsResponse { festivals: rows.into_iter().map(festival).collect() }))
    }
}

#[cfg(test)]
mod tests {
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

    async fn api() -> Api {
        let config = Config::from_env().unwrap();
        let db = Database::Demo.open().await.unwrap();
        let analytics = Analytics::spawn(&config.clickhouse);
        Api(AppState::new(db, analytics, config.auth, Apple::new(Vec::new()), Default::default()))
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
        };
        let second = Festival {
            id: 2,
            name: "Sea Please".into(),
            primary_color: "#00a0b0".into(),
            highlight_color: "#ffcc00".into(),
            logo: Some(PNG.to_vec()),
        };
        assert_eq!(created, second);
        assert_eq!(list(&api).await, [first, second]);
    }

    #[tokio::test]
    async fn the_first_festival_follows_the_config_until_it_is_edited() {
        let api = api().await;
        name_first(&api.0.db, "Hill Please").await.unwrap();
        let [first] = list(&api).await.try_into().unwrap();
        assert_eq!(first.name, "Hill Please");

        let edited = Festival { name: "Valley Please".into(), logo: Some(PNG.to_vec()), ..first };
        assert_eq!(api.update(Request::new(edited.clone())).await.unwrap().into_inner(), edited);
        name_first(&api.0.db, "Hill Please").await.unwrap();
        assert_eq!(list(&api).await, std::slice::from_ref(&edited));

        let plain = Festival { logo: None, ..edited };
        api.update(Request::new(plain.clone())).await.unwrap();
        assert_eq!(list(&api).await, std::slice::from_ref(&plain));

        let refused = async |festival| api.update(Request::new(festival)).await.unwrap_err().code();
        assert_eq!(refused(Festival { id: 9, ..plain.clone() }).await, Code::NotFound);
        assert_eq!(refused(Festival { name: String::new(), ..plain }).await, Code::InvalidArgument);
    }

    #[tokio::test]
    async fn deleting_a_festival_takes_its_map_and_places_but_no_merchants() {
        let api = api().await;
        let Festival { id, .. } = api.create(Request::new(sea_please())).await.unwrap().into_inner();
        for (place, festival) in [(7, 1), (8, id)] {
            for statement in [
                "INSERT INTO places (id, name, kind, festival_id) VALUES (?1, 'Bar', 2, ?2)",
                "INSERT INTO merchants (name, place_id) VALUES ('Beer', ?1)",
                "INSERT OR REPLACE INTO festival_maps (festival_id, image) VALUES (?2, '<svg></svg>')",
            ] {
                sqlx::query(statement).bind(place).bind(festival).execute(&api.0.db).await.unwrap();
            }
        }
        let delete = async |id| api.delete(Request::new(DeleteFestivalRequest { id })).await.map(drop);

        delete(id).await.unwrap();

        assert_eq!(list(&api).await.iter().map(|festival| festival.id).collect::<Vec<_>>(), [1]);
        let remaining = async |query| sqlx::query_scalar::<_, Option<u32>>(query).fetch_all(&api.0.db).await.unwrap();
        assert_eq!(remaining("SELECT id FROM places").await, [Some(7)]);
        assert_eq!(remaining("SELECT festival_id FROM festival_maps").await, [Some(1)]);
        assert_eq!(remaining("SELECT place_id FROM merchants ORDER BY id").await, [Some(7), None]);

        assert_eq!(delete(id).await.unwrap_err().code(), Code::NotFound);
        assert_eq!(delete(1).await.unwrap_err().code(), Code::FailedPrecondition);
    }
}
