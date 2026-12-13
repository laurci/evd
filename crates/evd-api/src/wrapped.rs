use std::collections::HashMap;
use std::time::Duration;

use evd_proto::v1::{PlaceTime, SeenArtist, Wrapped, WrappedRequest, WrappedResponse};
use evd_protocol::BasestationId;
use sqlx::SqlitePool;
use tonic::Status;

use crate::attendance::stops_of;
use crate::attendees::AttendeeId;
use crate::days::{FestivalDay, UtcOffset, now, timestamp, to_unix};
use crate::festivals::{FestivalId, ValidPeriod};
use crate::grpc::internal;
use crate::history::Visit;
use crate::state::AppState;

struct Festival {
    id: FestivalId,
    name: String,
    period: ValidPeriod,
}

async fn finished_festival(db: &SqlitePool, attendee: AttendeeId) -> Result<Option<Festival>, Status> {
    let row: Option<(FestivalId, String, i64, i64)> = sqlx::query_as(
        "SELECT festivals.id, name, starts_at, ends_at FROM attendees JOIN festivals ON festivals.id = festival_id
         WHERE attendees.id = ? AND ends_at <= ?",
    )
    .bind(attendee)
    .bind(now())
    .fetch_optional(db)
    .await
    .map_err(internal)?;
    Ok(row.map(|(id, name, starts_at, ends_at)| Festival { id, name, period: ValidPeriod { starts_at, ends_at } }))
}

fn in_minutes(time: Duration) -> u32 {
    u32::try_from(time.as_secs() / 60).unwrap_or(u32::MAX)
}

type PerformanceRow = (String, String, u16, i64, i64);

/// An artist with more than one show is there once, on the stage of the show they heard the most of.
fn seen_artists(performances: Vec<PerformanceRow>, visits: &[Visit]) -> Vec<SeenArtist> {
    let mut shows: Vec<(Duration, String, String)> = performances
        .into_iter()
        .filter_map(|(artist, stage, station, starts_at, ends_at)| {
            let time = ValidPeriod { starts_at, ends_at }.time_of(BasestationId(station), visits)?;
            Some((time, artist, stage))
        })
        .collect();
    shows.sort_by_key(|&(time, ..)| std::cmp::Reverse(time));
    let mut artists: Vec<(Duration, String, String)> = Vec::new();
    for (time, artist, stage) in shows {
        match artists.iter_mut().find(|(_, seen, _)| *seen == artist) {
            Some((total, ..)) => *total += time,
            None => artists.push((time, artist, stage)),
        }
    }
    artists.sort_by_key(|&(time, ..)| std::cmp::Reverse(time));
    artists.into_iter().map(|(time, artist, stage)| SeenArtist { artist, stage, minutes: in_minutes(time) }).collect()
}

fn place_times(places: Vec<(u16, String, i32)>, visits: &[Visit]) -> Vec<PlaceTime> {
    let mut times: HashMap<BasestationId, Duration> = HashMap::new();
    for visit in visits {
        *times.entry(visit.station).or_default() += visit.length();
    }
    let mut places: Vec<(Duration, PlaceTime)> = places
        .into_iter()
        .filter_map(|(station, place, kind)| {
            let time = *times.get(&BasestationId(station))?;
            Some((time, PlaceTime { place, kind, minutes: in_minutes(time) }))
        })
        .collect();
    places.sort_by_key(|&(time, _)| std::cmp::Reverse(time));
    places.into_iter().map(|(_, place)| place).collect()
}

fn latest(nights: &HashMap<FestivalDay, i64>, clock: UtcOffset) -> Option<i64> {
    let into_the_night = |&(&day, &left_at): &(&FestivalDay, &i64)| left_at - clock.period_of(day).starts_at;
    nights.iter().max_by_key(into_the_night).map(|(_, &left_at)| left_at)
}

pub async fn of(state: &AppState, attendee: AttendeeId, request: WrappedRequest) -> Result<WrappedResponse, Status> {
    let clock = UtcOffset::try_from(request.utc_offset_minutes)?;
    let Some(festival) = finished_festival(&state.db, attendee).await? else { return Ok(WrappedResponse::default()) };

    let mut visits = stops_of(state, festival.id, attendee).await?;
    visits.retain(|visit| festival.period.shared_with(visit) > Duration::ZERO);
    if visits.is_empty() {
        return Ok(WrappedResponse::default());
    }

    let mut nights: HashMap<FestivalDay, i64> = HashMap::new();
    for visit in &visits {
        let left_at = to_unix(visit.left_at) - 1;
        let last = nights.entry(clock.day_of(left_at)).or_insert(left_at);
        *last = left_at.max(*last);
    }
    let performances: Vec<PerformanceRow> = sqlx::query_as(
        "SELECT artist, places.name, place_id, starts_at, ends_at FROM performances JOIN places ON places.id = place_id
         WHERE performances.festival_id = ? ORDER BY starts_at",
    )
    .bind(festival.id)
    .fetch_all(&state.db)
    .await
    .map_err(internal)?;
    let places = sqlx::query_as("SELECT id, name, kind FROM places WHERE festival_id = ?")
        .bind(festival.id)
        .fetch_all(&state.db)
        .await
        .map_err(internal)?;
    let people = sqlx::query_scalar(
        "SELECT COUNT(DISTINCT attendee_id) FROM worn JOIN attendees ON attendees.id = attendee_id
         WHERE festival_id = ?",
    )
    .bind(festival.id)
    .fetch_one(&state.db)
    .await
    .map_err(internal)?;
    let walks = visits.array_windows().filter(|[from, to]| from.station != to.station).count();
    Ok(WrappedResponse {
        wrapped: Some(Wrapped {
            festival: festival.name,
            period: Some(festival.period.into()),
            minutes: in_minutes(visits.iter().map(Visit::length).sum()),
            days: u32::try_from(nights.len()).unwrap_or(u32::MAX),
            walks: u32::try_from(walks).unwrap_or(u32::MAX),
            artists: seen_artists(performances, &visits),
            places: place_times(places, &visits),
            latest: latest(&nights, clock).map(timestamp),
            people,
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stories::testing::{ANA, BAR, CLOCK, MAIN, MIHAI, Night, RAP, night, run};

    async fn wrapped(night: &Night, attendee: u32) -> Option<Wrapped> {
        let attendee = evd_protocol::AttendeeId(attendee).into();
        of(&night.state, attendee, WrappedRequest { utc_offset_minutes: CLOCK }).await.unwrap().wrapped
    }

    #[tokio::test]
    async fn the_festival_is_wrapped_when_it_is_over() {
        let night = night().await;
        night.walk(ANA, &[(MAIN, 60, 120), (BAR, 122, 152), (RAP, 180, 210), (MAIN, 300, 380)]);
        assert_eq!(wrapped(&night, ANA).await, None, "a festival without dates");
        let dates =
            |from: i64, to: i64| format!("UPDATE festivals SET starts_at = {from}, ends_at = {to} WHERE id = 1");
        run(&night.state, dates(night.evening, now() + 60)).await;
        assert_eq!(wrapped(&night, ANA).await, None, "a festival that isn't over");

        run(&night.state, dates(night.evening, night.evening + 600 * 60)).await;
        let ana = wrapped(&night, ANA).await.unwrap();
        assert_eq!((ana.minutes, ana.days, ana.walks, ana.people), (200, 1, 3, 2));
        let artists: Vec<_> = ana.artists.iter().map(|seen| (seen.artist.as_str(), seen.minutes)).collect();
        assert_eq!(artists, [("Fred again..", 80), ("Paris Texas", 60), ("Little Simz", 30)]);
        let places: Vec<_> = ana.places.iter().map(|place| (place.place.as_str(), place.minutes)).collect();
        assert_eq!(places.first(), Some(&("Main Stage", 140)));
        assert_eq!(ana.latest.unwrap().seconds, night.evening + 380 * 60 - 1);
        assert_eq!(wrapped(&night, MIHAI).await, None, "nobody heard them");
    }

    #[tokio::test]
    async fn an_artist_with_two_shows_is_wrapped_once() {
        let night = night().await;
        let evening = night.evening;
        run(&night.state, "UPDATE performances SET artist = 'Paris Texas' WHERE artist = 'Little Simz'").await;
        run(
            &night.state,
            format!("UPDATE festivals SET starts_at = {evening}, ends_at = {} WHERE id = 1", evening + 600 * 60),
        )
        .await;
        night.walk(ANA, &[(MAIN, 90, 120), (RAP, 180, 235), (MAIN, 300, 360)]);

        let ana = wrapped(&night, ANA).await.unwrap();
        let artists: Vec<_> =
            ana.artists.iter().map(|seen| (seen.artist.as_str(), seen.stage.as_str(), seen.minutes)).collect();
        assert_eq!(artists, [("Paris Texas", "Rap Stage", 85), ("Fred again..", "Main Stage", 60)]);
    }
}
