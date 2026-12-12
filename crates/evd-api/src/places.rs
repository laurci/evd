use std::str::FromStr;

use evd_proto::v1::places_server::Places;
use evd_proto::v1::{
    ClearPlacesRequest, ClearPlacesResponse, DeletePlaceRequest, DeletePlaceResponse, FestivalMap, ListPlacesRequest,
    ListPlacesResponse, MapRequest, MapResponse, Place, PlaceKind, UploadMapResponse,
};
use evd_protocol::BasestationId;
use tonic::{Request, Response, Status};

use crate::grpc::{Api, internal};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InvalidPlace {
    Basestation,
    Name,
    Kind,
    Position,
}

impl InvalidPlace {
    const fn user_message(self) -> &'static str {
        match self {
            Self::Basestation => "Basestation numbers go from 1 to 65535",
            Self::Name => "Use a name between 1 and 40 characters",
            Self::Kind => "Unknown kind of place",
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
            x: place.x.try_into()?,
            y: place.y.try_into()?,
        })
    }
}

struct Svg(String);

impl TryFrom<FestivalMap> for Svg {
    type Error = Status;

    fn try_from(FestivalMap { svg }: FestivalMap) -> Result<Self, Status> {
        svg.contains("<svg").ok_or_else(|| Status::invalid_argument("The map has to be an SVG"))?;
        Ok(Self(svg))
    }
}

type PlaceRow = (u32, String, i32, f64, f64);

impl Api {
    fn place(&self, (id, name, kind, x, y): PlaceRow) -> Place {
        let online = u16::try_from(id).is_ok_and(|id| self.0.is_online(BasestationId(id)));
        Place { id, name, kind, online, x, y }
    }
}

#[tonic::async_trait]
impl Places for Api {
    async fn upsert(&self, request: Request<Place>) -> Result<Response<Place>, Status> {
        let place = ValidPlace::try_from(request.into_inner())?;
        let saved = sqlx::query_as(
            "INSERT INTO places (id, name, kind, x, y) VALUES (?, ?, ?, ?, ?)
             ON CONFLICT (id) DO UPDATE
             SET name = excluded.name, kind = excluded.kind, x = excluded.x, y = excluded.y
             RETURNING id, name, kind, x, y",
        )
        .bind(place.station.0)
        .bind(place.name)
        .bind(i32::from(place.kind))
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
        let rows: Vec<PlaceRow> =
            sqlx::query_as("SELECT id, name, kind, x, y FROM places").fetch_all(&self.0.db).await.map_err(internal)?;
        let places = rows.into_iter().map(|row| self.place(row)).collect();
        Ok(Response::new(ListPlacesResponse { places }))
    }

    async fn map(&self, _: Request<MapRequest>) -> Result<Response<MapResponse>, Status> {
        let svg: Option<String> =
            sqlx::query_scalar("SELECT svg FROM festival_map").fetch_optional(&self.0.db).await.map_err(internal)?;
        Ok(Response::new(MapResponse { map: svg.map(|svg| FestivalMap { svg }) }))
    }

    async fn upload_map(&self, request: Request<FestivalMap>) -> Result<Response<UploadMapResponse>, Status> {
        let Svg(svg) = request.into_inner().try_into()?;
        sqlx::query("INSERT OR REPLACE INTO festival_map (id, svg) VALUES (1, ?)")
            .bind(svg)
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
        Place { id: 3, name: "Summit bar".into(), kind: PlaceKind::Bar.into(), online: false, x: 0.5, y: 0.25 }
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
        assert_eq!(check(Place { x: 1.01, ..bar() }), Err(InvalidPlace::Position));
        assert_eq!(check(Place { y: f64::NAN, ..bar() }), Err(InvalidPlace::Position));
    }

    #[tokio::test]
    async fn saving_a_place_again_edits_it() {
        let api = api().await;
        assert_eq!(api.upsert(Request::new(bar())).await.unwrap().into_inner(), bar());
        let moved = Place { name: "Ridge bar".into(), x: 0.75, ..bar() };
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
        let uploaded = FestivalMap { svg: "<svg></svg>".into() };
        api.upload_map(Request::new(uploaded.clone())).await.unwrap();
        for id in 3..6 {
            api.upsert(Request::new(Place { id, ..bar() })).await.unwrap();
        }
        sqlx::query("INSERT INTO merchants (name, place_id) VALUES ('Beer', 3)").execute(&api.0.db).await.unwrap();

        api.clear(Request::new(ClearPlacesRequest {})).await.unwrap();

        assert_eq!(list(&api).await, []);
        assert_eq!(map(&api).await, Some(uploaded));
        let merchants: u32 = sqlx::query_scalar("SELECT COUNT(*) FROM merchants").fetch_one(&api.0.db).await.unwrap();
        assert_eq!(merchants, 1);
    }

    #[tokio::test]
    async fn uploading_a_map_replaces_the_last_one() {
        let api = api().await;
        assert_eq!(map(&api).await, None);
        for svg in ["<svg>old</svg>", "<svg>new</svg>"] {
            api.upload_map(Request::new(FestivalMap { svg: svg.into() })).await.unwrap();
        }
        let refused = api.upload_map(Request::new(FestivalMap { svg: "%PDF-1.7".into() })).await;
        assert_eq!(refused.unwrap_err().code(), Code::InvalidArgument);
        assert_eq!(map(&api).await, Some(FestivalMap { svg: "<svg>new</svg>".into() }));
    }
}
