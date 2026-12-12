use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use evd_proto::v1::{Event, InstallationSettings, Location, Moved, PlaceStatus, event};
use evd_protocol::{BasestationId, BraceletId};
use sqlx::SqlitePool;
use tokio::sync::broadcast;

use crate::analytics::Analytics;
use crate::apple::Apple;
use crate::config::AuthMode;
use crate::locate::{Fix, Locator};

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
        Self { db, events, analytics, auth, apple, settings, stations: Arc::default(), locator: Arc::default() }
    }

    pub fn publish(&self, kind: event::Kind) {
        let event = Event { at: Some(SystemTime::now().into()), kind: Some(kind) };
        let _no_subscribers_is_fine = self.events.send(event);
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
        locator.located(SystemTime::now()).map(|(bracelet, fix)| (bracelet, location(fix))).collect()
    }

    pub fn is_online(&self, station: BasestationId) -> bool {
        self.stations.lock().unwrap_or_else(PoisonError::into_inner).contains_key(&station)
    }
}
