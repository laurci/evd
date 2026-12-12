use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use evd_protocol::{BasestationId, BraceletId};

const MINUTE: Duration = Duration::from_secs(60);
const SAME_VISIT_GAP: Duration = Duration::from_secs(120);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Visit {
    pub station: BasestationId,
    pub arrived_at: SystemTime,
    pub left_at: SystemTime,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Path {
    pub bracelet: BraceletId,
    pub stations: Vec<BasestationId>,
}

pub struct HeardMinute {
    pub start: SystemTime,
    pub nearest: BasestationId,
}

pub fn visits(minutes: impl IntoIterator<Item = HeardMinute>, now: SystemTime) -> Vec<Visit> {
    let mut visits: Vec<Visit> = Vec::new();
    for HeardMinute { start, nearest } in minutes {
        let end = now.min(start + MINUTE);
        match visits.last_mut() {
            Some(last) if last.station == nearest && start <= last.left_at + SAME_VISIT_GAP => last.left_at = end,
            _ => visits.push(Visit { station: nearest, arrived_at: start, left_at: end }),
        }
    }
    visits
}

#[derive(Clone, Copy)]
struct Arrival {
    station: BasestationId,
    at: SystemTime,
}

#[derive(Clone, Default)]
pub struct SimulatedHistory(Arc<Mutex<HashMap<BraceletId, Vec<Arrival>>>>);

impl SimulatedHistory {
    pub fn arrive(&self, bracelet: BraceletId, station: BasestationId, at: SystemTime) {
        let mut arrivals = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let arrivals = arrivals.entry(bracelet).or_default();
        if arrivals.last().is_none_or(|last| last.station != station) {
            arrivals.push(Arrival { station, at });
        }
    }

    pub fn visits(&self, bracelet: BraceletId, now: SystemTime) -> Vec<Visit> {
        let arrivals = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let arrivals = arrivals.get(&bracelet).map_or(&[][..], Vec::as_slice);
        let departures = arrivals.iter().skip(1).map(|next| next.at).chain([now]);
        arrivals
            .iter()
            .zip(departures)
            .map(|(arrival, left_at)| Visit { station: arrival.station, arrived_at: arrival.at, left_at })
            .collect()
    }

    pub fn paths(&self) -> Vec<Path> {
        let arrivals = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        arrivals
            .iter()
            .map(|(&bracelet, arrivals)| Path {
                bracelet,
                stations: arrivals.iter().map(|arrival| arrival.station).collect(),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANA: BraceletId = BraceletId::from_serial(1);
    const STAGE: BasestationId = BasestationId(1);
    const BAR: BasestationId = BasestationId(2);

    fn at(minute: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + MINUTE * u32::try_from(minute).unwrap()
    }

    fn visit(station: BasestationId, arrived: u64, left: u64) -> Visit {
        Visit { station, arrived_at: at(arrived), left_at: at(left) }
    }

    fn heard(minutes: &[(u64, BasestationId)]) -> Vec<Visit> {
        visits(minutes.iter().map(|&(minute, nearest)| HeardMinute { start: at(minute), nearest }), at(1_000))
    }

    #[test]
    fn minutes_at_one_place_make_one_visit() {
        assert_eq!(
            heard(&[(0, STAGE), (1, STAGE), (2, BAR), (3, STAGE)]),
            [visit(STAGE, 0, 2), visit(BAR, 2, 3), visit(STAGE, 3, 4)]
        );
    }

    #[test]
    fn only_short_silences_stay_within_a_visit() {
        assert_eq!(heard(&[(0, STAGE), (3, STAGE)]), [visit(STAGE, 0, 4)]);
        assert_eq!(heard(&[(0, STAGE), (4, STAGE)]), [visit(STAGE, 0, 1), visit(STAGE, 4, 5)]);
    }

    #[test]
    fn a_visit_that_is_still_going_on_ends_now() {
        let now = at(5) + Duration::from_secs(20);
        let current = visits([HeardMinute { start: at(5), nearest: STAGE }], now);
        assert_eq!(current, [Visit { station: STAGE, arrived_at: at(5), left_at: now }]);
    }

    #[test]
    fn simulated_visits_and_paths_follow_the_arrivals() {
        let history = SimulatedHistory::default();
        for (station, minute) in [(STAGE, 0), (STAGE, 3), (BAR, 10)] {
            history.arrive(ANA, station, at(minute));
        }
        assert_eq!(history.visits(ANA, at(12)), [visit(STAGE, 0, 10), visit(BAR, 10, 12)]);
        assert_eq!(history.paths(), [Path { bracelet: ANA, stations: vec![STAGE, BAR] }]);
        assert_eq!(history.visits(BraceletId::from_serial(2), at(12)), []);
    }
}
