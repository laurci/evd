use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

use evd_proto::v1::{Changed, Event, Location, Lost, Moved, Positions, Readings, Subject, event};
use evd_protocol::{BasestationId, BraceletId};
use futures::{Stream, stream};
use tokio::sync::broadcast;
use tokio::sync::broadcast::error::RecvError;

use crate::locate::{Fix, Locator, Seen};

const READINGS_KEPT: usize = 60;

fn event_now(kind: event::Kind) -> Event {
    Event { at: Some(SystemTime::now().into()), kind: Some(kind) }
}

struct Heard {
    locator: Locator,
    per_second: VecDeque<u32>,
}

pub struct Live {
    pub(crate) events: broadcast::Sender<Event>,
    heard: Mutex<Heard>,
    changed: Mutex<BTreeSet<Subject>>,
}

impl Default for Live {
    fn default() -> Self {
        let (events, _) = broadcast::channel(1024);
        let heard = Heard { locator: Locator::default(), per_second: VecDeque::from([0; READINGS_KEPT]) };
        Self { events, heard: Mutex::new(heard), changed: Mutex::default() }
    }
}

impl Live {
    fn heard(&self) -> MutexGuard<'_, Heard> {
        self.heard.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn changes(&self) -> MutexGuard<'_, BTreeSet<Subject>> {
        self.changed.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn changed(&self, subjects: &[Subject]) {
        self.changes().extend(subjects);
    }

    #[cfg(test)]
    pub fn take_changes(&self) -> Vec<Subject> {
        std::mem::take(&mut *self.changes()).into_iter().collect()
    }

    pub fn publish(&self, kind: event::Kind) {
        let _no_subscribers_is_fine = self.events.send(event_now(kind));
    }

    pub fn subscribe(self: Arc<Self>) -> impl Stream<Item = Event> + Send + use<> {
        stream::unfold((self, None::<broadcast::Receiver<Event>>), |(live, events)| async move {
            let Some(mut events) = events else {
                let events = live.events.subscribe();
                return Some((live.positions(), (live, Some(events))));
            };
            match events.recv().await {
                Ok(event) => Some((event, (live, Some(events)))),
                Err(RecvError::Lagged(skipped)) => {
                    tracing::debug!(skipped, "live events client fell behind");
                    let events = events.resubscribe();
                    Some((live.positions(), (live, Some(events))))
                }
                Err(RecvError::Closed) => None,
            }
        })
    }

    fn positions(&self) -> Event {
        let heard = self.heard();
        let places =
            heard.locator.located().map(|(bracelet, fix)| (bracelet.to_string(), fix.station.0.into())).collect();
        event_now(event::Kind::Positions(Positions { places }))
    }

    pub fn bracelet_heard(&self, bracelet: BraceletId, station: BasestationId, rssi: i8) {
        let mut heard = self.heard();
        if let Some(this_second) = heard.per_second.back_mut() {
            *this_second += 1;
        }
        if let Some(moved) = heard.locator.hear(bracelet, Fix { station, rssi, seen_at: SystemTime::now() }) {
            self.publish(event::Kind::Moved(Moved {
                bracelet: bracelet.to_string(),
                from_place: moved.from.map(|station| station.0.into()),
                to_place: moved.to.0.into(),
            }));
        }
    }

    pub fn locations(&self) -> BTreeMap<BraceletId, Location> {
        let location = |fix: Fix| Location {
            place_id: fix.station.0.into(),
            rssi: fix.rssi.into(),
            seen_at: Some(fix.seen_at.into()),
        };
        self.heard().locator.located().map(|(bracelet, fix)| (bracelet, location(fix))).collect()
    }

    pub fn last_seen(&self, bracelet: BraceletId) -> Option<Seen> {
        self.heard().locator.last_seen(bracelet)
    }

    pub fn recall(&self, bracelet: BraceletId, seen: Seen) {
        self.heard().locator.recall(bracelet, seen);
    }

    pub fn nearest(&self, bracelet: BraceletId) -> Option<BasestationId> {
        self.heard().locator.nearest(bracelet)
    }

    pub fn is_at(&self, bracelet: BraceletId, station: BasestationId) -> bool {
        self.heard().locator.nearest(bracelet) == Some(station)
    }

    pub fn end_second(&self, now: SystemTime) {
        let mut heard = self.heard();
        self.publish(event::Kind::Readings(Readings { per_second: heard.per_second.iter().copied().collect() }));
        heard.per_second.pop_front();
        heard.per_second.push_back(0);
        let lost = heard.locator.forget_lost(now);
        if !lost.is_empty() {
            let bracelets = lost.iter().map(ToString::to_string).collect();
            self.publish(event::Kind::Lost(Lost { bracelets }));
        }
        let changed = std::mem::take(&mut *self.changes());
        if !changed.is_empty() {
            let subjects = changed.into_iter().map(i32::from).collect();
            self.publish(event::Kind::Changed(Changed { subjects }));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::pin::pin;
    use std::time::Duration;

    use futures::StreamExt;

    use super::*;

    const ANA: BraceletId = BraceletId::from_serial(1);
    const STAGE: BasestationId = BasestationId(1);
    const BAR: BasestationId = BasestationId(2);

    fn positions(places: &[(BraceletId, BasestationId)]) -> Option<event::Kind> {
        let places = places.iter().map(|(bracelet, station)| (bracelet.to_string(), station.0.into())).collect();
        Some(event::Kind::Positions(Positions { places }))
    }

    #[tokio::test]
    async fn events_start_with_where_everyone_is() {
        let live = Arc::new(Live::default());
        live.bracelet_heard(ANA, STAGE, -60);
        let mut events = pin!(live.clone().subscribe());
        assert_eq!(events.next().await.unwrap().kind, positions(&[(ANA, STAGE)]));

        live.bracelet_heard(ANA, BAR, -40);
        let moved = Moved { bracelet: ANA.to_string(), from_place: Some(1), to_place: 2 };
        assert_eq!(events.next().await.unwrap().kind, Some(event::Kind::Moved(moved)));

        live.end_second(SystemTime::now() + Duration::from_secs(180));
        assert!(matches!(events.next().await.unwrap().kind, Some(event::Kind::Readings(_))));
        let lost = Lost { bracelets: vec![ANA.to_string()] };
        assert_eq!(events.next().await.unwrap().kind, Some(event::Kind::Lost(lost)));
        assert_eq!(pin!(live.subscribe()).next().await.unwrap().kind, positions(&[]));
    }

    #[tokio::test]
    async fn readings_of_the_last_minute_are_reported_every_second() {
        let live = Live::default();
        let mut events = live.events.subscribe();
        for (heard, reported) in [(2, [0, 2]), (1, [2, 1])] {
            for _ in 0..heard {
                live.bracelet_heard(ANA, STAGE, -60);
            }
            live.end_second(SystemTime::now());
            let per_second = loop {
                if let Some(event::Kind::Readings(Readings { per_second })) = events.recv().await.unwrap().kind {
                    break per_second;
                }
            };
            assert_eq!(per_second.len(), READINGS_KEPT);
            assert_eq!(per_second[READINGS_KEPT - 2..], reported);
        }
    }

    #[tokio::test]
    async fn changes_are_announced_once_a_second_however_many_there_are() {
        let live = Live::default();
        let mut events = live.events.subscribe();
        let mut announced = || {
            live.end_second(SystemTime::now());
            let events = std::iter::from_fn(|| events.try_recv().ok()).filter_map(|event| event.kind);
            events
                .filter_map(|kind| if let event::Kind::Changed(changed) = kind { Some(changed) } else { None })
                .collect::<Vec<_>>()
        };
        assert_eq!(announced(), []);
        live.changed(&[Subject::Bracelets, Subject::Groups]);
        live.changed(&[Subject::Attendees, Subject::Bracelets]);
        let subjects = [Subject::Attendees, Subject::Bracelets, Subject::Groups].map(i32::from).into();
        assert_eq!(announced(), [Changed { subjects }]);
        assert_eq!(announced(), []);
    }

    #[tokio::test]
    async fn clients_that_fall_behind_get_everyones_position_again() {
        let live = Arc::new(Live::default());
        let mut events = pin!(live.clone().subscribe());
        assert_eq!(events.next().await.unwrap().kind, positions(&[]));

        live.bracelet_heard(ANA, STAGE, -60);
        for _ in 0..2_000 {
            live.end_second(SystemTime::now());
        }
        assert_eq!(events.next().await.unwrap().kind, positions(&[(ANA, STAGE)]));

        live.bracelet_heard(ANA, BAR, -40);
        assert!(matches!(events.next().await.unwrap().kind, Some(event::Kind::Moved(_))));
    }
}
