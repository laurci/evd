use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::time::{Duration, SystemTime};

use evd_protocol::{BasestationId, BraceletId};

// RSSI swings by several dB on a bracelet that isn't moving.
const SWITCH_MARGIN_DB: i8 = 8;
const LOST_AFTER: Duration = Duration::from_secs(5);
const GONE_AFTER: Duration = Duration::from_secs(120);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fix {
    pub station: BasestationId,
    pub rssi: i8,
    pub seen_at: SystemTime,
}

impl Fix {
    fn age(&self, now: SystemTime) -> Duration {
        now.duration_since(self.seen_at).unwrap_or_default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Move {
    pub from: Option<BasestationId>,
    pub to: BasestationId,
}

#[derive(Default)]
pub struct Locator(HashMap<BraceletId, Fix>);

impl Locator {
    pub fn hear(&mut self, bracelet: BraceletId, heard: Fix) -> Option<Move> {
        match self.0.entry(bracelet) {
            Entry::Vacant(unseen) => {
                unseen.insert(heard);
                Some(Move { from: None, to: heard.station })
            }
            Entry::Occupied(mut nearest) => {
                let current = *nearest.get();
                let is_same = current.station == heard.station;
                let is_louder = heard.rssi >= current.rssi.saturating_add(SWITCH_MARGIN_DB);
                if is_same || is_louder || current.age(heard.seen_at) >= LOST_AFTER {
                    nearest.insert(heard);
                }
                (nearest.get().station != current.station)
                    .then_some(Move { from: Some(current.station), to: heard.station })
            }
        }
    }

    pub fn nearest(&self, bracelet: BraceletId) -> Option<BasestationId> {
        self.0.get(&bracelet).map(|fix| fix.station)
    }

    pub fn located(&self) -> impl Iterator<Item = (BraceletId, Fix)> {
        self.0.iter().map(|(bracelet, fix)| (*bracelet, *fix))
    }

    pub fn forget_lost(&mut self, now: SystemTime) -> Vec<BraceletId> {
        self.0.extract_if(|_, fix| fix.age(now) >= GONE_AFTER).map(|(bracelet, _)| bracelet).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANA: BraceletId = BraceletId::from_serial(1);
    const STAGE: BasestationId = BasestationId(1);
    const BAR: BasestationId = BasestationId(2);

    fn at(secs: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
    }

    fn fix(station: BasestationId, rssi: i8, secs: u64) -> Fix {
        Fix { station, rssi, seen_at: at(secs) }
    }

    #[test]
    fn bracelets_only_move_to_a_clearly_louder_station() {
        let mut locator = Locator::default();
        assert_eq!(locator.hear(ANA, fix(STAGE, -60, 0)), Some(Move { from: None, to: STAGE }));
        assert_eq!(locator.hear(ANA, fix(BAR, -55, 1)), None);
        assert_eq!(locator.hear(ANA, fix(BAR, -50, 2)), Some(Move { from: Some(STAGE), to: BAR }));
    }

    #[test]
    fn bracelets_move_to_a_quieter_station_once_the_nearest_stops_hearing_them() {
        let mut locator = Locator::default();
        locator.hear(ANA, fix(STAGE, -40, 0));
        assert_eq!(locator.hear(ANA, fix(BAR, -80, 4)), None);
        assert_eq!(locator.hear(ANA, fix(BAR, -80, 5)), Some(Move { from: Some(STAGE), to: BAR }));
    }

    #[test]
    fn bracelets_nobody_has_heard_for_two_minutes_have_no_location() {
        let mut locator = Locator::default();
        locator.hear(ANA, fix(STAGE, -60, 0));
        assert_eq!(locator.forget_lost(at(119)), []);
        assert!(locator.located().eq([(ANA, fix(STAGE, -60, 0))]));
        assert_eq!(locator.forget_lost(at(120)), [ANA]);
        assert!(locator.located().eq([]));
        assert_eq!(locator.hear(ANA, fix(BAR, -60, 130)), Some(Move { from: None, to: BAR }));
    }
}
