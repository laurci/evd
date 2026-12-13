use std::collections::HashMap;
use std::time::SystemTime;

use evd_proto::v1::attendee_groups_server::AttendeeGroupsServer;
use evd_proto::v1::attendees_server::AttendeesServer;
use evd_proto::v1::bracelets_server::{Bracelets, BraceletsServer};
use evd_proto::v1::festivals_server::FestivalsServer;
use evd_proto::v1::groups_server::{Groups, GroupsServer};
use evd_proto::v1::installation_server::{Installation, InstallationServer};
use evd_proto::v1::media_server::MediaServer;
use evd_proto::v1::messaging_server::{Messaging, MessagingServer};
use evd_proto::v1::payments_server::PaymentsServer;
use evd_proto::v1::places_server::PlacesServer;
use evd_proto::v1::schedule_server::ScheduleServer;
use evd_proto::v1::terminal_server::TerminalServer;
use evd_proto::v1::{
    Bracelet, BraceletHistory, Demographics, Event, GetBraceletRequest, Group, HistoryRequest, HistoryResponse,
    HistoryTimesRequest, HistoryTimesResponse, InstallationSettings, ListBraceletsRequest, ListBraceletsResponse,
    ListGroupsRequest, ListGroupsResponse, PairRequest, Path, PathsRequest, PathsResponse, SettingsRequest, Subject,
    SubscribeRequest, UnpairRequest, UnpairResponse, Visit, VisitsResponse,
};
use evd_proto::v1::{BraceletList, Notify, PlaceList, SendRequest, SendResponse, recipients};
use evd_protocol::{BraceletId, Payload};
use futures::StreamExt;
use prost_types::Timestamp;
use tonic::codegen::BoxStream;
use tonic::{Request, Response, Status};

use crate::attendees::AttendeeId;
use crate::festivals::FestivalId;
use crate::state::AppState;
use crate::{history, media};

#[derive(Clone)]
pub struct Api(pub(crate) AppState);

const MAX_TITLE: usize = 32;
const MAX_BODY: usize = 96;

pub(crate) fn internal(error: sqlx::Error) -> Status {
    tracing::error!(%error, "database error");
    Status::internal("database error")
}

pub(crate) fn no_history(error: clickhouse::error::Error) -> Status {
    tracing::error!(%error, "loading movement history failed");
    Status::unavailable("movement history is unavailable")
}

pub(crate) fn parse_bracelet(id: &str) -> Result<BraceletId, Status> {
    id.parse().map_err(|_| Status::invalid_argument("not a bracelet id"))
}

pub(crate) async fn everyone(db: &sqlx::SqlitePool, festival: FestivalId) -> sqlx::Result<Vec<BraceletId>> {
    let ids: Vec<String> =
        sqlx::query_scalar("SELECT id FROM bracelets WHERE festival_id = ? AND attendee_id IS NOT NULL")
            .bind(festival)
            .fetch_all(db)
            .await?;
    Ok(ids.iter().filter_map(|id| id.parse().ok()).collect())
}

fn visit(visit: history::Visit) -> Visit {
    Visit {
        place_id: visit.station.0.into(),
        arrived_at: Some(visit.arrived_at.into()),
        left_at: Some(visit.left_at.into()),
    }
}

fn parse_time(at: Option<Timestamp>) -> Result<SystemTime, Status> {
    at.and_then(|at| at.try_into().ok()).ok_or_else(|| Status::invalid_argument("from and to have to be times"))
}

#[tonic::async_trait]
impl Installation for Api {
    async fn settings(&self, _: Request<SettingsRequest>) -> Result<Response<InstallationSettings>, Status> {
        Ok(Response::new(self.0.settings.clone()))
    }
}

type BraceletRow = (String, String, Option<u32>, i32, String, u32, Option<String>);

#[tonic::async_trait]
impl Bracelets for Api {
    async fn pair(&self, request: Request<PairRequest>) -> Result<Response<Bracelet>, Status> {
        Ok(Response::new(crate::attendees::pair(&self.0, request).await?))
    }

    async fn unpair(&self, request: Request<UnpairRequest>) -> Result<Response<UnpairResponse>, Status> {
        let UnpairRequest { id, festival_id } = request.into_inner();
        let bracelet = parse_bracelet(&id)?;
        let mut tx = self.0.db.begin().await.map_err(internal)?;
        sqlx::query(
            "UPDATE charges SET bracelet_id = NULL
             WHERE bracelet_id = ? AND merchant_id IN (SELECT id FROM merchants WHERE festival_id = ?)",
        )
        .bind(bracelet.to_string())
        .bind(festival_id)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
        let wearer: Option<Option<AttendeeId>> =
            sqlx::query_scalar("DELETE FROM bracelets WHERE id = ? AND festival_id = ? RETURNING attendee_id")
                .bind(bracelet.to_string())
                .bind(festival_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(internal)?;
        tx.commit().await.map_err(internal)?;
        tracing::info!(festival = festival_id, %bracelet, "bracelet unpaired");
        let festival = FestivalId(festival_id);
        self.0.outbox.push(festival, bracelet, self.0.next_message_id(), Payload::Unpaired);
        self.0.changed(festival, &[Subject::Bracelets, Subject::Groups]);
        if let Some(wearer) = wearer.flatten() {
            self.0.attendee_changed(wearer);
        }
        Ok(Response::new(UnpairResponse {}))
    }

    async fn list(&self, request: Request<ListBraceletsRequest>) -> Result<Response<ListBraceletsResponse>, Status> {
        let festival = FestivalId(request.into_inner().festival_id);
        let memberships: Vec<(String, u32)> = sqlx::query_as(
            "SELECT id, group_id FROM group_members JOIN bracelets USING (attendee_id) WHERE festival_id = ?
             ORDER BY group_id",
        )
        .bind(festival)
        .fetch_all(&self.0.db)
        .await
        .map_err(internal)?;
        let mut groups: HashMap<String, Vec<u32>> = HashMap::new();
        for (bracelet, group) in memberships {
            groups.entry(bracelet).or_default().push(group);
        }
        let rows: Vec<BraceletRow> = sqlx::query_as(
            "SELECT bracelets.id, display_name, birth_year, gender, country, battery_pct, photos.id FROM bracelets
             LEFT JOIN photos USING (attendee_id) WHERE festival_id = ?",
        )
        .bind(festival)
        .fetch_all(&self.0.db)
        .await
        .map_err(internal)?;
        let live = self.0.find_live(festival).await.map_err(internal)?;
        let mut locations = live.map_or_default(|live| live.locations());
        let mut bracelets: Vec<Bracelet> = rows
            .into_iter()
            .map(|(id, display_name, birth_year, gender, country, battery_pct, photo_id)| Bracelet {
                group_ids: groups.remove(&id).unwrap_or_default(),
                location: id.parse::<BraceletId>().ok().and_then(|id| locations.remove(&id)),
                id,
                display_name,
                demographics: Some(Demographics { birth_year, gender, country }),
                battery_pct,
                photo_id,
            })
            .collect();
        bracelets.extend(locations.into_iter().map(|(unpaired, location)| Bracelet {
            id: unpaired.to_string(),
            location: Some(location),
            ..Default::default()
        }));
        Ok(Response::new(ListBraceletsResponse { bracelets }))
    }

    async fn visits(&self, request: Request<GetBraceletRequest>) -> Result<Response<VisitsResponse>, Status> {
        let GetBraceletRequest { id, festival_id } = request.into_inner();
        let visits =
            self.0.analytics.visits(FestivalId(festival_id), parse_bracelet(&id)?).await.map_err(no_history)?;
        Ok(Response::new(VisitsResponse { visits: visits.into_iter().map(visit).collect() }))
    }

    async fn paths(&self, request: Request<PathsRequest>) -> Result<Response<PathsResponse>, Status> {
        let festival = FestivalId(request.into_inner().festival_id);
        let paths = self.0.analytics.paths(festival).await.map_err(no_history)?;
        let paths = paths
            .into_iter()
            .map(|path| Path {
                bracelet: path.bracelet.to_string(),
                place_ids: path.stations.into_iter().map(|station| station.0.into()).collect(),
            })
            .collect();
        Ok(Response::new(PathsResponse { paths }))
    }

    async fn history(&self, request: Request<HistoryRequest>) -> Result<Response<HistoryResponse>, Status> {
        let HistoryRequest { from, to, festival_id } = request.into_inner();
        let time = parse_time(from)?..parse_time(to)?;
        let history = self.0.analytics.history(FestivalId(festival_id), time).await.map_err(no_history)?;
        let bracelets = history
            .into_iter()
            .map(|history| BraceletHistory {
                bracelet: history.bracelet.to_string(),
                visits: history.visits.into_iter().map(visit).collect(),
            })
            .collect();
        Ok(Response::new(HistoryResponse { bracelets }))
    }

    async fn history_times(
        &self,
        request: Request<HistoryTimesRequest>,
    ) -> Result<Response<HistoryTimesResponse>, Status> {
        let festival = FestivalId(request.into_inner().festival_id);
        let quarter_hours = self.0.analytics.quarter_hours(festival).await.map_err(no_history)?;
        Ok(Response::new(HistoryTimesResponse { quarter_hours: quarter_hours.into_iter().map(Into::into).collect() }))
    }
}

#[tonic::async_trait]
impl Groups for Api {
    async fn list(&self, request: Request<ListGroupsRequest>) -> Result<Response<ListGroupsResponse>, Status> {
        let rows: Vec<(u32, String, Option<String>)> = sqlx::query_as(
            "SELECT groups.id, name, bracelets.id FROM groups
             LEFT JOIN group_members ON group_id = groups.id
             LEFT JOIN bracelets USING (attendee_id)
             WHERE groups.festival_id = ? ORDER BY groups.id, bracelets.id",
        )
        .bind(request.into_inner().festival_id)
        .fetch_all(&self.0.db)
        .await
        .map_err(internal)?;
        let groups = rows
            .chunk_by(|(a, ..), (b, ..)| a == b)
            .filter_map(|rows| {
                let (id, name, _) = rows.first()?;
                let members = rows.iter().filter_map(|(_, _, bracelet)| bracelet.clone()).collect();
                Some(Group { id: *id, name: name.clone(), members })
            })
            .collect();
        Ok(Response::new(ListGroupsResponse { groups }))
    }
}

#[tonic::async_trait]
impl Messaging for Api {
    async fn send(&self, request: Request<SendRequest>) -> Result<Response<SendResponse>, Status> {
        let SendRequest { festival_id, notify, to } = request.into_inner();
        let festival = FestivalId(festival_id);
        let Notify { title, body } = notify.unwrap_or_default();
        let (title, body) = (title.trim(), body.trim());
        (1..=MAX_TITLE).contains(&title.chars().count()).ok_or_else(|| {
            Status::invalid_argument(format!("Give the note a title of up to {MAX_TITLE} characters"))
        })?;
        (body.chars().count() <= MAX_BODY)
            .ok_or_else(|| Status::invalid_argument(format!("Keep the note to {MAX_BODY} characters")))?;
        let paired = everyone(&self.0.db, festival).await.map_err(internal)?;
        let bracelets: Vec<BraceletId> = match to.and_then(|to| to.kind) {
            Some(recipients::Kind::Everyone(_)) => paired,
            Some(recipients::Kind::Bracelets(BraceletList { ids })) => {
                let chosen: Vec<BraceletId> = ids.iter().map(|id| parse_bracelet(id)).collect::<Result<_, _>>()?;
                paired.into_iter().filter(|bracelet| chosen.contains(bracelet)).collect()
            }
            Some(recipients::Kind::Places(PlaceList { ids })) => {
                let live = self.0.live(festival);
                paired
                    .into_iter()
                    .filter(|bracelet| live.nearest(*bracelet).is_some_and(|at| ids.contains(&u32::from(at.0))))
                    .collect()
            }
            None => return Err(Status::invalid_argument("Choose who gets the note")),
        };
        for bracelet in &bracelets {
            self.0.outbox.notify(festival, *bracelet, title, body, || self.0.next_message_id());
        }
        tracing::info!(festival = festival.0, bracelets = bracelets.len(), "note sent");
        Ok(Response::new(SendResponse { bracelets: u32::try_from(bracelets.len()).unwrap_or(u32::MAX) }))
    }

    async fn subscribe(&self, request: Request<SubscribeRequest>) -> Result<Response<BoxStream<Event>>, Status> {
        let festival = FestivalId(request.into_inner().festival_id);
        let live = self.0.find_live(festival).await.map_err(internal)?;
        let live = live.ok_or_else(|| Status::not_found("This event doesn't exist"))?;
        Ok(Response::new(Box::pin(live.subscribe().map(Ok))))
    }
}

pub fn routes(state: AppState) -> axum::Router {
    let api = Api(state);
    tonic::service::Routes::new(PlacesServer::new(api.clone()))
        .add_service(AttendeesServer::new(api.clone()))
        .add_service(AttendeeGroupsServer::new(api.clone()))
        .add_service(BraceletsServer::new(api.clone()))
        .add_service(FestivalsServer::new(api.clone()))
        .add_service(GroupsServer::new(api.clone()))
        .add_service(InstallationServer::new(api.clone()))
        .add_service(PaymentsServer::new(api.clone()))
        .add_service(ScheduleServer::new(api.clone()))
        .add_service(MediaServer::new(api.clone()).max_decoding_message_size(media::MAX_REQUEST))
        .add_service(TerminalServer::new(api.clone()))
        .add_service(MessagingServer::new(api))
        .into_axum_router()
        .layer(tonic_web::GrpcWebLayer::new())
}
