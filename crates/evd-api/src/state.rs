use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::ops::RangeInclusive;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use evd_proto::v1::{InstallationSettings, PlaceStatus, Subject, event};
use evd_protocol::{BasestationId, BraceletId, MessageId};
use sqlx::SqlitePool;
use tokio::sync::broadcast;

use crate::analytics::Analytics;
use crate::apple::Apple;
use crate::attendance::Crowds;
use crate::attendees::AttendeeId;
use crate::festivals::FestivalId;
use crate::history::SimulatedHistory;
use crate::live::Live;
use crate::locate::Seen;
use crate::outbox::Outbox;
use crate::reminders::Reminders;
use crate::stripe::Stripe;

const SECOND: Duration = Duration::from_secs(1);
const TELL_CREW_EVERY: Duration = Duration::from_secs(30 * 60);
// Bracelets ignore numbers they have had, so a restarted API can't start from 1 again.
// Adverts only have room for numbers below 2^21.
pub const FIRST_MESSAGE: RangeInclusive<u32> = 1..=1_000_000;

#[derive(Clone)]
pub struct AppState {
    pub db: SqlitePool,
    pub analytics: Analytics,
    pub apple: Apple,
    pub settings: InstallationSettings,
    pub reminders: Arc<Reminders>,
    pub outbox: Arc<Outbox>,
    pub stripe: Option<Stripe>,
    pub media_dir: Arc<Path>,
    pub crowds: Arc<Crowds>,
    pub(crate) changed_attendees: broadcast::Sender<AttendeeId>,
    live: Arc<Mutex<HashMap<FestivalId, Arc<Live>>>>,
    stations: Arc<Mutex<HashMap<BasestationId, SocketAddr>>>,
    last_events: Arc<Mutex<HashMap<BraceletId, u16>>>,
    delivered: Arc<Mutex<HashSet<MessageId>>>,
    next_message: Arc<AtomicU32>,
    crew_told: Arc<Mutex<HashMap<AttendeeId, Instant>>>,
}

impl AppState {
    pub fn new(db: SqlitePool, analytics: Analytics, apple: Apple, settings: InstallationSettings) -> Self {
        Self {
            db,
            analytics,
            apple,
            settings,
            reminders: Arc::default(),
            outbox: Arc::default(),
            stripe: None,
            media_dir: Path::new("media").into(),
            crowds: Arc::default(),
            changed_attendees: broadcast::Sender::new(1024),
            live: Arc::default(),
            stations: Arc::default(),
            last_events: Arc::default(),
            delivered: Arc::default(),
            next_message: Arc::new(AtomicU32::new(rand::random_range(FIRST_MESSAGE))),
            crew_told: Arc::default(),
        }
    }

    pub fn demo(&self, db: SqlitePool, history: SimulatedHistory) -> Self {
        let settings = InstallationSettings { demo: true, ..Default::default() };
        Self {
            stations: self.stations.clone(),
            ..Self::new(db, Analytics::Simulated(history), self.apple.clone(), settings)
        }
    }

    pub fn may_tell_crew(&self, buyer: AttendeeId) -> bool {
        let now = Instant::now();
        let mut told = self.crew_told.lock().unwrap_or_else(PoisonError::into_inner);
        if told.get(&buyer).is_some_and(|at| now.duration_since(*at) < TELL_CREW_EVERY) {
            return false;
        }
        told.insert(buyer, now);
        true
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

    pub async fn festival_at(&self, station: BasestationId) -> sqlx::Result<Option<FestivalId>> {
        sqlx::query_scalar("SELECT festival_id FROM places WHERE id = ? AND festival_id IS NOT NULL")
            .bind(station.0)
            .fetch_optional(&self.db)
            .await
    }

    pub fn live(&self, festival: FestivalId) -> Arc<Live> {
        self.live.lock().unwrap_or_else(PoisonError::into_inner).entry(festival).or_default().clone()
    }

    pub async fn find_live(&self, festival: FestivalId) -> sqlx::Result<Option<Arc<Live>>> {
        let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM festivals WHERE id = ?)")
            .bind(festival)
            .fetch_one(&self.db)
            .await?;
        Ok(exists.then(|| self.live(festival)))
    }

    pub fn changed(&self, festival: FestivalId, subjects: &[Subject]) {
        if let Some(watched) = self.live.lock().unwrap_or_else(PoisonError::into_inner).get(&festival) {
            watched.changed(subjects);
        }
    }

    pub(crate) fn attendee_changed(&self, attendee: AttendeeId) {
        let _nobody_watching_is_fine = self.changed_attendees.send(attendee);
    }

    pub async fn last_seen(&self, festival: FestivalId, bracelets: &[BraceletId]) -> HashMap<BraceletId, Seen> {
        let live = self.live(festival);
        let (mut seen, mut unknown) = (HashMap::new(), Vec::new());
        for &bracelet in bracelets {
            let Some(last) = live.last_seen(bracelet) else {
                unknown.push(bracelet);
                continue;
            };
            seen.insert(bracelet, last);
        }
        if unknown.is_empty() {
            return seen;
        }
        match self.analytics.last_seen(festival, &unknown).await {
            Ok(before_restart) => {
                for (bracelet, last) in before_restart {
                    live.recall(bracelet, last);
                    seen.insert(bracelet, last);
                }
            }
            Err(error) => tracing::warn!(%error, "where bracelets were heard before is unavailable"),
        }
        seen
    }

    fn everywhere(&self) -> Vec<Arc<Live>> {
        self.live.lock().unwrap_or_else(PoisonError::into_inner).values().cloned().collect()
    }

    pub async fn count_seconds(self) {
        let mut seconds = tokio::time::interval(SECOND);
        loop {
            seconds.tick().await;
            for live in self.everywhere() {
                live.end_second(SystemTime::now());
            }
        }
    }

    fn announce(&self, station: BasestationId, online: bool) {
        for live in self.everywhere() {
            live.publish(event::Kind::PlaceStatus(PlaceStatus { place_id: station.0.into(), online }));
        }
    }

    pub fn station_connected(&self, station: BasestationId, peer: SocketAddr) {
        let mut stations = self.stations.lock().unwrap_or_else(PoisonError::into_inner);
        stations.insert(station, peer);
        self.announce(station, true);
    }

    pub fn station_disconnected(&self, station: BasestationId, peer: SocketAddr) {
        let mut stations = self.stations.lock().unwrap_or_else(PoisonError::into_inner);
        if let Entry::Occupied(current) = stations.entry(station)
            && *current.get() == peer
        {
            current.remove();
            self.announce(station, false);
        }
    }

    pub fn is_online(&self, station: BasestationId) -> bool {
        self.stations.lock().unwrap_or_else(PoisonError::into_inner).contains_key(&station)
    }
}
