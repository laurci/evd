use std::str::FromStr;

use evd_proto::v1::places_server::Places;
use evd_proto::v1::{
    ClearPlacesRequest, ClearPlacesResponse, DeletePlaceRequest, DeletePlaceResponse, FestivalMap, ListPlacesRequest,
    ListPlacesResponse, MapFormat, MapRequest, MapResponse, Place, PlaceKind, UploadMapRequest, UploadMapResponse,
};
use evd_protocol::BasestationId;
use tonic::{Request, Response, Status};

use crate::grpc::{Api, internal};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InvalidPlace {
    Basestation,
    Name,
    Kind,
    Icon,
    Position,
}

impl InvalidPlace {
    const fn user_message(self) -> &'static str {
        match self {
            Self::Basestation => "Basestation numbers go from 1 to 65535",
            Self::Name => "Use a name between 1 and 40 characters",
            Self::Kind => "Unknown kind of place",
            Self::Icon => "Use the name of a Lucide icon, such as tent-tree",
            Self::Position => "Places have to be on the map",
        }
    }
}

impl From<InvalidPlace> for Status {
    fn from(invalid: InvalidPlace) -> Self {
        Status::invalid_argument(invalid.user_message())
    }
}

#[derive(Debug, PartialEq, Eq, sqlx::Type)]
#[sqlx(transparent)]
struct PlaceName(String);

impl FromStr for PlaceName {
    type Err = InvalidPlace;

    fn from_str(raw: &str) -> Result<Self, InvalidPlace> {
        let name = raw.trim();
        (1..=40).contains(&name.chars().count()).ok_or(InvalidPlace::Name)?;
        Ok(Self(name.to_owned()))
    }
}

#[derive(Debug, PartialEq, Eq, sqlx::Type)]
#[sqlx(transparent)]
struct IconName(String);

impl FromStr for IconName {
    type Err = InvalidPlace;

    fn from_str(name: &str) -> Result<Self, InvalidPlace> {
        let is_kebab_case = name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        (is_kebab_case && (1..=40).contains(&name.len())).ok_or(InvalidPlace::Icon)?;
        Ok(Self(name.to_owned()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, sqlx::Type)]
#[sqlx(transparent)]
struct MapFraction(f64);

impl TryFrom<f64> for MapFraction {
    type Error = InvalidPlace;

    fn try_from(fraction: f64) -> Result<Self, InvalidPlace> {
        (0.0..=1.0).contains(&fraction).ok_or(InvalidPlace::Position)?;
        Ok(Self(fraction))
    }
}

#[derive(Debug, PartialEq)]
struct ValidPlace {
    station: BasestationId,
    name: PlaceName,
    kind: PlaceKind,
    icon: Option<IconName>,
    x: MapFraction,
    y: MapFraction,
}

impl TryFrom<Place> for ValidPlace {
    type Error = InvalidPlace;

    fn try_from(place: Place) -> Result<Self, InvalidPlace> {
        let station = u16::try_from(place.id).ok().filter(|id| *id > 0).ok_or(InvalidPlace::Basestation)?;
        Ok(Self {
            station: BasestationId(station),
            name: place.name.parse()?,
            kind: PlaceKind::try_from(place.kind).map_err(|_| InvalidPlace::Kind)?,
            icon: place.icon.as_deref().map(str::parse).transpose()?,
            x: place.x.try_into()?,
            y: place.y.try_into()?,
        })
    }
}

fn parse_format(image: &[u8]) -> Option<MapFormat> {
    match image {
        [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n', ..] => Some(MapFormat::Png),
        [0xff, 0xd8, 0xff, ..] => Some(MapFormat::Jpeg),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some(MapFormat::Webp),
        text => str::from_utf8(text).is_ok_and(|text| text.contains("<svg")).then_some(MapFormat::Svg),
    }
}

type PlaceRow = (u32, String, i32, Option<String>, f64, f64);

impl Api {
    fn place(&self, (id, name, kind, icon, x, y): PlaceRow) -> Place {
        let online = u16::try_from(id).is_ok_and(|id| self.0.is_online(BasestationId(id)));
        Place { id, name, kind, online, x, y, icon }
    }
}

#[tonic::async_trait]
impl Places for Api {
    async fn upsert(&self, request: Request<Place>) -> Result<Response<Place>, Status> {
        let place = ValidPlace::try_from(request.into_inner())?;
        let saved = sqlx::query_as(
            "INSERT INTO places (id, name, kind, icon, x, y) VALUES (?, ?, ?, ?, ?, ?)
             ON CONFLICT (id) DO UPDATE
             SET name = excluded.name, kind = excluded.kind, icon = excluded.icon, x = excluded.x, y = excluded.y
             RETURNING id, name, kind, icon, x, y",
        )
        .bind(place.station.0)
        .bind(place.name)
        .bind(i32::from(place.kind))
        .bind(place.icon)
        .bind(place.x)
        .bind(place.y)
        .fetch_one(&self.0.db)
        .await
        .map_err(internal)?;
        Ok(Response::new(self.place(saved)))
    }

    async fn delete(&self, request: Request<DeletePlaceRequest>) -> Result<Response<DeletePlaceResponse>, Status> {
        let DeletePlaceRequest { id } = request.into_inner();
        let mut tx = self.0.db.begin().await.map_err(internal)?;
        for statement in ["UPDATE merchants SET place_id = NULL WHERE place_id = ?", "DELETE FROM places WHERE id = ?"]
        {
            sqlx::query(statement).bind(id).execute(&mut *tx).await.map_err(internal)?;
        }
        tx.commit().await.map_err(internal)?;
        Ok(Response::new(DeletePlaceResponse {}))
    }

    async fn clear(&self, _: Request<ClearPlacesRequest>) -> Result<Response<ClearPlacesResponse>, Status> {
        let mut tx = self.0.db.begin().await.map_err(internal)?;
        for statement in ["UPDATE merchants SET place_id = NULL", "DELETE FROM places"] {
            sqlx::query(statement).execute(&mut *tx).await.map_err(internal)?;
        }
        tx.commit().await.map_err(internal)?;
        Ok(Response::new(ClearPlacesResponse {}))
    }

    async fn list(&self, _: Request<ListPlacesRequest>) -> Result<Response<ListPlacesResponse>, Status> {
        let rows: Vec<PlaceRow> = sqlx::query_as("SELECT id, name, kind, icon, x, y FROM places")
            .fetch_all(&self.0.db)
            .await
            .map_err(internal)?;
        let places = rows.into_iter().map(|row| self.place(row)).collect();
        Ok(Response::new(ListPlacesResponse { places }))
    }

    async fn map(&self, _: Request<MapRequest>) -> Result<Response<MapResponse>, Status> {
        let image: Option<Vec<u8>> =
            sqlx::query_scalar("SELECT image FROM festival_map").fetch_optional(&self.0.db).await.map_err(internal)?;
        let map = image.map(|image| FestivalMap { format: parse_format(&image).unwrap_or_default().into(), image });
        Ok(Response::new(MapResponse { map }))
    }

    async fn upload_map(&self, request: Request<UploadMapRequest>) -> Result<Response<UploadMapResponse>, Status> {
        let UploadMapRequest { image } = request.into_inner();
        parse_format(&image).ok_or_else(|| Status::invalid_argument("The map has to be an SVG, PNG, JPEG or WebP"))?;
        sqlx::query("INSERT OR REPLACE INTO festival_map (id, image) VALUES (1, ?)")
            .bind(image)
            .execute(&self.0.db)
            .await
            .map_err(internal)?;
        Ok(Response::new(UploadMapResponse {}))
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

    async fn api() -> Api {
        let config = Config::from_env().unwrap();
        let db = Database::Demo.open().await.unwrap();
        Api(AppState::new(
            db,
            Analytics::spawn(&config.clickhouse),
            config.auth,
            Apple::new(Vec::new()),
            Default::default(),
        ))
    }

    fn bar() -> Place {
        Place {
            id: 3,
            name: "Summit bar".into(),
            kind: PlaceKind::Bar.into(),
            online: false,
            x: 0.5,
            y: 0.25,
            icon: None,
        }
    }

    async fn list(api: &Api) -> Vec<Place> {
        api.list(Request::new(ListPlacesRequest {})).await.unwrap().into_inner().places
    }

    async fn map(api: &Api) -> Option<FestivalMap> {
        api.map(Request::new(MapRequest {})).await.unwrap().into_inner().map
    }

    #[test]
    fn places_need_a_basestation_a_name_and_a_spot_on_the_map() {
        let check = |place: Place| ValidPlace::try_from(place).map(|place| place.name.0);
        assert_eq!(check(Place { name: " Summit bar ".into(), ..bar() }), Ok("Summit bar".into()));
        assert_eq!(check(Place { id: 0, ..bar() }), Err(InvalidPlace::Basestation));
        assert_eq!(check(Place { id: 65_536, ..bar() }), Err(InvalidPlace::Basestation));
        assert_eq!(check(Place { name: "  ".into(), ..bar() }), Err(InvalidPlace::Name));
        assert_eq!(check(Place { kind: 99, ..bar() }), Err(InvalidPlace::Kind));
        assert_eq!(check(Place { icon: Some("tent-tree".into()), ..bar() }), Ok("Summit bar".into()));
        assert_eq!(check(Place { icon: Some("<svg>".into()), ..bar() }), Err(InvalidPlace::Icon));
        assert_eq!(check(Place { x: 1.01, ..bar() }), Err(InvalidPlace::Position));
        assert_eq!(check(Place { y: f64::NAN, ..bar() }), Err(InvalidPlace::Position));
    }

    #[tokio::test]
    async fn saving_a_place_again_edits_it() {
        let api = api().await;
        assert_eq!(api.upsert(Request::new(bar())).await.unwrap().into_inner(), bar());
        let moved = Place { name: "Ridge bar".into(), icon: Some("martini".into()), x: 0.75, ..bar() };
        api.upsert(Request::new(moved.clone())).await.unwrap();
        assert_eq!(list(&api).await, [moved]);
    }

    #[tokio::test]
    async fn deleting_a_place_keeps_the_merchants_that_were_there() {
        let api = api().await;
        api.upsert(Request::new(bar())).await.unwrap();
        sqlx::query("INSERT INTO merchants (name, place_id) VALUES ('Beer', 3)").execute(&api.0.db).await.unwrap();

        api.delete(Request::new(DeletePlaceRequest { id: 3 })).await.unwrap();

        assert_eq!(list(&api).await, []);
        let place: Option<u32> =
            sqlx::query_scalar("SELECT place_id FROM merchants").fetch_one(&api.0.db).await.unwrap();
        assert_eq!(place, None);
    }

    #[tokio::test]
    async fn clearing_removes_every_place_but_keeps_the_map_and_merchants() {
        let api = api().await;
        api.upload_map(Request::new(UploadMapRequest { image: "<svg></svg>".into() })).await.unwrap();
        for id in 3..6 {
            api.upsert(Request::new(Place { id, ..bar() })).await.unwrap();
        }
        sqlx::query("INSERT INTO merchants (name, place_id) VALUES ('Beer', 3)").execute(&api.0.db).await.unwrap();

        api.clear(Request::new(ClearPlacesRequest {})).await.unwrap();

        assert_eq!(list(&api).await, []);
        assert_eq!(map(&api).await, Some(FestivalMap { image: "<svg></svg>".into(), format: MapFormat::Svg.into() }));
        let merchants: u32 = sqlx::query_scalar("SELECT COUNT(*) FROM merchants").fetch_one(&api.0.db).await.unwrap();
        assert_eq!(merchants, 1);
    }

    #[tokio::test]
    async fn uploading_a_map_replaces_the_last_one() {
        let api = api().await;
        assert_eq!(map(&api).await, None);
        let photo = b"\xff\xd8\xff\xe0\0\x10JFIF".to_vec();
        for image in [b"<svg>old</svg>".to_vec(), photo.clone()] {
            api.upload_map(Request::new(UploadMapRequest { image })).await.unwrap();
        }
        let refused = api.upload_map(Request::new(UploadMapRequest { image: "%PDF-1.7".into() })).await;
        assert_eq!(refused.unwrap_err().code(), Code::InvalidArgument);
        assert_eq!(map(&api).await, Some(FestivalMap { image: photo, format: MapFormat::Jpeg.into() }));
    }

    #[test]
    fn map_formats_are_told_apart_by_their_contents() {
        assert_eq!(parse_format(b"<?xml version=\"1.0\"?><svg/>"), Some(MapFormat::Svg));
        assert_eq!(parse_format(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"), Some(MapFormat::Png));
        assert_eq!(parse_format(b"\xff\xd8\xff\xe1"), Some(MapFormat::Jpeg));
        assert_eq!(parse_format(b"RIFF\x24\0\0\0WEBPVP8 "), Some(MapFormat::Webp));
        assert_eq!(parse_format(b"RIFF\x24\0\0\0WAVEfmt "), None);
        assert_eq!(parse_format(b"GIF89a"), None);
        assert_eq!(parse_format(b""), None);
    }
}
