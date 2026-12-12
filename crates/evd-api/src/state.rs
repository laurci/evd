use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use evd_proto::v1::{Event, PlaceStatus, event};
use evd_protocol::BasestationId;
use sqlx::SqlitePool;
use tokio::sync::broadcast;

use crate::analytics::Analytics;
use crate::apple::Apple;
use crate::config::AuthMode;

#[derive(Clone)]
pub struct AppState {
    pub db: SqlitePool,
    pub events: broadcast::Sender<Event>,
    pub analytics: Analytics,
    pub auth: AuthMode,
    pub apple: Apple,
    stations: Arc<Mutex<HashMap<BasestationId, SocketAddr>>>,
}

impl AppState {
    pub fn new(db: SqlitePool, analytics: Analytics, auth: AuthMode, apple: Apple) -> Self {
        let (events, _) = broadcast::channel(1024);
        Self { db, events, analytics, auth, apple, stations: Arc::default() }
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

    pub fn is_online(&self, station: BasestationId) -> bool {
        self.stations.lock().unwrap_or_else(PoisonError::into_inner).contains_key(&station)
    }
}
