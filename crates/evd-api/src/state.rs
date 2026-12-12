use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::net::SocketAddr;
use std::ops::RangeInclusive;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use evd_proto::v1::{Event, InstallationSettings, Location, Lost, Moved, PlaceStatus, Positions, Readings, event};
use evd_protocol::{BasestationId, BraceletId, MessageId};
use futures::{Stream, stream};
use sqlx::SqlitePool;
use tokio::sync::broadcast;
use tokio::sync::broadcast::error::RecvError;

use crate::analytics::Analytics;
use crate::apple::Apple;
use crate::config::AuthMode;
use crate::history::SimulatedHistory;
use crate::locate::{Fix, Locator};

const LOST_CHECK: Duration = Duration::from_secs(1);
const READINGS_EVERY: Duration = Duration::from_secs(1);
const READINGS_KEPT: usize = 60;
// Bracelets ignore numbers they have had, so a restarted API can't start from 1 again.
// Adverts only have room for numbers below 2^21.
pub const FIRST_MESSAGE: RangeInclusive<u32> = 1..=1_000_000;

fn event_now(kind: event::Kind) -> Event {
    Event { at: Some(SystemTime::now().into()), kind: Some(kind) }
}

#[derive(Clone)]
pub struct AppState {
    pub db: SqlitePool,
    pub events: broadcast::Sender<Event>,
    pub analytics: Analytics,
    pub auth: AuthMode,
    pub apple: Apple,
    pub settings: InstallationSettings,
    stations: Arc<Mutex<HashMap<BasestationId, SocketAddr>>>,
    locator: Arc<Mutex<Locator>>,
    last_events: Arc<Mutex<HashMap<BraceletId, u16>>>,
    delivered: Arc<Mutex<HashSet<MessageId>>>,
    next_message: Arc<AtomicU32>,
    readings: Arc<AtomicU32>,
}

impl AppState {
    pub fn new(
        db: SqlitePool,
        analytics: Analytics,
        auth: AuthMode,
        apple: Apple,
        settings: InstallationSettings,
    ) -> Self {
        let (events, _) = broadcast::channel(1024);
        Self {
            db,
            events,
            analytics,
            auth,
            apple,
            settings,
            stations: Arc::default(),
            locator: Arc::default(),
            last_events: Arc::default(),
            delivered: Arc::default(),
            next_message: Arc::new(AtomicU32::new(rand::random_range(FIRST_MESSAGE))),
            readings: Arc::default(),
        }
    }

    pub fn demo(&self, db: SqlitePool, history: SimulatedHistory) -> Self {
        let settings = InstallationSettings { demo: true, ..Default::default() };
        Self {
            stations: self.stations.clone(),
            ..Self::new(db, Analytics::Simulated(history), self.auth.clone(), self.apple.clone(), settings)
        }
    }

    pub fn is_new_event(&self, bracelet: BraceletId, seq: u16) -> bool {
        let mut last = self.last_events.lock().unwrap_or_else(PoisonError::into_inner);
        last.insert(bracelet, seq) != Some(seq)
    }

    pub fn is_first_delivery(&self, msg: MessageId) -> bool {
        self.delivered.lock().unwrap_or_else(PoisonError::into_inner).insert(msg)
    }

    pub fn next_message_id(&self) -> MessageId {
        MessageId(self.next_message.fetch_add(1, Ordering::Relaxed))
    }

    pub fn publish(&self, kind: event::Kind) {
        let _no_subscribers_is_fine = self.events.send(event_now(kind));
    }

    pub fn live_events(&self) -> impl Stream<Item = Event> + Send + use<> {
        stream::unfold((self.clone(), None::<broadcast::Receiver<Event>>), |(state, events)| async move {
            let Some(mut events) = events else {
                let events = state.events.subscribe();
                return Some((state.positions(), (state, Some(events))));
            };
            match events.recv().await {
                Ok(event) => Some((event, (state, Some(events)))),
                Err(RecvError::Lagged(skipped)) => {
                    tracing::debug!(skipped, "live events client fell behind");
                    let events = events.resubscribe();
                    Some((state.positions(), (state, Some(events))))
                }
                Err(RecvError::Closed) => None,
            }
        })
    }

    fn positions(&self) -> Event {
        let locator = self.locator.lock().unwrap_or_else(PoisonError::into_inner);
        let places = locator.located().map(|(bracelet, fix)| (bracelet.to_string(), fix.station.0.into())).collect();
        event_now(event::Kind::Positions(Positions { places }))
    }

    pub async fn report_readings(self) {
        let mut per_second = VecDeque::from([0; READINGS_KEPT]);
        let mut seconds = tokio::time::interval(READINGS_EVERY);
        loop {
            seconds.tick().await;
            per_second.pop_front();
            per_second.push_back(self.readings.swap(0, Ordering::Relaxed));
            self.publish(event::Kind::Readings(Readings { per_second: per_second.iter().copied().collect() }));
        }
    }

    pub async fn watch_for_lost_bracelets(self) {
        let mut checks = tokio::time::interval(LOST_CHECK);
        loop {
            checks.tick().await;
            self.forget_lost_bracelets(SystemTime::now());
        }
    }

    fn forget_lost_bracelets(&self, now: SystemTime) {
        let mut locator = self.locator.lock().unwrap_or_else(PoisonError::into_inner);
        let lost = locator.forget_lost(now);
        if !lost.is_empty() {
            let bracelets = lost.iter().map(ToString::to_string).collect();
            self.publish(event::Kind::Lost(Lost { bracelets }));
        }
    }

    pub fn station_connected(&self, station: BasestationId, peer: SocketAddr) {
        let mut stations = self.stations.lock().unwrap_or_else(PoisonError::into_inner);
        stations.insert(station, peer);
        self.publish(event::Kind::PlaceStatus(PlaceStatus { place_id: station.0.into(), online: true }));
    }

    pub fn station_disconnected(&self, station: BasestationId, peer: SocketAddr) {
        let mut stations = self.stations.lock().unwrap_or_else(PoisonError::into_inner);
        if let Entry::Occupied(current) = stations.entry(station)
            && *current.get() == peer
        {
            current.remove();
            self.publish(event::Kind::PlaceStatus(PlaceStatus { place_id: station.0.into(), online: false }));
        }
    }

    pub fn bracelet_heard(&self, bracelet: BraceletId, station: BasestationId, rssi: i8) {
        self.readings.fetch_add(1, Ordering::Relaxed);
        let mut locator = self.locator.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(moved) = locator.hear(bracelet, Fix { station, rssi, seen_at: SystemTime::now() }) {
            self.publish(event::Kind::Moved(Moved {
                bracelet: bracelet.to_string(),
                from_place: moved.from.map(|station| station.0.into()),
                to_place: moved.to.0.into(),
            }));
        }
    }

    pub fn locations(&self) -> BTreeMap<BraceletId, Location> {
        let locator = self.locator.lock().unwrap_or_else(PoisonError::into_inner);
        let location = |fix: Fix| Location {
            place_id: fix.station.0.into(),
            rssi: fix.rssi.into(),
            seen_at: Some(fix.seen_at.into()),
        };
        locator.located().map(|(bracelet, fix)| (bracelet, location(fix))).collect()
    }

    pub fn is_online(&self, station: BasestationId) -> bool {
        self.stations.lock().unwrap_or_else(PoisonError::into_inner).contains_key(&station)
    }
}

#[cfg(test)]
mod tests {
    use std::pin::pin;

    use futures::StreamExt;

    use super::*;
    use crate::config::{Config, Database};

    const ANA: BraceletId = BraceletId::from_serial(1);
    const STAGE: BasestationId = BasestationId(1);
    const BAR: BasestationId = BasestationId(2);

    async fn state() -> AppState {
        let config = Config::from_env().unwrap();
        let db = Database::Demo.open().await.unwrap();
        AppState::new(
            db,
            Analytics::spawn(&config.clickhouse),
            config.auth,
            Apple::new(Vec::new()),
            InstallationSettings::default(),
        )
    }

    fn positions(places: &[(BraceletId, BasestationId)]) -> Option<event::Kind> {
        let places = places.iter().map(|(bracelet, station)| (bracelet.to_string(), station.0.into())).collect();
        Some(event::Kind::Positions(Positions { places }))
    }

    #[tokio::test]
    async fn live_events_start_with_where_everyone_is() {
        let state = state().await;
        state.bracelet_heard(ANA, STAGE, -60);
        let mut events = pin!(state.live_events());
        assert_eq!(events.next().await.unwrap().kind, positions(&[(ANA, STAGE)]));

        state.bracelet_heard(ANA, BAR, -40);
        let moved = Moved { bracelet: ANA.to_string(), from_place: Some(1), to_place: 2 };
        assert_eq!(events.next().await.unwrap().kind, Some(event::Kind::Moved(moved)));

        state.forget_lost_bracelets(SystemTime::now() + Duration::from_secs(180));
        let lost = Lost { bracelets: vec![ANA.to_string()] };
        assert_eq!(events.next().await.unwrap().kind, Some(event::Kind::Lost(lost)));
        assert_eq!(pin!(state.live_events()).next().await.unwrap().kind, positions(&[]));
    }

    #[tokio::test]
    async fn readings_of_the_last_minute_are_reported_every_second() {
        let state = state().await;
        let mut events = state.events.subscribe();
        state.bracelet_heard(ANA, STAGE, -60);
        state.bracelet_heard(ANA, BAR, -80);
        tokio::spawn(state.clone().report_readings());

        let mut reports = Vec::new();
        while reports.len() < 2 {
            if let Some(event::Kind::Readings(Readings { per_second })) = events.recv().await.unwrap().kind {
                assert_eq!(per_second.len(), READINGS_KEPT);
                reports.push(per_second[READINGS_KEPT - 2..].to_vec());
                state.bracelet_heard(ANA, STAGE, -60);
            }
        }
        assert_eq!(reports, [[0, 2], [2, 1]]);
    }

    #[tokio::test]
    async fn clients_that_fall_behind_get_everyones_position_again() {
        let state = state().await;
        let mut events = pin!(state.live_events());
        assert_eq!(events.next().await.unwrap().kind, positions(&[]));

        state.bracelet_heard(ANA, STAGE, -60);
        for _ in 0..2_000 {
            state.station_connected(STAGE, SocketAddr::from(([127, 0, 0, 1], 1)));
        }
        assert_eq!(events.next().await.unwrap().kind, positions(&[(ANA, STAGE)]));

        state.bracelet_heard(ANA, BAR, -40);
        assert!(matches!(events.next().await.unwrap().kind, Some(event::Kind::Moved(_))));
    }
}
