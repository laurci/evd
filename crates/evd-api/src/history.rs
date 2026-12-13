use std::collections::{BTreeSet, HashMap};
use std::ops::Range;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use evd_protocol::{BasestationId, BraceletId};

use crate::analytics::Score;
use crate::festivals::FestivalId;

const MINUTE: Duration = Duration::from_secs(60);
const SAME_VISIT_GAP: Duration = Duration::from_secs(120);
const QUARTER_HOUR: Duration = Duration::from_secs(15 * 60);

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BraceletVisits {
    pub bracelet: BraceletId,
    pub visits: Vec<Visit>,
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
struct Stay {
    station: BasestationId,
    arrived_at: SystemTime,
    left_at: Option<SystemTime>,
}

impl Stay {
    fn visit(self, now: SystemTime) -> Visit {
        Visit { station: self.station, arrived_at: self.arrived_at, left_at: self.left_at.unwrap_or(now) }
    }
}

#[derive(Clone)]
pub struct SimulatedHistory {
    festival: FestivalId,
    stays: Arc<Mutex<HashMap<BraceletId, Vec<Stay>>>>,
    scores: Arc<Mutex<HashMap<BraceletId, Score>>>,
}

impl SimulatedHistory {
    pub fn new(festival: FestivalId) -> Self {
        Self { festival, stays: Arc::default(), scores: Arc::default() }
    }

    pub fn score(&self, bracelet: BraceletId, score: Score) {
        self.scores.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(bracelet, score);
    }

    pub fn scores(&self, bracelets: &[BraceletId]) -> Vec<(BraceletId, Score)> {
        let scores = self.scores.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        bracelets.iter().filter_map(|bracelet| Some((*bracelet, *scores.get(bracelet)?))).collect()
    }

    pub fn at(&self, festival: FestivalId) -> Self {
        if festival == self.festival { self.clone() } else { Self::new(festival) }
    }

    fn stays(&self) -> MutexGuard<'_, HashMap<BraceletId, Vec<Stay>>> {
        self.stays.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn arrive(&self, bracelet: BraceletId, station: BasestationId, at: SystemTime) {
        let mut stays = self.stays();
        let stays = stays.entry(bracelet).or_default();
        if let Some(last) = stays.last_mut().filter(|last| last.left_at.is_none()) {
            if last.station == station {
                return;
            }
            last.left_at = Some(at);
        }
        stays.push(Stay { station, arrived_at: at, left_at: None });
    }

    pub fn leave(&self, bracelet: BraceletId, at: SystemTime) {
        if let Some(last) = self.stays().get_mut(&bracelet).and_then(|stays| stays.last_mut()) {
            last.left_at.get_or_insert(at);
        }
    }

    pub fn visits(&self, bracelet: BraceletId, now: SystemTime) -> Vec<Visit> {
        self.stays().get(&bracelet).into_iter().flatten().map(|stay| stay.visit(now)).collect()
    }

    pub fn paths(&self) -> Vec<Path> {
        self.stays()
            .iter()
            .map(|(&bracelet, stays)| {
                let mut stations: Vec<_> = stays.iter().map(|stay| stay.station).collect();
                stations.dedup();
                Path { bracelet, stations }
            })
            .collect()
    }

    pub fn during(&self, time: &Range<SystemTime>, now: SystemTime) -> Vec<BraceletVisits> {
        self.stays()
            .iter()
            .map(|(&bracelet, stays)| {
                let visits = stays
                    .iter()
                    .map(|stay| stay.visit(now))
                    .filter(|visit| visit.arrived_at < time.end && visit.left_at > time.start)
                    .map(|visit| Visit {
                        arrived_at: visit.arrived_at.max(time.start),
                        left_at: visit.left_at.min(time.end),
                        ..visit
                    })
                    .collect();
                BraceletVisits { bracelet, visits }
            })
            .filter(|history| !history.visits.is_empty())
            .collect()
    }

    pub fn quarter_hours(&self, now: SystemTime) -> Vec<SystemTime> {
        let quarter = |at: SystemTime| {
            at.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs() / QUARTER_HOUR.as_secs()
        };
        let heard: BTreeSet<u64> = self
            .stays()
            .values()
            .flatten()
            .map(|stay| stay.visit(now))
            .flat_map(|visit| quarter(visit.arrived_at)..=quarter(visit.left_at))
            .collect();
        heard
            .into_iter()
            .map(|quarter| SystemTime::UNIX_EPOCH + Duration::from_secs(quarter * QUARTER_HOUR.as_secs()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANA: BraceletId = BraceletId::from_serial(1);
    const STAGE: BasestationId = BasestationId(1);
    const BAR: BasestationId = BasestationId(2);
    const LAKESIDE: FestivalId = FestivalId(1);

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
        let history = SimulatedHistory::new(LAKESIDE);
        for (station, minute) in [(STAGE, 0), (STAGE, 3), (BAR, 10)] {
            history.arrive(ANA, station, at(minute));
        }
        assert_eq!(history.visits(ANA, at(12)), [visit(STAGE, 0, 10), visit(BAR, 10, 12)]);
        assert_eq!(history.paths(), [Path { bracelet: ANA, stations: vec![STAGE, BAR] }]);
        assert_eq!(history.visits(BraceletId::from_serial(2), at(12)), []);
    }

    #[test]
    fn someone_who_left_is_nowhere_until_they_come_back() {
        let history = SimulatedHistory::new(LAKESIDE);
        history.arrive(ANA, STAGE, at(0));
        history.leave(ANA, at(5));
        history.arrive(ANA, STAGE, at(40));
        assert_eq!(history.visits(ANA, at(50)), [visit(STAGE, 0, 5), visit(STAGE, 40, 50)]);
        assert_eq!(history.paths(), [Path { bracelet: ANA, stations: vec![STAGE] }]);
        assert_eq!(history.during(&(at(5)..at(40)), at(50)), []);
        assert_eq!(history.quarter_hours(at(50)), [at(0), at(30), at(45)]);
        assert_eq!(history.at(LAKESIDE).quarter_hours(at(50)).len(), 3);
        assert_eq!(history.at(FestivalId(2)).quarter_hours(at(50)), []);
    }

    #[test]
    fn a_stretch_of_time_cuts_off_the_visits_around_it() {
        let history = SimulatedHistory::new(LAKESIDE);
        for (station, minute) in [(STAGE, 0), (BAR, 10), (STAGE, 30)] {
            history.arrive(ANA, station, at(minute));
        }
        let during = history.during(&(at(5)..at(20)), at(40));
        assert_eq!(during, [BraceletVisits { bracelet: ANA, visits: vec![visit(STAGE, 5, 10), visit(BAR, 10, 20)] }]);
    }
}
