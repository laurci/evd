use std::collections::HashSet;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use evd_proto::v1::{Event, PlaceStatus, event};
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
    online_places: Arc<Mutex<HashSet<u32>>>,
}

impl AppState {
    pub fn new(db: SqlitePool, analytics: Analytics, auth: AuthMode, apple: Apple) -> Self {
        let (events, _) = broadcast::channel(1024);
        Self { db, events, analytics, auth, apple, online_places: Arc::default() }
    }

    pub fn publish(&self, kind: event::Kind) {
        let event = Event { at: Some(SystemTime::now().into()), kind: Some(kind) };
        let _no_subscribers_is_fine = self.events.send(event);
    }

    pub fn set_place_online(&self, place_id: u32, online: bool) {
        let mut places = self.online_places.lock().unwrap_or_else(PoisonError::into_inner);
        if online {
            places.insert(place_id)
        } else {
            places.remove(&place_id)
        };
        drop(places);
        self.publish(event::Kind::PlaceStatus(PlaceStatus { place_id, online }));
    }

    pub fn online_places(&self) -> HashSet<u32> {
        self.online_places.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}
