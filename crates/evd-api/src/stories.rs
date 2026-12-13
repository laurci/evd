use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use evd_proto::v1::{AttendeeStories, AttendeeStoriesRequest, MediaFiles, PlaceKind, Story, StoryShow};
use evd_protocol::BasestationId;
use sqlx::SqlitePool;
use tonic::Status;

use crate::attendance::{self, stops_of};
use crate::attendees::AttendeeId;
use crate::days::{FestivalDay, UtcOffset, from_unix, now, to_unix};
use crate::festivals::{FestivalId, ValidPeriod};
use crate::grpc::{internal, no_history};
use crate::history::Visit;
use crate::media::{MediaFile, broken};
use crate::schedule::PerformanceId;
use crate::state::AppState;

#[derive(Debug, PartialEq, Eq)]
struct Show {
    id: PerformanceId,
    stage: BasestationId,
    artist: String,
    period: ValidPeriod,
}

#[derive(Debug, PartialEq, Eq)]
struct Stop<'a> {
    station: BasestationId,
    period: ValidPeriod,
    show: Option<&'a Show>,
}

fn by_day(stop: Visit, clock: UtcOffset) -> impl Iterator<Item = (FestivalDay, Visit)> {
    let mut from = to_unix(stop.arrived_at);
    let until = to_unix(stop.left_at);
    std::iter::from_fn(move || {
        (from < until).then(|| {
            let day = clock.day_of(from);
            let end = clock.period_of(day).ends_at.min(until);
            let part = Visit { arrived_at: from_unix(from), left_at: from_unix(end), ..stop };
            from = end;
            (day, part)
        })
    })
}

/// Waiting for a show belongs to it, and so does staying after it, until the next one starts.
fn by_show<'a>(visit: &Visit, shows: &'a [Show]) -> Vec<Stop<'a>> {
    let mut seen: Vec<&Show> = shows
        .iter()
        .filter(|show| show.period.time_of(show.stage, std::slice::from_ref(visit)).is_some())
        .filter(|show| show.stage == visit.station)
        .collect();
    seen.sort_by_key(|show| show.period.starts_at);
    let (arrived_at, left_at) = (to_unix(visit.arrived_at), to_unix(visit.left_at));
    let stop =
        |starts_at, ends_at, show| Stop { station: visit.station, period: ValidPeriod { starts_at, ends_at }, show };
    if seen.is_empty() {
        return vec![stop(arrived_at, left_at, None)];
    }
    let next_starts = seen.iter().skip(1).map(|show| show.period.starts_at).chain([left_at]);
    let starts = std::iter::once(arrived_at).chain(seen.iter().skip(1).map(|show| show.period.starts_at));
    seen.iter().zip(starts.zip(next_starts)).map(|(&show, (from, to))| stop(from, to, Some(show))).collect()
}

/// In an order that is always the same for one person, and different for everyone else.
fn shuffle(media: &mut [String], attendee: AttendeeId) {
    media.sort_by_cached_key(|file| {
        let mut hasher = DefaultHasher::new();
        (attendee.public(), file).hash(&mut hasher);
        hasher.finish()
    });
}

const fn items_for(period: ValidPeriod) -> usize {
    match (period.ends_at - period.starts_at) / 60 {
        ..20 => 2,
        20..45 => 3,
        45.. => 4,
    }
}

async fn load_shows(db: &SqlitePool, festival: FestivalId) -> sqlx::Result<Vec<Show>> {
    let rows: Vec<(PerformanceId, u16, String, i64, i64)> = sqlx::query_as(
        "SELECT id, place_id, artist, starts_at, ends_at FROM performances
         WHERE festival_id = ? AND place_id IS NOT NULL",
    )
    .bind(festival)
    .fetch_all(db)
    .await?;
    let show = |(id, stage, artist, starts_at, ends_at)| Show {
        id,
        stage: BasestationId(stage),
        artist,
        period: ValidPeriod { starts_at, ends_at },
    };
    Ok(rows.into_iter().map(show).collect())
}

async fn load_media(
    db: &SqlitePool,
    festival: FestivalId,
    attendee: AttendeeId,
) -> sqlx::Result<HashMap<PerformanceId, Vec<String>>> {
    let rows: Vec<(PerformanceId, String)> = sqlx::query_as(
        "SELECT performance_id, file FROM media JOIN performances ON performances.id = performance_id
         WHERE festival_id = ?",
    )
    .bind(festival)
    .fetch_all(db)
    .await?;
    let mut media: HashMap<PerformanceId, Vec<String>> = HashMap::new();
    for (show, file) in rows {
        media.entry(show).or_default().push(file);
    }
    for files in media.values_mut() {
        shuffle(files, attendee);
    }
    Ok(media)
}

async fn load_places(
    db: &SqlitePool,
    festival: FestivalId,
) -> sqlx::Result<HashMap<BasestationId, (String, PlaceKind)>> {
    let rows: Vec<(u16, String, i32)> =
        sqlx::query_as("SELECT id, name, kind FROM places WHERE festival_id = ?").bind(festival).fetch_all(db).await?;
    let place = |(id, name, kind)| (BasestationId(id), (name, PlaceKind::try_from(kind).unwrap_or_default()));
    Ok(rows.into_iter().map(place).collect())
}

pub async fn seen_by(
    state: &AppState,
    attendee: AttendeeId,
    request: AttendeeStoriesRequest,
) -> Result<AttendeeStories, Status> {
    let clock = UtcOffset::try_from(request.utc_offset_minutes)?;
    let festival: FestivalId = sqlx::query_scalar("SELECT festival_id FROM attendees WHERE id = ?")
        .bind(attendee)
        .fetch_one(&state.db)
        .await
        .map_err(internal)?;
    let shows = load_shows(&state.db, festival).await.map_err(internal)?;
    let places = load_places(&state.db, festival).await.map_err(internal)?;
    let mut media = load_media(&state.db, festival, attendee).await.map_err(internal)?;

    let visits = stops_of(state, festival, attendee).await?;
    let is_ready = |(day, _): &(FestivalDay, Visit)| clock.morning_after(*day) <= now();
    let ready = visits.into_iter().flat_map(|visit| by_day(visit, clock)).filter(is_ready);
    let mut stories = Vec::new();
    for Stop { station, period, show } in ready.flat_map(|(_, visit)| by_show(&visit, &shows)) {
        let Some((place, kind)) = places.get(&station) else { continue };
        if *kind == PlaceKind::Toilets {
            continue;
        }
        let picked = show.and_then(|show| media.get_mut(&show.id)).map_or_default(|files| {
            let count = items_for(period).min(files.len());
            files.drain(..count).collect::<Vec<_>>()
        });
        let picked = picked.iter().map(|file| file.parse::<MediaFile>().map(MediaFiles::from));
        let show = match show {
            Some(show) => {
                let crowd = attendance::Show { festival, stage: station, period: show.period };
                let people = state.crowds.size(&state.analytics, crowd).await.map_err(no_history)?;
                Some(StoryShow { artist: show.artist.clone(), people: u32::try_from(people).unwrap_or(u32::MAX) })
            }
            None => None,
        };
        stories.push(Story {
            place_id: station.0.into(),
            place: place.clone(),
            kind: (*kind).into(),
            period: Some(period.into()),
            show,
            media: picked.collect::<Result<_, _>>().map_err(broken)?,
        });
    }
    Ok(AttendeeStories { stories })
}

#[cfg(test)]
pub mod testing {
    use evd_protocol::BraceletId;
    use sqlx::AssertSqlSafe;
    use tempfile::TempDir;

    use super::*;
    use crate::analytics::Analytics;
    use crate::apple::Apple;
    use crate::config::Database;
    use crate::history::SimulatedHistory;

    pub const MAIN: BasestationId = BasestationId(7);
    pub const BAR: BasestationId = BasestationId(8);
    pub const RAP: BasestationId = BasestationId(9);
    pub const TOILETS: BasestationId = BasestationId(10);
    pub const ANA: u32 = 1;
    pub const MIHAI: u32 = 2;

    pub struct Night {
        pub state: AppState,
        pub history: SimulatedHistory,
        pub evening: i64,
        _media: TempDir,
    }

    pub const CLOCK: i32 = 120;

    /// The evening before yesterday, at 18:00 for someone two hours ahead of UTC.
    pub fn evening() -> i64 {
        let clock = UtcOffset::try_from(CLOCK).unwrap();
        clock.period_of(clock.day_of(now() - 2 * 24 * 60 * 60)).starts_at + 12 * 60 * 60
    }

    pub async fn run(state: &AppState, statement: impl Into<String>) {
        sqlx::query(AssertSqlSafe(statement.into())).execute(&state.db).await.unwrap();
    }

    pub async fn night() -> Night {
        let history = SimulatedHistory::new(FestivalId(1));
        let db = Database::Demo.open().await.unwrap();
        let mut state = AppState::new(db, Analytics::Simulated(history.clone()), Apple::default(), Default::default());
        let media = tempfile::tempdir().unwrap();
        state.media_dir = media.path().into();
        let evening = evening();
        run(
            &state,
            "INSERT INTO places (id, name, kind, festival_id)
             VALUES (7, 'Main Stage', 1, 1), (8, 'Beer Garden', 2, 1), (9, 'Rap Stage', 1, 1), (10, 'Toilets', 7, 1)",
        )
        .await;
        for (id, artist, place, from, to) in
            [(1, "Paris Texas", 7, 60, 120), (2, "Fred again..", 7, 300, 390), (3, "Little Simz", 9, 180, 240)]
        {
            run(
                &state,
                format!(
                    "INSERT INTO performances (id, festival_id, artist, place_id, starts_at, ends_at)
                     VALUES ({id}, 1, '{artist}', {place}, {}, {})",
                    evening + from * 60,
                    evening + to * 60
                ),
            )
            .await;
        }
        for attendee in [ANA, MIHAI] {
            let bracelet = BraceletId::from_serial(attendee);
            run(
                &state,
                format!("INSERT INTO attendees (id, festival_id, apple_id) VALUES ({attendee}, 1, '{attendee}')"),
            )
            .await;
            run(
                &state,
                format!(
                    "INSERT INTO bracelets (festival_id, id, display_name, attendee_id)
                     VALUES (1, '{bracelet}', 'someone', {attendee})"
                ),
            )
            .await;
        }
        run(&state, "UPDATE worn SET starts_at = 0").await;
        Night { state, history, evening, _media: media }
    }

    impl Night {
        pub fn walk(&self, attendee: u32, visits: &[(BasestationId, i64, i64)]) {
            let bracelet = BraceletId::from_serial(attendee);
            for &(station, from, to) in visits {
                self.history.arrive(bracelet, station, from_unix(self.evening + from * 60));
                self.history.leave(bracelet, from_unix(self.evening + to * 60));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::testing::{ANA, BAR, CLOCK, MAIN, MIHAI, Night, RAP, TOILETS, night, run};
    use super::*;

    async fn stories(night: &Night, attendee: u32) -> Vec<Story> {
        let attendee = evd_protocol::AttendeeId(attendee).into();
        seen_by(&night.state, attendee, AttendeeStoriesRequest { utc_offset_minutes: CLOCK }).await.unwrap().stories
    }

    fn names(stories: &[Story]) -> Vec<&str> {
        stories.iter().map(|story| story.show.as_ref().map_or(story.place.as_str(), |show| &show.artist)).collect()
    }

    async fn upload(night: &Night, show: u32, count: u128) {
        for number in 0..count {
            let file = format!("{:032x}.jpg", (u128::from(show) << 64) + number);
            run(&night.state, format!("INSERT INTO media (performance_id, file) VALUES ({show}, '{file}')")).await;
        }
    }

    #[tokio::test]
    async fn stories_follow_the_night_from_stop_to_stop() {
        let night = night().await;
        night.walk(ANA, &[(MAIN, 50, 110), (BAR, 112, 170), (TOILETS, 170, 178), (RAP, 180, 235), (MAIN, 290, 400)]);
        night.walk(MIHAI, &[(MAIN, 60, 118)]);
        for show in [1, 2, 3] {
            upload(&night, show, 30).await;
        }

        let ana = stories(&night, ANA).await;
        assert_eq!(names(&ana), ["Paris Texas", "Beer Garden", "Little Simz", "Fred again.."]);
        assert_eq!(ana.iter().map(|story| story.media.len()).collect::<Vec<_>>(), [4, 0, 4, 4]);
        assert_eq!(
            ana.iter().map(|story| story.show.as_ref().map(|show| show.people)).collect::<Vec<_>>(),
            [Some(2), None, Some(1), Some(1)]
        );
        assert_eq!(stories(&night, ANA).await, ana, "the same ones every time");

        let mihai = stories(&night, MIHAI).await;
        assert_eq!(names(&mihai), ["Paris Texas"]);
        assert_ne!(mihai[0].media, ana[0].media, "everyone gets others");
    }

    #[tokio::test]
    async fn coming_back_to_a_show_brings_other_media_and_staying_for_two_gives_two_stories() {
        let night = night().await;
        night.walk(ANA, &[(MAIN, 60, 75), (BAR, 75, 95), (MAIN, 95, 400)]);
        upload(&night, 1, 5).await;

        let ana = stories(&night, ANA).await;
        assert_eq!(names(&ana), ["Paris Texas", "Beer Garden", "Paris Texas", "Fred again.."]);
        assert_eq!(ana.iter().map(|story| story.media.len()).collect::<Vec<_>>(), [2, 0, 3, 0]);
        let covers: HashSet<_> = ana.iter().flat_map(|story| &story.media).map(|files| &files.cover).collect();
        assert_eq!(covers.len(), 5, "nothing is there twice");
        let period = |minutes: [i64; 2]| {
            let [starts_at, ends_at] = minutes.map(|minute| night.evening + minute * 60);
            Some(ValidPeriod { starts_at, ends_at }.into())
        };
        assert_eq!(ana[2].period, period([95, 300]), "until the next show");
        assert_eq!(ana[3].period, period([300, 400]));
    }

    #[tokio::test]
    async fn stories_wait_for_the_next_morning_and_for_whoever_wore_the_bracelet() {
        let night = night().await;
        let today = now();
        let bracelet = evd_protocol::BraceletId::from_serial(ANA);
        night.history.arrive(bracelet, BAR, from_unix(today - 20 * 60));
        assert_eq!(stories(&night, ANA).await, []);

        night.walk(MIHAI, &[(MAIN, 60, 118)]);
        let changed_hands = night.evening + 110 * 60;
        run(&night.state, format!("UPDATE worn SET starts_at = {changed_hands} WHERE attendee_id = {MIHAI}")).await;
        let mihai = stories(&night, MIHAI).await;
        let [story] = mihai.as_slice() else { panic!("one stop") };
        assert_eq!(story.period.unwrap().starts_at.unwrap().seconds, changed_hands);
    }

    #[test]
    fn a_long_stay_is_cut_where_the_day_ends() {
        let clock = UtcOffset::try_from(CLOCK).unwrap();
        let evening = testing::evening();
        let stay = Visit { station: BAR, arrived_at: from_unix(evening), left_at: from_unix(evening + 18 * 60 * 60) };
        let parts: Vec<_> = by_day(stay, clock).map(|(_, part)| part.length().as_secs() / 3600).collect();
        assert_eq!(parts, [12, 6]);
    }
}
