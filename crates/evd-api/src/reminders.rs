use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use evd_protocol::gateway::StationDown;
use evd_protocol::{BraceletId, MessageId, Payload, Target};

use crate::attendees::AttendeeId;
use crate::festivals::FestivalId;
use crate::schedule::PerformanceId;
use crate::state::AppState;

const CHECK_EVERY: Duration = Duration::from_secs(5);
const NUDGE_FOR: i64 = 10 * 60;
// Basestations repeat a message for 10 s, then forget it, and hold 8 at once.
pub const RESEND_AFTER: Duration = Duration::from_secs(10);
pub const MAX_PER_REPORT: usize = 4;
// What an advert has left for the text of a Notify to one bracelet.
const NOTE_ROOM: usize = 13;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Key {
    bracelet: BraceletId,
    festival: FestivalId,
    attendee: AttendeeId,
    performance: PerformanceId,
}

#[derive(Debug)]
struct Reminder {
    msg: MessageId,
    artist: String,
    starts_at: u64,
    sent_at: Option<Instant>,
}

#[derive(Default)]
pub struct Reminders(Mutex<HashMap<Key, Reminder>>);

fn unix_seconds(at: SystemTime) -> u64 {
    at.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

fn time_left(minutes: u64) -> String {
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes}m"),
        (hours, 0) => format!("{hours}h"),
        (hours, minutes) => format!("{hours}h{minutes}m"),
    }
}

fn note(artist: &str, minutes: u64) -> Payload {
    let artist = deunicode::deunicode(artist);
    let short = time_left(minutes);
    let long = format!("in {short}");
    let body = if artist.len() + long.len() <= NOTE_ROOM { long } else { short };
    let title: String = artist.chars().take(NOTE_ROOM - body.len()).collect();
    Payload::Notify {
        title: heapless::String::try_from(title.trim_end()).unwrap_or_default(),
        body: heapless::String::try_from(body.as_str()).unwrap_or_default(),
    }
}

impl Reminders {
    fn waiting(&self) -> MutexGuard<'_, HashMap<Key, Reminder>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn next_for(&self, festival: FestivalId, near: &[BraceletId], now: Instant) -> Vec<StationDown> {
        let mut waiting = self.waiting();
        if waiting.is_empty() {
            return Vec::new();
        }
        let mut due: Vec<_> = waiting
            .iter_mut()
            .filter(|(key, reminder)| {
                let is_resent = reminder.sent_at.is_none_or(|sent_at| now.duration_since(sent_at) >= RESEND_AFTER);
                key.festival == festival && is_resent && near.contains(&key.bracelet)
            })
            .collect();
        due.sort_by_key(|(_, reminder)| reminder.sent_at);
        let seconds = unix_seconds(SystemTime::now());
        due.into_iter()
            .take(MAX_PER_REPORT)
            .map(|(key, reminder)| {
                reminder.sent_at = Some(now);
                let minutes = reminder.starts_at.saturating_sub(seconds).div_ceil(60);
                StationDown::Deliver {
                    to: Target::Bracelet(key.bracelet),
                    msg: reminder.msg,
                    payload: note(&reminder.artist, minutes),
                }
            })
            .collect()
    }

    fn replace(&self, due: Vec<(Key, String, u64)>, mut next_message_id: impl FnMut() -> MessageId) {
        let mut waiting = self.waiting();
        let mut before = std::mem::take(&mut *waiting);
        waiting.extend(due.into_iter().map(|(key, artist, starts_at)| {
            let (msg, sent_at) =
                before.remove(&key).map_or_else(|| (next_message_id(), None), |known| (known.msg, known.sent_at));
            (key, Reminder { msg, artist, starts_at, sent_at })
        }));
    }

    fn confirmed(&self, msg: MessageId) -> Option<Key> {
        let mut waiting = self.waiting();
        let key = *waiting.iter().find(|(_, reminder)| reminder.msg == msg)?.0;
        waiting.remove(&key);
        Some(key)
    }
}

pub async fn refresh(state: &AppState) -> sqlx::Result<()> {
    let rows: Vec<(String, FestivalId, AttendeeId, PerformanceId, String, i64)> = sqlx::query_as(
        "SELECT bracelets.id, performances.festival_id, interests.attendee_id, performances.id, artist, starts_at
             FROM interests
             JOIN performances ON performances.id = performance_id
             JOIN bracelets ON bracelets.attendee_id = interests.attendee_id
                 AND bracelets.festival_id = performances.festival_id
             WHERE reminded_at IS NULL
                 AND starts_at > unixepoch() AND starts_at - 60 * remind_minutes_before <= unixepoch()",
    )
    .fetch_all(&state.db)
    .await?;
    let due = rows
        .into_iter()
        .filter_map(|(bracelet, festival, attendee, performance, artist, starts_at)| {
            let key = Key { bracelet: bracelet.parse().ok()?, festival, attendee, performance };
            Some((key, artist, u64::try_from(starts_at).ok()?))
        })
        .collect();
    state.reminders.replace(due, || state.next_message_id());
    Ok(())
}

pub async fn nudge(state: &AppState) -> sqlx::Result<()> {
    let started: Vec<(AttendeeId, PerformanceId, FestivalId, String, String, u16, String)> = sqlx::query_as(
        "SELECT interests.attendee_id, performances.id, performances.festival_id, bracelets.id, artist,
                performances.place_id, places.name
             FROM interests
             JOIN performances ON performances.id = performance_id
             JOIN places ON places.id = performances.place_id
             JOIN bracelets ON bracelets.attendee_id = interests.attendee_id
                 AND bracelets.festival_id = performances.festival_id
             WHERE nudged_at IS NULL AND starts_at <= unixepoch() AND starts_at > unixepoch() - ?",
    )
    .bind(NUDGE_FOR)
    .fetch_all(&state.db)
    .await?;
    for (attendee, performance, festival, bracelet, artist, stage, stage_name) in started {
        let Ok(bracelet) = bracelet.parse::<BraceletId>() else { continue };
        let Some(nearest) = state.live(festival).nearest(bracelet) else { continue };
        if nearest.0 != stage {
            let title = format!("{artist} is on");
            let body = format!("at {stage_name}. You're not there yet, head over!");
            state.outbox.notify(festival, bracelet, &title, &body, || state.next_message_id());
        }
        sqlx::query("UPDATE interests SET nudged_at = unixepoch() WHERE attendee_id = ? AND performance_id = ?")
            .bind(attendee)
            .bind(performance)
            .execute(&state.db)
            .await?;
    }
    Ok(())
}

pub async fn watch(state: AppState) {
    let mut checks = tokio::time::interval(CHECK_EVERY);
    loop {
        checks.tick().await;
        if let Err(error) = refresh(&state).await {
            tracing::error!(%error, "looking for due reminders failed");
        }
        if let Err(error) = nudge(&state).await {
            tracing::error!(%error, "looking for shows people are missing failed");
        }
    }
}

pub async fn delivered(state: &AppState, msg: MessageId) -> sqlx::Result<()> {
    let Some(Key { bracelet, attendee, performance, .. }) = state.reminders.confirmed(msg) else { return Ok(()) };
    tracing::info!(%bracelet, performance = performance.0, "reminder delivered");
    sqlx::query("UPDATE interests SET reminded_at = CURRENT_TIMESTAMP WHERE attendee_id = ? AND performance_id = ?")
        .bind(attendee)
        .bind(performance)
        .execute(&state.db)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use evd_protocol::advert::{MAX_ADVERT, StationAdvert, encode};

    use super::*;

    fn text(artist: &str, minutes: u64) -> (String, String) {
        let Payload::Notify { title, body } = note(artist, minutes) else { unreachable!("reminders are notes") };
        (title.as_str().into(), body.as_str().into())
    }

    #[test]
    fn reminders_say_who_and_how_soon_in_thirteen_plain_letters() {
        for (artist, minutes, title, body) in [
            ("Irina R", 30, "Irina R", "in 30m"),
            ("Subcarpați", 30, "Subcarpati", "30m"),
            ("Subcarpați", 120, "Subcarpati", "2h"),
            ("Fără Zahăr", 90, "Fara Zah", "1h30m"),
            ("Golan", 60, "Golan", "in 1h"),
            ("Parov Stelar", 5, "Parov Stela", "5m"),
        ] {
            assert_eq!(text(artist, minutes), (title.into(), body.into()), "{artist}");
        }
    }

    #[test]
    fn every_reminder_fits_an_advert() {
        for minutes in [1, 59, 60, 23 * 60 + 59, 24 * 60] {
            let deliver = StationAdvert::Deliver {
                to: Target::Bracelet(BraceletId::from_serial(u32::MAX)),
                msg: MessageId((1 << 21) - 1),
                payload: note(&"Ș".repeat(60), minutes),
            };
            assert!(encode(&deliver, &mut [0; MAX_ADVERT]).is_some(), "{minutes}");
        }
    }
}
