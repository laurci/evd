use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use evd_protocol::{BasestationId, BraceletId};
use sqlx::SqlitePool;
use tokio::sync::OnceCell;
use tonic::Status;

use crate::analytics::Analytics;
use crate::attendees::AttendeeId;
use crate::days::from_unix;
use crate::festivals::{FestivalId, ValidPeriod};
use crate::grpc::{internal, no_history};
use crate::history::Visit;
use crate::state::AppState;

const STOPPED_AFTER: Duration = Duration::from_secs(5 * 60);
const LONGEST_DETOUR: Duration = Duration::from_secs(10 * 60);

impl ValidPeriod {
    const fn length(self) -> Duration {
        Duration::from_secs(self.ends_at.saturating_sub(self.starts_at).unsigned_abs())
    }

    const fn is_seen_in(self, time: Duration) -> bool {
        time.as_secs() >= STOPPED_AFTER.as_secs() || time.as_secs() >= self.length().as_secs() / 2
    }

    pub fn shared_with(self, visit: &Visit) -> Duration {
        let from = visit.arrived_at.max(from_unix(self.starts_at));
        visit.left_at.min(from_unix(self.ends_at)).duration_since(from).unwrap_or_default()
    }

    pub fn time_of(self, stage: BasestationId, visits: &[Visit]) -> Option<Duration> {
        let there = visits.iter().filter(|visit| visit.station == stage);
        let time = there.map(|visit| self.shared_with(visit)).sum();
        self.is_seen_in(time).then_some(time)
    }
}

impl Visit {
    pub fn length(&self) -> Duration {
        self.left_at.duration_since(self.arrived_at).unwrap_or_default()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Show {
    pub festival: FestivalId,
    pub stage: BasestationId,
    pub period: ValidPeriod,
}

#[derive(Default)]
pub struct Crowds(Mutex<HashMap<Show, Arc<OnceCell<usize>>>>);

impl Crowds {
    /// Only for shows that are over, because it is kept.
    pub async fn size(&self, analytics: &Analytics, show: Show) -> clickhouse::error::Result<usize> {
        let size = self.0.lock().unwrap_or_else(PoisonError::into_inner).entry(show).or_default().clone();
        size.get_or_try_init(|| count(analytics, show)).await.copied()
    }
}

async fn count(analytics: &Analytics, show: Show) -> clickhouse::error::Result<usize> {
    let time = from_unix(show.period.starts_at)..from_unix(show.period.ends_at);
    let history = analytics.history(show.festival, time).await?;
    Ok(history.iter().filter(|person| show.period.time_of(show.stage, &person.visits).is_some()).count())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Worn {
    bracelet: BraceletId,
    period: ValidPeriod,
}

impl Worn {
    fn part_of(self, visit: &Visit) -> Option<Visit> {
        let arrived_at = visit.arrived_at.max(from_unix(self.period.starts_at));
        let left_at = visit.left_at.min(from_unix(self.period.ends_at));
        (arrived_at < left_at).then_some(Visit { arrived_at, left_at, ..*visit })
    }
}

async fn worn_by(db: &SqlitePool, attendee: AttendeeId) -> sqlx::Result<Vec<Worn>> {
    let rows: Vec<(String, i64, i64)> =
        sqlx::query_as("SELECT bracelet_id, starts_at, coalesce(ends_at, unixepoch()) FROM worn WHERE attendee_id = ?")
            .bind(attendee)
            .fetch_all(db)
            .await?;
    let worn = |(bracelet, starts_at, ends_at): (String, i64, i64)| {
        Some(Worn { bracelet: bracelet.parse().ok()?, period: ValidPeriod { starts_at, ends_at } })
    };
    Ok(rows.into_iter().filter_map(worn).collect())
}

/// Forgets places that someone only walked past, so that a short detour doesn't split a stop in two.
fn stops(visits: Vec<Visit>) -> Vec<Visit> {
    let mut stops: Vec<Visit> = Vec::new();
    for visit in visits {
        let is_back = |stop: &Visit| {
            let away = visit.arrived_at.duration_since(stop.left_at).unwrap_or_default();
            stop.station == visit.station && away <= LONGEST_DETOUR
        };
        match stops.as_slice() {
            [.., stop] if is_back(stop) => {}
            [.., stop, detour] if is_back(stop) && detour.length() < STOPPED_AFTER => stops.truncate(stops.len() - 1),
            _ => {
                stops.push(visit);
                continue;
            }
        }
        if let Some(stop) = stops.last_mut() {
            stop.left_at = visit.left_at;
        }
    }
    stops.retain(|stop| stop.length() >= STOPPED_AFTER);
    stops
}

/// Where the attendee stopped while they wore a bracelet, the first stop first.
pub async fn stops_of(state: &AppState, festival: FestivalId, attendee: AttendeeId) -> Result<Vec<Visit>, Status> {
    let worn = worn_by(&state.db, attendee).await.map_err(internal)?;
    let bracelets: HashSet<BraceletId> = worn.iter().map(|worn| worn.bracelet).collect();
    let mut visits: Vec<Visit> = Vec::new();
    for bracelet in bracelets {
        let heard = state.analytics.visits(festival, bracelet).await.map_err(no_history)?;
        let times = worn.iter().filter(|worn| worn.bracelet == bracelet);
        visits.extend(times.flat_map(|worn| heard.iter().filter_map(|visit| worn.part_of(visit))));
    }
    visits.sort_by_key(|visit| visit.arrived_at);
    Ok(stops(visits))
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use super::*;

    const MAIN: u16 = 1;
    const BAR: u16 = 2;

    fn at(minute: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(minute * 60)
    }

    fn visit(station: u16, from: u64, to: u64) -> Visit {
        Visit { station: BasestationId(station), arrived_at: at(from), left_at: at(to) }
    }

    #[test]
    fn walking_past_is_not_a_stop_and_a_short_detour_does_not_split_one() {
        assert_eq!(stops(vec![visit(BAR, 0, 4), visit(MAIN, 4, 30)]), [visit(MAIN, 4, 30)]);
        assert_eq!(stops(vec![visit(MAIN, 0, 20), visit(BAR, 20, 23), visit(MAIN, 23, 40)]), [visit(MAIN, 0, 40)]);
        assert_eq!(stops(vec![visit(MAIN, 0, 20), visit(MAIN, 29, 40)]), [visit(MAIN, 0, 40)]);
        let there_and_back = vec![visit(MAIN, 0, 20), visit(BAR, 20, 26), visit(MAIN, 26, 40)];
        assert_eq!(stops(there_and_back.clone()), there_and_back);
        let much_later = vec![visit(MAIN, 0, 20), visit(MAIN, 60, 80)];
        assert_eq!(stops(much_later.clone()), much_later);
    }

    #[test]
    fn between_two_basestations_that_are_equally_loud_people_stay_at_one() {
        let restless = (0..30).map(|minute| visit(if minute % 2 == 0 { MAIN } else { BAR }, minute, minute + 1));
        assert_eq!(stops(restless.collect()), [visit(MAIN, 0, 29)]);
    }
}
