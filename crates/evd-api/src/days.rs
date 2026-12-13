use std::time::{Duration, SystemTime};

use prost_types::Timestamp;
use tonic::Status;

use crate::festivals::ValidPeriod;

const HOUR: i64 = 60 * 60;
const DAY: i64 = 24 * HOUR;
const NIGHT_ENDS: i64 = 6 * HOUR;
const MORNING: i64 = 9 * HOUR;
const MAX_OFFSET_MINUTES: i32 = 14 * 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq, sqlx::Type)]
#[sqlx(transparent)]
pub struct UtcOffset(i32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FestivalDay(i64);

impl TryFrom<i32> for UtcOffset {
    type Error = Status;

    fn try_from(minutes: i32) -> Result<Self, Status> {
        let impossible = || Status::invalid_argument("No clock is that far from UTC");
        (minutes.abs() <= MAX_OFFSET_MINUTES).ok_or_else(impossible)?;
        Ok(Self(minutes))
    }
}

impl UtcOffset {
    fn seconds(self) -> i64 {
        i64::from(self.0) * 60
    }

    pub fn day_of(self, at: i64) -> FestivalDay {
        FestivalDay((at + self.seconds() - NIGHT_ENDS).div_euclid(DAY))
    }

    pub fn period_of(self, FestivalDay(day): FestivalDay) -> ValidPeriod {
        let starts_at = day * DAY + NIGHT_ENDS - self.seconds();
        ValidPeriod { starts_at, ends_at: starts_at + DAY }
    }

    pub fn morning_after(self, FestivalDay(day): FestivalDay) -> i64 {
        (day + 1) * DAY + MORNING - self.seconds()
    }
}

pub fn from_unix(seconds: i64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(u64::try_from(seconds).unwrap_or_default())
}

pub fn to_unix(at: SystemTime) -> i64 {
    let seconds = at.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs();
    i64::try_from(seconds).unwrap_or(i64::MAX)
}

pub fn now() -> i64 {
    to_unix(SystemTime::now())
}

pub fn timestamp(seconds: i64) -> Timestamp {
    Timestamp { seconds, nanos: 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUCHAREST_IN_WINTER: UtcOffset = UtcOffset(120);
    const MIDNIGHT_UTC: i64 = 1_797_120_000;

    #[test]
    fn a_night_belongs_to_the_day_before_it_and_its_stories_come_in_the_morning() {
        let local = |hours: i64| MIDNIGHT_UTC - BUCHAREST_IN_WINTER.seconds() + hours * HOUR;
        let day = BUCHAREST_IN_WINTER.day_of(local(22));
        assert_eq!(BUCHAREST_IN_WINTER.period_of(day), ValidPeriod { starts_at: local(6), ends_at: local(30) });
        assert_eq!(BUCHAREST_IN_WINTER.morning_after(day), local(33));
        for (hour, is_same) in [(5, false), (6, true), (24, true), (29, true), (30, false)] {
            assert_eq!(BUCHAREST_IN_WINTER.day_of(local(hour)) == day, is_same, "{hour}:00");
        }
    }
}
