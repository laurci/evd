use std::str::FromStr;

use evd_proto::v1::places_server::Places;
use evd_proto::v1::{
    ClearPlacesRequest, ClearPlacesResponse, DeletePlaceRequest, DeletePlaceResponse, FestivalMap, ListPlacesRequest,
    ListPlacesResponse, MapFormat, MapRequest, MapResponse, Place, PlaceKind, Subject, UploadMapRequest,
    UploadMapResponse,
};
use evd_protocol::BasestationId;
use tonic::{Request, Response, Status};

use crate::festivals::{FestivalId, check_festival};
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
    festival: u32,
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
            festival: place.festival_id,
        })
    }
}

pub(crate) fn parse_format(image: &[u8]) -> Option<MapFormat> {
    match image {
        [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n', ..] => Some(MapFormat::Png),
        [0xff, 0xd8, 0xff, ..] => Some(MapFormat::Jpeg),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some(MapFormat::Webp),
        text => str::from_utf8(text).is_ok_and(|text| text.contains("<svg")).then_some(MapFormat::Svg),
    }
}

type PlaceRow = (u32, String, i32, Option<String>, f64, f64, u32);

impl Api {
    fn place(&self, (id, name, kind, icon, x, y, festival_id): PlaceRow) -> Place {
        let online = u16::try_from(id).is_ok_and(|id| self.0.is_online(BasestationId(id)));
        Place { id, name, kind, online, x, y, icon, festival_id }
    }
}

#[tonic::async_trait]
impl Places for Api {
    async fn upsert(&self, request: Request<Place>) -> Result<Response<Place>, Status> {
        let place = ValidPlace::try_from(request.into_inner())?;
        let saved = sqlx::query_as(
            "INSERT INTO places (id, name, kind, icon, x, y, festival_id) VALUES (?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (id) DO UPDATE
             SET name = excluded.name, kind = excluded.kind, icon = excluded.icon, x = excluded.x, y = excluded.y
             WHERE festival_id = excluded.festival_id
             RETURNING id, name, kind, icon, x, y, festival_id",
        )
        .bind(place.station.0)
        .bind(place.name)
        .bind(i32::from(place.kind))
        .bind(place.icon)
        .bind(place.x)
        .bind(place.y)
        .bind(place.festival)
        .fetch_optional(&self.0.db)
        .await
        .map_err(check_festival)?
        .ok_or_else(|| Status::already_exists("This basestation is at another event"))?;
        self.0.changed(FestivalId(place.festival), &[Subject::Places]);
        Ok(Response::new(self.place(saved)))
    }

    async fn delete(&self, request: Request<DeletePlaceRequest>) -> Result<Response<DeletePlaceResponse>, Status> {
        let DeletePlaceRequest { id } = request.into_inner();
        let mut tx = self.0.db.begin().await.map_err(internal)?;
        sqlx::query("UPDATE merchants SET place_id = NULL WHERE place_id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
        let festival: Option<FestivalId> = sqlx::query_scalar("DELETE FROM places WHERE id = ? RETURNING festival_id")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(internal)?;
        tx.commit().await.map_err(internal)?;
        if let Some(festival) = festival {
            self.0.changed(festival, &[Subject::Places, Subject::Merchants, Subject::Schedule]);
        }
        Ok(Response::new(DeletePlaceResponse {}))
    }

    async fn clear(&self, request: Request<ClearPlacesRequest>) -> Result<Response<ClearPlacesResponse>, Status> {
        let ClearPlacesRequest { festival_id } = request.into_inner();
        let mut tx = self.0.db.begin().await.map_err(internal)?;
        for statement in [
            "UPDATE merchants SET place_id = NULL WHERE place_id IN (SELECT id FROM places WHERE festival_id = ?)",
            "DELETE FROM places WHERE festival_id = ?",
        ] {
            sqlx::query(statement).bind(festival_id).execute(&mut *tx).await.map_err(internal)?;
        }
        tx.commit().await.map_err(internal)?;
        self.0.changed(FestivalId(festival_id), &[Subject::Places, Subject::Merchants, Subject::Schedule]);
        Ok(Response::new(ClearPlacesResponse {}))
    }

    async fn list(&self, _: Request<ListPlacesRequest>) -> Result<Response<ListPlacesResponse>, Status> {
        let rows: Vec<PlaceRow> = sqlx::query_as("SELECT id, name, kind, icon, x, y, festival_id FROM places")
            .fetch_all(&self.0.db)
            .await
            .map_err(internal)?;
        let places = rows.into_iter().map(|row| self.place(row)).collect();
        Ok(Response::new(ListPlacesResponse { places }))
    }

    async fn map(&self, request: Request<MapRequest>) -> Result<Response<MapResponse>, Status> {
        let image: Option<Vec<u8>> = sqlx::query_scalar("SELECT image FROM festival_maps WHERE festival_id = ?")
            .bind(request.into_inner().festival_id)
            .fetch_optional(&self.0.db)
            .await
            .map_err(internal)?;
        let map = image.map(|image| FestivalMap { format: parse_format(&image).unwrap_or_default().into(), image });
        Ok(Response::new(MapResponse { map }))
    }

    async fn upload_map(&self, request: Request<UploadMapRequest>) -> Result<Response<UploadMapResponse>, Status> {
        let UploadMapRequest { image, festival_id } = request.into_inner();
        parse_format(&image).ok_or_else(|| Status::invalid_argument("The map has to be an SVG, PNG, JPEG or WebP"))?;
        sqlx::query("INSERT OR REPLACE INTO festival_maps (festival_id, image) VALUES (?, ?)")
            .bind(festival_id)
            .bind(image)
            .execute(&self.0.db)
            .await
            .map_err(check_festival)?;
        Ok(Response::new(UploadMapResponse {}))
    }
}

#[cfg(test)]
mod tests {
    use tonic::Code;

    use evd_proto::v1::CreateFestivalRequest;
    use evd_proto::v1::festivals_server::Festivals;

    use super::*;
    use crate::analytics::Analytics;
    use crate::apple::Apple;
    use crate::config::{Config, Database};
    use crate::state::AppState;

    async fn api() -> Api {
        let config = Config::from_env().unwrap();
        let db = Database::Demo.open().await.unwrap();
        Api(AppState::new(db, Analytics::spawn(&config.clickhouse), Apple::default(), Default::default()))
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
            festival_id: 1,
        }
    }

    async fn list(api: &Api) -> Vec<Place> {
        Places::list(api, Request::new(ListPlacesRequest {})).await.unwrap().into_inner().places
    }

    async fn map(api: &Api, festival_id: u32) -> Option<FestivalMap> {
        api.map(Request::new(MapRequest { festival_id })).await.unwrap().into_inner().map
    }

    async fn upload(api: &Api, festival_id: u32, image: &[u8]) -> Result<(), Code> {
        let request = UploadMapRequest { image: image.to_vec(), festival_id };
        api.upload_map(Request::new(request)).await.map(drop).map_err(|status| status.code())
    }

    async fn second_festival(api: &Api) -> u32 {
        let request = CreateFestivalRequest {
            name: "Sea Please".into(),
            primary_color: "#00a0b0".into(),
            highlight_color: "#ffcc00".into(),
            logo: None,
            app_ids: Vec::new(),
            period: None,
        };
        Festivals::create(api, Request::new(request)).await.unwrap().into_inner().id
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
        sqlx::query("INSERT INTO merchants (festival_id, name, place_id) VALUES (1, 'Beer', 3)")
            .execute(&api.0.db)
            .await
            .unwrap();

        Places::delete(&api, Request::new(DeletePlaceRequest { id: 3 })).await.unwrap();

        assert_eq!(list(&api).await, []);
        let place: Option<u32> =
            sqlx::query_scalar("SELECT place_id FROM merchants").fetch_one(&api.0.db).await.unwrap();
        assert_eq!(place, None);
    }

    #[tokio::test]
    async fn clearing_removes_every_place_but_keeps_the_map_and_merchants() {
        let api = api().await;
        upload(&api, 1, b"<svg></svg>").await.unwrap();
        for id in 3..6 {
            api.upsert(Request::new(Place { id, ..bar() })).await.unwrap();
        }
        sqlx::query("INSERT INTO merchants (festival_id, name, place_id) VALUES (1, 'Beer', 3)")
            .execute(&api.0.db)
            .await
            .unwrap();

        api.clear(Request::new(ClearPlacesRequest { festival_id: 1 })).await.unwrap();

        assert_eq!(list(&api).await, []);
        assert_eq!(
            map(&api, 1).await,
            Some(FestivalMap { image: "<svg></svg>".into(), format: MapFormat::Svg.into() })
        );
        let merchants: u32 = sqlx::query_scalar("SELECT COUNT(*) FROM merchants").fetch_one(&api.0.db).await.unwrap();
        assert_eq!(merchants, 1);
    }

    #[tokio::test]
    async fn uploading_a_map_replaces_the_last_one() {
        let api = api().await;
        assert_eq!(map(&api, 1).await, None);
        let photo = b"\xff\xd8\xff\xe0\0\x10JFIF".to_vec();
        for image in [b"<svg>old</svg>".to_vec(), photo.clone()] {
            upload(&api, 1, &image).await.unwrap();
        }
        assert_eq!(upload(&api, 1, b"%PDF-1.7").await, Err(Code::InvalidArgument));
        assert_eq!(map(&api, 1).await, Some(FestivalMap { image: photo, format: MapFormat::Jpeg.into() }));
    }

    #[tokio::test]
    async fn festivals_have_their_own_map_and_places() {
        let api = api().await;
        let other = second_festival(&api).await;
        upload(&api, 1, b"<svg></svg>").await.unwrap();
        assert_eq!(map(&api, other).await, None);

        let theirs = Place { id: 4, festival_id: other, ..bar() };
        for place in [bar(), theirs.clone()] {
            api.upsert(Request::new(place)).await.unwrap();
        }
        api.clear(Request::new(ClearPlacesRequest { festival_id: 1 })).await.unwrap();
        assert_eq!(list(&api).await, [theirs]);
    }

    #[tokio::test]
    async fn a_basestation_stays_at_its_festival_until_its_place_is_deleted() {
        let api = api().await;
        let other = second_festival(&api).await;
        let stolen = Place { festival_id: other, ..bar() };
        api.upsert(Request::new(bar())).await.unwrap();
        let refused = api.upsert(Request::new(stolen.clone())).await.unwrap_err();
        assert_eq!(refused.code(), Code::AlreadyExists);
        assert_eq!(list(&api).await, [bar()]);

        Places::delete(&api, Request::new(DeletePlaceRequest { id: 3 })).await.unwrap();
        assert_eq!(api.upsert(Request::new(stolen.clone())).await.unwrap().into_inner(), stolen);
    }

    #[tokio::test]
    async fn maps_and_places_need_a_festival_that_exists() {
        let api = api().await;
        let lost = api.upsert(Request::new(Place { festival_id: 9, ..bar() })).await;
        assert_eq!(lost.unwrap_err().code(), Code::NotFound);
        assert_eq!(upload(&api, 9, b"<svg></svg>").await, Err(Code::NotFound));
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
