use std::collections::HashSet;
use std::ops::RangeInclusive;
use std::str::FromStr;

use evd_proto::v1::schedule_server::Schedule;
use evd_proto::v1::{
    AttendeeSchedule, DeletePerformanceRequest, DeletePerformanceResponse, ListScheduleRequest, MarkInterestedRequest,
    Performance, PlaceKind, ReplaceScheduleRequest, ScheduleResponse, ScheduledPerformance, Subject,
    UnmarkInterestedRequest,
};
use sqlx::{SqliteConnection, SqlitePool};
use tonic::{Request, Response, Status};

use crate::attendees::AttendeeId;
use crate::festivals::{FestivalId, ValidPeriod, no_such_festival};
use crate::grpc::{Api, internal};
use crate::state::AppState;

const USUAL_REMIND_MINUTES: u32 = 30;
const REMIND_MINUTES: RangeInclusive<u32> = 1..=24 * 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, sqlx::Type)]
#[sqlx(transparent)]
pub struct PerformanceId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, sqlx::Type)]
#[sqlx(transparent)]
struct StageId(u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InvalidPerformance {
    Artist,
    Stage,
    Period,
    OutsideFestival,
    StageTaken,
}

impl InvalidPerformance {
    fn about(self, artist: &str) -> Status {
        match self {
            Self::Artist => Status::invalid_argument("Use an artist name between 1 and 60 characters"),
            Self::Stage => Status::invalid_argument(format!("{artist} needs one of the stages on the event's map")),
            Self::Period => Status::invalid_argument(format!("{artist} has to end after they start")),
            Self::OutsideFestival => Status::invalid_argument(format!("{artist} plays outside the event's dates")),
            Self::StageTaken => {
                Status::failed_precondition(format!("Someone else is on the stage while {artist} plays"))
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq, sqlx::Type)]
#[sqlx(transparent)]
struct ArtistName(String);

impl FromStr for ArtistName {
    type Err = InvalidPerformance;

    fn from_str(raw: &str) -> Result<Self, InvalidPerformance> {
        let name = raw.trim();
        (1..=60).contains(&name.chars().count()).ok_or(InvalidPerformance::Artist)?;
        Ok(Self(name.to_owned()))
    }
}

#[derive(Debug, PartialEq, Eq)]
struct ValidPerformance {
    artist: ArtistName,
    stage: StageId,
    period: ValidPeriod,
}

struct Grounds {
    stages: HashSet<StageId>,
    period: Option<ValidPeriod>,
}

impl Grounds {
    async fn of(db: &mut SqliteConnection, festival: FestivalId) -> Result<Self, Status> {
        let (starts_at, ends_at): (Option<i64>, Option<i64>) =
            sqlx::query_as("SELECT starts_at, ends_at FROM festivals WHERE id = ?")
                .bind(festival)
                .fetch_optional(&mut *db)
                .await
                .map_err(internal)?
                .ok_or_else(no_such_festival)?;
        let stages: Vec<StageId> = sqlx::query_scalar("SELECT id FROM places WHERE festival_id = ? AND kind = ?")
            .bind(festival)
            .bind(i32::from(PlaceKind::Stage))
            .fetch_all(&mut *db)
            .await
            .map_err(internal)?;
        let period = starts_at.zip(ends_at).map(|(starts_at, ends_at)| ValidPeriod { starts_at, ends_at });
        Ok(Self { stages: stages.into_iter().collect(), period })
    }

    fn admit(&self, performance: Performance) -> Result<ValidPerformance, Status> {
        self.check(&performance).map_err(|invalid| invalid.about(performance.artist.trim()))
    }

    fn check(&self, performance: &Performance) -> Result<ValidPerformance, InvalidPerformance> {
        let artist = performance.artist.parse()?;
        let stage = performance.place_id.map(StageId).filter(|stage| self.stages.contains(stage));
        let period = performance.period.ok_or(InvalidPerformance::Period)?;
        let period = ValidPeriod::try_from(period).map_err(|_| InvalidPerformance::Period)?;
        self.period.is_none_or(|festival| festival.covers(period)).ok_or(InvalidPerformance::OutsideFestival)?;
        Ok(ValidPerformance { artist, stage: stage.ok_or(InvalidPerformance::Stage)?, period })
    }
}

fn find_clash(performances: &mut [ValidPerformance]) -> Option<&ValidPerformance> {
    performances.sort_by_key(|performance| (performance.stage, performance.period.starts_at));
    performances
        .array_windows()
        .find(|[earlier, later]| earlier.stage == later.stage && earlier.period.overlaps(later.period))
        .map(|[_, later]| later)
}

type PerformanceRow = (u32, String, Option<u32>, i64, i64, u32);

async fn load(db: &SqlitePool, festival: FestivalId) -> Result<Vec<Performance>, Status> {
    let rows: Vec<PerformanceRow> = sqlx::query_as(
        "SELECT id, artist, place_id, starts_at, ends_at, COUNT(attendee_id)
         FROM performances LEFT JOIN interests ON performance_id = id
         WHERE festival_id = ? GROUP BY id ORDER BY starts_at, place_id, id",
    )
    .bind(festival)
    .fetch_all(db)
    .await
    .map_err(internal)?;
    let performance = |(id, artist, place_id, starts_at, ends_at, interested): PerformanceRow| Performance {
        id,
        festival_id: festival.0,
        artist,
        place_id,
        period: Some(ValidPeriod { starts_at, ends_at }.into()),
        interested,
    };
    Ok(rows.into_iter().map(performance).collect())
}

fn not_on_the_schedule() -> Status {
    Status::not_found("This isn't on the schedule any more")
}

async fn insert(
    db: &mut SqliteConnection,
    festival: FestivalId,
    new: &ValidPerformance,
) -> Result<PerformanceId, Status> {
    sqlx::query_scalar(
        "INSERT INTO performances (festival_id, artist, place_id, starts_at, ends_at) VALUES (?, ?, ?, ?, ?)
         RETURNING id",
    )
    .bind(festival)
    .bind(&new.artist)
    .bind(new.stage)
    .bind(new.period.starts_at)
    .bind(new.period.ends_at)
    .fetch_one(db)
    .await
    .map_err(internal)
}

async fn update(
    db: &mut SqliteConnection,
    festival: FestivalId,
    id: PerformanceId,
    new: &ValidPerformance,
) -> Result<PerformanceId, Status> {
    sqlx::query(
        "UPDATE interests SET reminded_at = NULL
         WHERE performance_id = ?1 AND ?2 <> (SELECT starts_at FROM performances WHERE id = ?1)",
    )
    .bind(id)
    .bind(new.period.starts_at)
    .execute(&mut *db)
    .await
    .map_err(internal)?;
    sqlx::query_scalar(
        "UPDATE performances SET artist = ?, place_id = ?, starts_at = ?, ends_at = ?
         WHERE id = ? AND festival_id = ? RETURNING id",
    )
    .bind(&new.artist)
    .bind(new.stage)
    .bind(new.period.starts_at)
    .bind(new.period.ends_at)
    .bind(id)
    .bind(festival)
    .fetch_optional(db)
    .await
    .map_err(internal)?
    .ok_or_else(not_on_the_schedule)
}

#[tonic::async_trait]
impl Schedule for Api {
    async fn list(&self, request: Request<ListScheduleRequest>) -> Result<Response<ScheduleResponse>, Status> {
        let festival = FestivalId(request.into_inner().festival_id);
        Ok(Response::new(ScheduleResponse { performances: load(&self.0.db, festival).await? }))
    }

    async fn save(&self, request: Request<Performance>) -> Result<Response<Performance>, Status> {
        let performance = request.into_inner();
        let festival = FestivalId(performance.festival_id);
        let existing = (performance.id != 0).then_some(PerformanceId(performance.id));
        let mut tx = self.0.db.begin_with("BEGIN IMMEDIATE").await.map_err(internal)?;
        let new = Grounds::of(&mut tx, festival).await?.admit(performance)?;
        let is_taken: bool = sqlx::query_scalar(
            "SELECT EXISTS (
                 SELECT 1 FROM performances WHERE place_id = ? AND id IS NOT ? AND starts_at < ? AND ends_at > ?
             )",
        )
        .bind(new.stage)
        .bind(existing)
        .bind(new.period.ends_at)
        .bind(new.period.starts_at)
        .fetch_one(&mut *tx)
        .await
        .map_err(internal)?;
        if is_taken {
            return Err(InvalidPerformance::StageTaken.about(&new.artist.0));
        }
        let PerformanceId(id) = match existing {
            Some(id) => update(&mut tx, festival, id, &new).await?,
            None => insert(&mut tx, festival, &new).await?,
        };
        tx.commit().await.map_err(internal)?;
        self.0.changed(festival, &[Subject::Schedule]);
        let saved = load(&self.0.db, festival).await?.into_iter().find(|saved| saved.id == id);
        saved.map(Response::new).ok_or_else(not_on_the_schedule)
    }

    async fn delete(
        &self,
        request: Request<DeletePerformanceRequest>,
    ) -> Result<Response<DeletePerformanceResponse>, Status> {
        let festival: Option<FestivalId> =
            sqlx::query_scalar("DELETE FROM performances WHERE id = ? RETURNING festival_id")
                .bind(request.into_inner().id)
                .fetch_optional(&self.0.db)
                .await
                .map_err(internal)?;
        if let Some(festival) = festival {
            self.0.changed(festival, &[Subject::Schedule]);
        }
        Ok(Response::new(DeletePerformanceResponse {}))
    }

    async fn replace(&self, request: Request<ReplaceScheduleRequest>) -> Result<Response<ScheduleResponse>, Status> {
        let ReplaceScheduleRequest { festival_id, performances } = request.into_inner();
        let festival = FestivalId(festival_id);
        let mut tx = self.0.db.begin_with("BEGIN IMMEDIATE").await.map_err(internal)?;
        let grounds = Grounds::of(&mut tx, festival).await?;
        let mut new: Vec<ValidPerformance> =
            performances.into_iter().map(|performance| grounds.admit(performance)).collect::<Result<_, _>>()?;
        if let Some(ValidPerformance { artist, .. }) = find_clash(&mut new) {
            return Err(InvalidPerformance::StageTaken.about(&artist.0));
        }
        let mut old: Vec<(PerformanceId, String, i64)> =
            sqlx::query_as("SELECT id, artist, starts_at FROM performances WHERE festival_id = ?")
                .bind(festival)
                .fetch_all(&mut *tx)
                .await
                .map_err(internal)?;
        for performance in &new {
            let artist = performance.artist.0.to_lowercase();
            let same = old
                .iter()
                .enumerate()
                .filter(|(_, (_, name, _))| name.to_lowercase() == artist)
                .min_by_key(|(_, (.., starts_at))| starts_at.abs_diff(performance.period.starts_at))
                .map(|(at, _)| at);
            match same {
                Some(at) => update(&mut tx, festival, old.swap_remove(at).0, performance).await?,
                None => insert(&mut tx, festival, performance).await?,
            };
        }
        for (gone, ..) in old {
            sqlx::query("DELETE FROM performances WHERE id = ?")
                .bind(gone)
                .execute(&mut *tx)
                .await
                .map_err(internal)?;
        }
        tx.commit().await.map_err(internal)?;
        self.0.changed(festival, &[Subject::Schedule]);
        Ok(Response::new(ScheduleResponse { performances: load(&self.0.db, festival).await? }))
    }
}

type ScheduledRow = (u32, String, Option<String>, i64, i64, Option<u32>);

pub async fn seen_by(db: &SqlitePool, attendee: AttendeeId) -> Result<AttendeeSchedule, Status> {
    let festival: Option<(i64, i64)> = sqlx::query_as(
        "SELECT starts_at, ends_at FROM attendees JOIN festivals ON festivals.id = festival_id
         WHERE attendees.id = ? AND starts_at IS NOT NULL",
    )
    .bind(attendee)
    .fetch_optional(db)
    .await
    .map_err(internal)?;
    let rows: Vec<ScheduledRow> = sqlx::query_as(
        "SELECT performances.id, artist, places.name, starts_at, ends_at, remind_minutes_before
         FROM attendees
         JOIN performances ON performances.festival_id = attendees.festival_id
         LEFT JOIN places ON places.id = place_id
         LEFT JOIN interests ON performance_id = performances.id AND attendee_id = attendees.id
         WHERE attendees.id = ? ORDER BY starts_at, place_id, performances.id",
    )
    .bind(attendee)
    .fetch_all(db)
    .await
    .map_err(internal)?;
    let performance =
        |(id, artist, stage, starts_at, ends_at, remind_minutes_before): ScheduledRow| ScheduledPerformance {
            id,
            artist,
            stage: stage.unwrap_or_default(),
            period: Some(ValidPeriod { starts_at, ends_at }.into()),
            remind_minutes_before,
        };
    Ok(AttendeeSchedule {
        performances: rows.into_iter().map(performance).collect(),
        festival: festival.map(|(starts_at, ends_at)| ValidPeriod { starts_at, ends_at }.into()),
    })
}

async fn after_change(
    state: &AppState,
    attendee: AttendeeId,
    PerformanceId(id): PerformanceId,
) -> Result<ScheduledPerformance, Status> {
    let festival = sqlx::query_scalar("SELECT festival_id FROM attendees WHERE id = ?")
        .bind(attendee)
        .fetch_one(&state.db)
        .await
        .map_err(internal)?;
    state.changed(festival, &[Subject::Schedule]);
    let seen = seen_by(&state.db, attendee).await?;
    seen.performances.into_iter().find(|performance| performance.id == id).ok_or_else(not_on_the_schedule)
}

pub async fn mark(
    state: &AppState,
    attendee: AttendeeId,
    request: MarkInterestedRequest,
) -> Result<ScheduledPerformance, Status> {
    let performance = PerformanceId(request.performance_id);
    let minutes = request.remind_minutes_before.unwrap_or(USUAL_REMIND_MINUTES);
    let too_far = || Status::invalid_argument("Reminders come from 1 minute to 24 hours before");
    REMIND_MINUTES.contains(&minutes).ok_or_else(too_far)?;
    sqlx::query(
        "INSERT INTO interests (attendee_id, performance_id, remind_minutes_before)
         SELECT attendees.id, performances.id, ?1 FROM attendees
         JOIN performances ON performances.festival_id = attendees.festival_id
         WHERE attendees.id = ?2 AND performances.id = ?3
         ON CONFLICT (attendee_id, performance_id) DO UPDATE SET
             remind_minutes_before = excluded.remind_minutes_before,
             reminded_at = iif(
                 (SELECT starts_at FROM performances WHERE id = ?3) - 60 * ?1 > unixepoch(), NULL, reminded_at
             )",
    )
    .bind(minutes)
    .bind(attendee)
    .bind(performance)
    .execute(&state.db)
    .await
    .map_err(internal)?;
    after_change(state, attendee, performance).await
}

pub async fn unmark(
    state: &AppState,
    attendee: AttendeeId,
    request: UnmarkInterestedRequest,
) -> Result<ScheduledPerformance, Status> {
    let performance = PerformanceId(request.performance_id);
    sqlx::query("DELETE FROM interests WHERE attendee_id = ? AND performance_id = ?")
        .bind(attendee)
        .bind(performance)
        .execute(&state.db)
        .await
        .map_err(internal)?;
    after_change(state, attendee, performance).await
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use evd_proto::v1::attendees_server::Attendees;
    use evd_proto::v1::places_server::Places;
    use evd_proto::v1::{AttendeeScheduleRequest, DeletePlaceRequest, Period};
    use tonic::Code;

    use super::*;
    use crate::analytics::Analytics;
    use crate::apple::Apple;
    use crate::attendees::SessionToken;
    use crate::config::{Config, Database};

    const HERE: FestivalId = FestivalId(1);
    const ANA: &str = "ana";
    const MIHAI: &str = "mihai";
    const HOUR: i64 = 60 * 60;

    async fn run(api: &Api, statement: &'static str) {
        sqlx::query(statement).execute(&api.0.db).await.unwrap();
    }

    async fn api() -> Api {
        let config = Config::from_env().unwrap();
        let db = Database::Demo.open().await.unwrap();
        let api = Api(AppState::new(db, Analytics::spawn(&config.clickhouse), Apple::default(), Default::default()));
        run(&api, "INSERT INTO festivals (id, name) VALUES (2, 'Lakeside')").await;
        run(&api, "UPDATE festivals SET starts_at = 0, ends_at = 10 * 3600 WHERE id = 1").await;
        run(
            &api,
            "INSERT INTO places (id, name, kind, festival_id)
             VALUES (1, 'Main stage', 1, 1), (2, 'Forest stage', 1, 1), (3, 'Bar', 2, 1), (4, 'Raft', 1, 2)",
        )
        .await;
        run(&api, "INSERT INTO attendees (id, festival_id, apple_id) VALUES (1, 1, 'ana'), (2, 2, 'mihai')").await;
        for (attendee, token) in [(1, ANA), (2, MIHAI)] {
            sqlx::query("INSERT INTO sessions (token_hash, attendee_id) VALUES (?, ?)")
                .bind(SessionToken(token.into()).hash())
                .bind(attendee)
                .execute(&api.0.db)
                .await
                .unwrap();
        }
        api
    }

    fn seconds(starts_at: i64, ends_at: i64) -> Option<Period> {
        Some(ValidPeriod { starts_at, ends_at }.into())
    }

    fn act(artist: &str, stage: u32, hours: RangeInclusive<i64>) -> Performance {
        Performance {
            festival_id: HERE.0,
            artist: artist.into(),
            place_id: Some(stage),
            period: seconds(hours.start() * HOUR, hours.end() * HOUR),
            ..Default::default()
        }
    }

    async fn save(api: &Api, performance: Performance) -> Result<Performance, Code> {
        api.save(Request::new(performance)).await.map(Response::into_inner).map_err(|refused| refused.code())
    }

    async fn replace(api: &Api, performances: Vec<Performance>) -> Result<Vec<Performance>, Code> {
        let request = ReplaceScheduleRequest { festival_id: HERE.0, performances };
        api.replace(Request::new(request))
            .await
            .map(|reply| reply.into_inner().performances)
            .map_err(|refused| refused.code())
    }

    fn signed<T>(token: &str, message: T) -> Request<T> {
        let mut request = Request::new(message);
        request.metadata_mut().insert("authorization", format!("Bearer {token}").parse().unwrap());
        request
    }

    async fn mark(api: &Api, token: &str, performance_id: u32, minutes: Option<u32>) -> Result<Option<u32>, Code> {
        let request = MarkInterestedRequest { performance_id, remind_minutes_before: minutes };
        let marked = api.mark_interested(signed(token, request)).await;
        marked.map(|marked| marked.into_inner().remind_minutes_before).map_err(|refused| refused.code())
    }

    async fn seen(api: &Api, token: &str) -> Vec<(String, String, Option<u32>)> {
        let seen = Attendees::schedule(api, signed(token, AttendeeScheduleRequest {})).await.unwrap().into_inner();
        seen.performances.into_iter().map(|p| (p.artist, p.stage, p.remind_minutes_before)).collect()
    }

    async fn is_reminded(api: &Api) -> bool {
        sqlx::query_scalar("SELECT reminded_at IS NOT NULL FROM interests").fetch_one(&api.0.db).await.unwrap()
    }

    #[tokio::test]
    async fn artists_need_a_free_stage_of_the_event_while_it_is_on() {
        let api = api().await;
        let irina = save(&api, act(" Irina ", 1, 1..=2)).await.unwrap();
        assert_eq!(irina, Performance { id: irina.id, ..act("Irina", 1, 1..=2) });

        for (wrong, code) in [
            (act(" ", 1, 3..=4), Code::InvalidArgument),
            (act("Golan", 3, 3..=4), Code::InvalidArgument),
            (act("Golan", 4, 3..=4), Code::InvalidArgument),
            (Performance { place_id: None, ..act("Golan", 1, 3..=4) }, Code::InvalidArgument),
            (Performance { period: None, ..act("Golan", 1, 3..=4) }, Code::InvalidArgument),
            (act("Golan", 1, 4..=4), Code::InvalidArgument),
            (act("Golan", 1, 9..=11), Code::InvalidArgument),
            (Performance { period: seconds(HOUR + 1, HOUR + 2), ..act("Golan", 1, 1..=2) }, Code::FailedPrecondition),
            (Performance { id: 99, ..act("Golan", 1, 3..=4) }, Code::NotFound),
            (Performance { festival_id: 9, ..act("Golan", 1, 3..=4) }, Code::NotFound),
        ] {
            assert_eq!(save(&api, wrong.clone()).await, Err(code), "{wrong:?}");
        }
        for free in [act("Golan", 1, 2..=3), act("Golan", 2, 1..=2)] {
            assert!(save(&api, free.clone()).await.is_ok(), "{free:?}");
        }
        let longer = Performance { id: irina.id, ..act("Irina", 1, 0..=2) };
        assert_eq!(save(&api, longer.clone()).await, Ok(longer));
    }

    #[tokio::test]
    async fn a_new_schedule_keeps_who_is_interested_in_the_artists_that_stay() {
        let api = api().await;
        let first = replace(&api, vec![act("Irina", 1, 1..=2), act("Golan", 1, 2..=3), act("Golan", 1, 7..=8)]).await;
        let [irina, _, golan_late] = first.unwrap().try_into().unwrap();
        assert_eq!(mark(&api, ANA, golan_late.id, Some(10)).await, Ok(Some(10)));
        run(&api, "UPDATE interests SET reminded_at = CURRENT_TIMESTAMP").await;

        let clash = vec![act("Subcarpati", 1, 1..=5), act("Golan", 1, 2..=3)];
        assert_eq!(replace(&api, clash).await, Err(Code::FailedPrecondition));
        assert_eq!(seen(&api, ANA).await.len(), 3);

        let same_time = replace(&api, vec![act("GOLAN", 2, 7..=9), act("Subcarpati", 1, 1..=2)]).await.unwrap();
        assert_eq!(same_time[1], Performance { id: golan_late.id, interested: 1, ..act("GOLAN", 2, 7..=9) });
        assert!(same_time.iter().all(|performance| performance.id != irina.id));
        assert!(is_reminded(&api).await);

        replace(&api, vec![act("Golan", 2, 8..=9)]).await.unwrap();
        assert_eq!(seen(&api, ANA).await, [("Golan".into(), "Forest stage".into(), Some(10))]);
        assert!(!is_reminded(&api).await);
    }

    #[tokio::test]
    async fn attendees_choose_what_to_be_reminded_of_and_how_long_before() {
        let api = api().await;
        let id = save(&api, act("Irina", 1, 1..=2)).await.unwrap().id;
        assert_eq!(seen(&api, ANA).await, [("Irina".into(), "Main stage".into(), None)]);
        assert_eq!(seen(&api, MIHAI).await, []);
        for (token, festival) in [(ANA, seconds(0, 10 * HOUR)), (MIHAI, None)] {
            let schedule = Attendees::schedule(&api, signed(token, AttendeeScheduleRequest {})).await.unwrap();
            assert_eq!(schedule.into_inner().festival, festival);
        }

        assert_eq!(mark(&api, ANA, id, None).await, Ok(Some(USUAL_REMIND_MINUTES)));
        assert_eq!(mark(&api, ANA, id, Some(90)).await, Ok(Some(90)));
        for minutes in [0, 24 * 60 + 1] {
            assert_eq!(mark(&api, ANA, id, Some(minutes)).await, Err(Code::InvalidArgument));
        }
        assert_eq!(mark(&api, MIHAI, id, None).await, Err(Code::NotFound));
        assert_eq!(mark(&api, "nobody", id, None).await, Err(Code::Unauthenticated));
        assert_eq!(load(&api.0.db, HERE).await.unwrap()[0].interested, 1);

        let unmark = UnmarkInterestedRequest { performance_id: id };
        let unmarked = api.unmark_interested(signed(ANA, unmark)).await.unwrap().into_inner();
        assert_eq!(unmarked.remind_minutes_before, None);
        assert_eq!(load(&api.0.db, HERE).await.unwrap()[0].interested, 0);
    }

    #[tokio::test]
    async fn a_later_reminder_comes_again_and_a_missed_one_does_not() {
        let api = api().await;
        run(&api, "UPDATE festivals SET starts_at = NULL, ends_at = NULL").await;
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap();
        let soon = i64::try_from((now + Duration::from_secs(20 * 60)).as_secs()).unwrap();
        let soon = Performance { period: seconds(soon, soon + HOUR), ..act("Irina", 1, 1..=2) };
        let id = save(&api, soon).await.unwrap().id;
        mark(&api, ANA, id, None).await.unwrap();
        run(&api, "UPDATE interests SET reminded_at = CURRENT_TIMESTAMP").await;

        mark(&api, ANA, id, Some(60)).await.unwrap();
        assert!(is_reminded(&api).await);
        mark(&api, ANA, id, Some(10)).await.unwrap();
        assert!(!is_reminded(&api).await);
    }

    #[tokio::test]
    async fn deleting_a_stage_leaves_its_artists_without_one() {
        let api = api().await;
        let irina = save(&api, act("Irina", 1, 1..=2)).await.unwrap();
        let live = api.0.live(HERE);
        live.take_changes();
        Places::delete(&api, Request::new(DeletePlaceRequest { id: 1 })).await.unwrap();
        assert!(live.take_changes().contains(&Subject::Schedule));
        assert_eq!(load(&api.0.db, HERE).await.unwrap(), [Performance { place_id: None, ..irina.clone() }]);
        assert_eq!(seen(&api, ANA).await, [("Irina".into(), String::new(), None)]);

        Schedule::delete(&api, Request::new(DeletePerformanceRequest { id: irina.id })).await.unwrap();
        assert_eq!(live.take_changes(), [Subject::Schedule]);
        assert_eq!(seen(&api, ANA).await, []);
    }
}
