use std::collections::HashSet;
use std::iter;
use std::mem;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::ops::RangeInclusive;
use std::time::{Duration, SystemTime};

use evd_proto::v1::{Charge, ChargeStatus, Delivered, Gender, Input, InputEvent, PlaceKind, event};
use evd_protocol::{BasestationId, BraceletId};
use prost_types::Timestamp;
use rand::rngs::StdRng;
use rand::seq::IndexedRandom;
use rand::{RngExt, SeedableRng};
use sqlx::{SqliteExecutor, SqlitePool};

use crate::attendees::current_year;
use crate::history::SimulatedHistory;
use crate::state::AppState;

const ACCOUNTS: u32 = 640;
const SIMULATED_PEER: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);

const MAP: &[u8] = include_bytes!("demo-map.svg");

struct SeedPlace {
    station: BasestationId,
    name: &'static str,
    kind: PlaceKind,
    x: f64,
    y: f64,
    pull: u32,
}

impl SeedPlace {
    const fn new(id: u16, name: &'static str, kind: PlaceKind, (x, y): (f64, f64), pull: u32) -> Self {
        Self { station: BasestationId(id), name, kind, x, y, pull }
    }
}

static PLACES: [SeedPlace; 10] = [
    SeedPlace::new(1, "Main stage", PlaceKind::Stage, (0.265, 0.40), 30),
    SeedPlace::new(2, "Forest stage", PlaceKind::Stage, (0.745, 0.31), 18),
    SeedPlace::new(3, "Summit bar", PlaceKind::Bar, (0.50, 0.20), 14),
    SeedPlace::new(4, "Creek bar", PlaceKind::Bar, (0.83, 0.56), 9),
    SeedPlace::new(5, "Food court", PlaceKind::Food, (0.475, 0.57), 12),
    SeedPlace::new(6, "Merch tent", PlaceKind::Shop, (0.17, 0.66), 4),
    SeedPlace::new(7, "North gate", PlaceKind::Entrance, (0.35, 0.09), 4),
    SeedPlace::new(8, "South gate", PlaceKind::Entrance, (0.325, 0.90), 5),
    SeedPlace::new(9, "Camping", PlaceKind::Camping, (0.69, 0.80), 8),
    SeedPlace::new(10, "Toilets", PlaceKind::Toilets, (0.615, 0.46), 6),
];

const ADDED_PLACE_PULL: u32 = 10;

const MERCHANTS: [(u16, &str); 4] =
    [(3, "Summit Beers"), (4, "Creek Cocktails"), (5, "Goulash Hut"), (6, "Merch Tent")];

#[derive(Clone, Copy)]
struct Place {
    station: BasestationId,
    merchant: Option<u32>,
    pull: u32,
}

async fn load_places(db: &SqlitePool) -> sqlx::Result<Vec<Place>> {
    sqlx::query(
        "INSERT INTO merchants (name, place_id) SELECT name, id FROM places
         WHERE kind IN (?, ?, ?) AND id NOT IN (SELECT place_id FROM merchants WHERE place_id IS NOT NULL)",
    )
    .bind(i32::from(PlaceKind::Bar))
    .bind(i32::from(PlaceKind::Food))
    .bind(i32::from(PlaceKind::Shop))
    .execute(db)
    .await?;
    let rows: Vec<(u16, Option<u32>)> = sqlx::query_as(
        "SELECT places.id, MIN(merchants.id) FROM places LEFT JOIN merchants ON place_id = places.id GROUP BY places.id",
    )
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, merchant)| Place {
            station: BasestationId(id),
            merchant,
            pull: PLACES.iter().find(|seed| seed.station.0 == id).map_or(ADDED_PLACE_PULL, |seed| seed.pull),
        })
        .collect())
}

const COUNTRIES: [(&str, u32); 12] = [
    ("RO", 58),
    ("MD", 7),
    ("HU", 6),
    ("BG", 6),
    ("DE", 5),
    ("IT", 4),
    ("GB", 4),
    ("FR", 3),
    ("PL", 3),
    ("AT", 2),
    ("NL", 1),
    ("", 6),
];

const AGES: [(Option<RangeInclusive<u32>>, u32); 8] = [
    (Some(16..=19), 10),
    (Some(20..=24), 34),
    (Some(25..=29), 27),
    (Some(30..=34), 13),
    (Some(35..=39), 6),
    (Some(40..=44), 3),
    (Some(45..=58), 2),
    (None, 5),
];

const GENDERS: [(Gender, u32); 4] =
    [(Gender::Female, 46), (Gender::Male, 45), (Gender::Other, 3), (Gender::Unspecified, 6)];

const WOMEN: [&str; 22] = [
    "Ana",
    "Alexandra",
    "Bianca",
    "Carla",
    "Daria",
    "Diana",
    "Elena",
    "Emma",
    "Gabriela",
    "Ioana",
    "Irina",
    "Iulia",
    "Lara",
    "Maria",
    "Mira",
    "Nora",
    "Oana",
    "Raluca",
    "Sara",
    "Sofia",
    "Vera",
    "Zoe",
];
const MEN: [&str; 18] = [
    "Andrei", "Bogdan", "Călin", "Cristi", "David", "Filip", "Horia", "Jakob", "Luca", "Marco", "Matei", "Mihai",
    "Paul", "Radu", "Ștefan", "Teo", "Tudor", "Vlad",
];

const INITIALS: [&str; 16] = ["A", "B", "C", "D", "E", "G", "I", "L", "M", "N", "P", "R", "S", "T", "V", "Z"];

const CREW_FIRST: [&str; 10] = ["Bass", "Trap", "Pine", "Echo", "Night", "Cabin", "Goat", "Moon", "Neon", "Thunder"];
const CREW_LAST: [&str; 6] = ["crew", "club", "squad", "pack", "union", "society"];

const ENTRANCES: [BasestationId; 2] = [BasestationId(7), BasestationId(8)];
const PASSED_THROUGH: [BasestationId; 3] = [BasestationId(7), BasestationId(8), BasestationId(10)];
const STAYS_MIN: [(u32, u32); 4] = [(4, 30), (12, 35), (28, 25), (55, 10)];

const AT_PLACE_RSSI: RangeInclusive<i8> = -64..=-58;
const WALKING_UP_RSSI: i8 = -45;

#[derive(Clone, Copy)]
enum Happening {
    Walk,
    Press,
    Pay,
    Receive,
    StationFlap,
}

const HAPPENINGS: [(Happening, u32); 5] = [
    (Happening::Walk, 55),
    (Happening::Pay, 28),
    (Happening::Press, 9),
    (Happening::Receive, 6),
    (Happening::StationFlap, 2),
];

const CHARGE_OUTCOMES: [(ChargeStatus, u32); 3] =
    [(ChargeStatus::Approved, 90), (ChargeStatus::Declined, 7), (ChargeStatus::TimedOut, 3)];

fn pick<T: Clone>(rng: &mut StdRng, options: &[(T, u32)]) -> T {
    options.choose_weighted(rng, |(_, weight)| *weight).expect("demo weights are positive").0.clone()
}

#[derive(Clone, Copy)]
struct Wearer {
    bracelet: BraceletId,
    at: BasestationId,
    crew: Option<u32>,
}

pub struct Demo {
    state: AppState,
    history: SimulatedHistory,
    rng: StdRng,
    places: Vec<Place>,
    wearers: Vec<Wearer>,
    messages: u32,
}

impl Demo {
    pub async fn seed(state: AppState, history: SimulatedHistory) -> sqlx::Result<Self> {
        let mut rng = StdRng::seed_from_u64(1);
        seed_map(&state.db).await?;
        let mut wearers = seed_people(&state.db, &mut rng).await?;
        seed_crews(&state.db, &mut rng, &mut wearers).await?;
        let places = load_places(&state.db).await?;
        seed_past(&state.db, &mut rng, &places, &wearers, &history).await?;
        for place in &places {
            state.station_connected(place.station, SIMULATED_PEER);
        }
        let mut demo = Self { state, history, rng, places, wearers, messages: 0 };
        demo.beacon();
        Ok(demo)
    }

    pub async fn run(mut self) {
        loop {
            match load_places(&self.state.db).await {
                Ok(places) => self.follow_edits(places),
                Err(error) => tracing::warn!(%error, "demo could not reload places"),
            }
            self.beacon();
            if let Err(error) = self.step().await {
                tracing::warn!(%error, "demo step failed");
            }
            tokio::time::sleep(Duration::from_millis(self.rng.random_range(300..1_500))).await;
        }
    }

    fn follow_edits(&mut self, places: Vec<Place>) {
        let known: HashSet<_> = self.places.iter().map(|place| place.station).collect();
        let current: HashSet<_> = places.iter().map(|place| place.station).collect();
        let added: HashSet<_> = current.difference(&known).copied().collect();
        self.places = places;
        for station in &added {
            self.state.station_connected(*station, SIMULATED_PEER);
        }
        if added.is_empty() && current.len() == known.len() {
            return;
        }
        for wearer in &mut self.wearers {
            let Ok(next) = self.places.choose_weighted(&mut self.rng, |place| place.pull) else { return };
            if added.contains(&next.station) || !current.contains(&wearer.at) {
                wearer.at = next.station;
                self.state.bracelet_heard(wearer.bracelet, wearer.at, WALKING_UP_RSSI);
                self.history.arrive(wearer.bracelet, wearer.at, SystemTime::now());
            }
        }
    }

    fn beacon(&mut self) {
        for wearer in &self.wearers {
            if self.state.is_online(wearer.at) {
                let rssi = self.rng.random_range(AT_PLACE_RSSI);
                self.state.bracelet_heard(wearer.bracelet, wearer.at, rssi);
            }
        }
    }

    fn walk(&mut self, walker: Wearer, to: BasestationId) {
        let crew = walker.crew.filter(|_| self.rng.random_bool(0.6));
        for wearer in &mut self.wearers {
            if wearer.bracelet == walker.bracelet || (crew.is_some() && wearer.crew == crew) {
                wearer.at = to;
                self.state.bracelet_heard(wearer.bracelet, to, WALKING_UP_RSSI);
                self.history.arrive(wearer.bracelet, to, SystemTime::now());
            }
        }
    }

    async fn step(&mut self) -> sqlx::Result<()> {
        let Some(&wearer) = self.wearers.choose(&mut self.rng) else { return Ok(()) };
        let bracelet = wearer.bracelet.to_string();
        let place_id = wearer.at.0.into();
        let heard = self.state.is_online(wearer.at);
        match pick(&mut self.rng, &HAPPENINGS) {
            Happening::Walk => {
                let reachable: Vec<Place> = self
                    .places
                    .iter()
                    .copied()
                    .filter(|place| place.station != wearer.at && self.state.is_online(place.station))
                    .collect();
                if let Ok(next) = reachable.choose_weighted(&mut self.rng, |place| place.pull) {
                    self.walk(wearer, next.station);
                }
            }
            Happening::Press if heard => {
                let input = Input::ButtonPress.into();
                self.state.publish(event::Kind::Input(InputEvent { bracelet, input, place_id }));
            }
            Happening::Pay => {
                let here = self.places.iter().find(|place| place.station == wearer.at);
                if let Some(merchant) = here.and_then(|place| place.merchant) {
                    let sale = Sale::random(&mut self.rng, merchant, wearer.bracelet, SystemTime::now());
                    let charge = sale.save(&self.state.db).await?;
                    self.state.publish(event::Kind::Charge(charge));
                }
            }
            Happening::Receive if heard => {
                self.messages += 1;
                let message_id = self.messages;
                self.state.publish(event::Kind::Delivered(Delivered { bracelet, message_id, place_id }));
            }
            Happening::StationFlap => match self.places.iter().find(|place| !self.state.is_online(place.station)) {
                Some(offline) => self.state.station_connected(offline.station, SIMULATED_PEER),
                None => self.state.station_disconnected(wearer.at, SIMULATED_PEER),
            },
            Happening::Press | Happening::Receive => {}
        }
        Ok(())
    }
}

struct Sale {
    merchant: u32,
    bracelet: BraceletId,
    amount_cents: u32,
    status: ChargeStatus,
    at: SystemTime,
}

impl Sale {
    fn random(rng: &mut StdRng, merchant: u32, bracelet: BraceletId, at: SystemTime) -> Self {
        let amount_cents = rng.random_range(3..=18) * 500;
        Self { merchant, bracelet, amount_cents, status: pick(rng, &CHARGE_OUTCOMES), at }
    }

    async fn save(self, db: impl SqliteExecutor<'_>) -> sqlx::Result<Charge> {
        let created_at = Timestamp::from(self.at);
        let id = sqlx::query_scalar(
            "INSERT INTO charges (merchant_id, amount_cents, status, bracelet_id, created_at)
             VALUES (?, ?, ?, ?, datetime(?, 'unixepoch')) RETURNING id",
        )
        .bind(self.merchant)
        .bind(self.amount_cents)
        .bind(i32::from(self.status))
        .bind(self.bracelet.to_string())
        .bind(created_at.seconds)
        .fetch_one(db)
        .await?;
        Ok(Charge {
            id,
            merchant_id: self.merchant,
            amount_cents: self.amount_cents,
            status: self.status.into(),
            bracelet: Some(self.bracelet.to_string()),
            created_at: Some(created_at),
        })
    }
}

async fn seed_map(db: &SqlitePool) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO festival_map (id, image) VALUES (1, ?)").bind(MAP).execute(db).await?;
    for place in &PLACES {
        sqlx::query("INSERT INTO places (id, name, kind, x, y) VALUES (?, ?, ?, ?, ?)")
            .bind(place.station.0)
            .bind(place.name)
            .bind(i32::from(place.kind))
            .bind(place.x)
            .bind(place.y)
            .execute(db)
            .await?;
    }
    for (place, name) in MERCHANTS {
        sqlx::query("INSERT INTO merchants (id, name, place_id) VALUES (?, ?, ?)")
            .bind(place)
            .bind(name)
            .bind(place)
            .execute(db)
            .await?;
    }
    Ok(())
}

async fn seed_past(
    db: &SqlitePool,
    rng: &mut StdRng,
    places: &[Place],
    wearers: &[Wearer],
    history: &SimulatedHistory,
) -> sqlx::Result<()> {
    const MINUTE: Duration = Duration::from_secs(60);
    let now = SystemTime::now();
    let mut tx = db.begin().await?;
    for wearer in wearers {
        let mut at = now - MINUTE * rng.random_range(90..540);
        let mut here = *pick_evenly(rng, &ENTRANCES);
        loop {
            history.arrive(wearer.bracelet, here, at);
            let lingering = if PASSED_THROUGH.contains(&here) { 0 } else { pick(rng, &STAYS_MIN) };
            let stay = MINUTE * (lingering + rng.random_range(2..9));
            if at + stay >= now - MINUTE {
                break;
            }
            let merchant = places.iter().find(|place| place.station == here).and_then(|place| place.merchant);
            if let Some(merchant) = merchant.filter(|_| rng.random_bool(0.7)) {
                let paid_at = at + stay.mul_f64(rng.random_range(0.1..0.9));
                Sale::random(rng, merchant, wearer.bracelet, paid_at).save(&mut *tx).await?;
            }
            at += stay;
            here = pick_place(rng);
        }
        history.arrive(wearer.bracelet, wearer.at, at.max(now - MINUTE * 45));
    }
    tx.commit().await
}

async fn seed_people(db: &SqlitePool, rng: &mut StdRng) -> sqlx::Result<Vec<Wearer>> {
    let mut wearers = Vec::new();
    let mut tx = db.begin().await?;
    for account in 1..=ACCOUNTS {
        sqlx::query("INSERT INTO attendees (id, apple_id) VALUES (?, ?)")
            .bind(account)
            .bind(format!("demo-{account}"))
            .execute(&mut *tx)
            .await?;
        if rng.random_bool(0.14) {
            continue;
        }
        let gender = pick(rng, &GENDERS);
        let names = match gender {
            Gender::Female => &WOMEN[..],
            Gender::Male => &MEN[..],
            Gender::Other | Gender::Unspecified => pick_evenly(rng, &[&WOMEN[..], &MEN[..]]),
        };
        let name = format!("{} {}.", pick_evenly(rng, names), pick_evenly(rng, &INITIALS));
        let birth_year = pick(rng, &AGES).map(|ages| current_year() - rng.random_range(ages));
        let gender = i32::from(gender);
        let country = pick(rng, &COUNTRIES);
        sqlx::query(
            "INSERT INTO profiles (attendee_id, display_name, birth_year, gender, country) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(account)
        .bind(&name)
        .bind(birth_year)
        .bind(gender)
        .bind(country)
        .execute(&mut *tx)
        .await?;
        if rng.random_bool(0.22) {
            continue;
        }
        let bracelet = BraceletId::from_serial(rng.random());
        sqlx::query(
            "INSERT INTO bracelets (id, display_name, birth_year, gender, country, battery_pct)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(bracelet.to_string())
        .bind(&name)
        .bind(birth_year)
        .bind(gender)
        .bind(country)
        .bind(rng.random_range(20..=100))
        .execute(&mut *tx)
        .await?;
        wearers.push(Wearer { bracelet, at: pick_place(rng), crew: None });
    }
    tx.commit().await?;
    Ok(wearers)
}

async fn seed_crews(db: &SqlitePool, rng: &mut StdRng, wearers: &mut [Wearer]) -> sqlx::Result<()> {
    let names = CREW_LAST.iter().flat_map(|last| CREW_FIRST.iter().map(move |first| format!("{first} {last}")));
    let mut tx = db.begin().await?;
    let mut rest = wearers;
    for (id, name) in iter::zip(1.., names) {
        let Some((crew, others)) = mem::take(&mut rest).split_at_mut_checked(rng.random_range(2..=7)) else { break };
        rest = others;
        sqlx::query("INSERT INTO groups (id, name) VALUES (?, ?)").bind(id).bind(name).execute(&mut *tx).await?;
        let meeting_point = pick_place(rng);
        for wearer in crew {
            wearer.crew = Some(id);
            if rng.random_bool(0.75) {
                wearer.at = meeting_point;
            }
            sqlx::query("INSERT INTO group_members (group_id, bracelet_id) VALUES (?, ?)")
                .bind(id)
                .bind(wearer.bracelet.to_string())
                .execute(&mut *tx)
                .await?;
        }
    }
    tx.commit().await
}

fn pick_place(rng: &mut StdRng) -> BasestationId {
    PLACES.choose_weighted(rng, |place| place.pull).expect("demo weights are positive").station
}

fn pick_evenly<'a, T>(rng: &mut StdRng, options: &'a [T]) -> &'a T {
    options.choose(rng).expect("demo lists are not empty")
}

#[cfg(test)]
mod tests {
    use std::cmp::Reverse;

    use evd_proto::v1::ListChargesRequest;
    use evd_proto::v1::payments_server::Payments;
    use tonic::Request;

    use super::*;
    use crate::analytics::Analytics;
    use crate::apple::Apple;
    use crate::config::{Config, Database};
    use crate::grpc::Api;

    async fn demo() -> (Demo, AppState) {
        let config = Config::from_env().unwrap();
        let db = Database::Demo.open().await.unwrap();
        let history = SimulatedHistory::default();
        let state = AppState::new(
            db,
            Analytics::Simulated(history.clone()),
            config.auth,
            Apple::new(Vec::new()),
            Default::default(),
        );
        (Demo::seed(state.clone(), history).await.unwrap(), state)
    }

    #[tokio::test]
    async fn the_crowd_follows_places_as_they_are_added_and_deleted() {
        const MAIN_STAGE: BasestationId = BasestationId(1);
        const ADDED: BasestationId = BasestationId(42);
        let (mut demo, state) = demo().await;
        assert!(demo.wearers.iter().any(|wearer| wearer.at == MAIN_STAGE));

        sqlx::query("DELETE FROM places WHERE id = 1").execute(&state.db).await.unwrap();
        sqlx::query("INSERT INTO places (id, name, kind) VALUES (42, 'Cinema', 0)").execute(&state.db).await.unwrap();
        demo.follow_edits(load_places(&state.db).await.unwrap());
        for _ in 0..300 {
            demo.step().await.unwrap();
        }

        assert!(demo.wearers.iter().all(|wearer| wearer.at != MAIN_STAGE));
        assert!(demo.wearers.iter().any(|wearer| wearer.at == ADDED));
    }

    #[tokio::test]
    async fn simulated_events_only_mention_seeded_bracelets_and_places() {
        let (mut demo, state) = demo().await;
        let mut events = state.events.subscribe();
        for _ in 0..300 {
            demo.step().await.unwrap();
        }

        let bracelets: Vec<String> = sqlx::query_scalar("SELECT id FROM bracelets").fetch_all(&state.db).await.unwrap();
        let bracelets: HashSet<String> = bracelets.into_iter().collect();
        let places: Vec<u32> = sqlx::query_scalar("SELECT id FROM places").fetch_all(&state.db).await.unwrap();
        let merchants: Vec<u32> = sqlx::query_scalar("SELECT id FROM merchants").fetch_all(&state.db).await.unwrap();
        let mut seen = 0;
        while let Ok(event) = events.try_recv() {
            let (bracelet, place) = match event.kind.unwrap() {
                event::Kind::Moved(moved) => (Some(moved.bracelet), Some(moved.to_place)),
                event::Kind::Delivered(delivered) => (Some(delivered.bracelet), Some(delivered.place_id)),
                event::Kind::Input(input) => (Some(input.bracelet), Some(input.place_id)),
                event::Kind::Charge(charge) => {
                    assert!(merchants.contains(&charge.merchant_id));
                    (charge.bracelet, None)
                }
                event::Kind::PlaceStatus(status) => (None, Some(status.place_id)),
                event::Kind::Positions(_) | event::Kind::Lost(_) | event::Kind::Occupancy(_) => {
                    unreachable!("simulated steps do not publish these")
                }
            };
            assert!(bracelet.is_none_or(|bracelet| bracelets.contains(&bracelet)));
            assert!(place.is_none_or(|place| places.contains(&place)));
            seen += 1;
        }
        assert!(seen > 150, "{seen}");
    }

    #[tokio::test]
    async fn histories_run_up_to_where_everyone_is_now() {
        let (mut demo, state) = demo().await;
        for _ in 0..300 {
            demo.step().await.unwrap();
        }
        for wearer in &demo.wearers {
            let visits = state.analytics.visits(wearer.bracelet).await.unwrap();
            assert_eq!(visits.last().map(|visit| visit.station), Some(wearer.at));
            assert!(visits.iter().all(|visit| visit.arrived_at <= visit.left_at));
            assert!(visits.is_sorted_by_key(|visit| visit.arrived_at));
        }
    }

    #[tokio::test]
    async fn charges_are_listed_per_bracelet_with_the_newest_first() {
        let (demo, state) = demo().await;
        let api = Api(state);
        let mut paid = 0;
        for wearer in &demo.wearers {
            let bracelet = wearer.bracelet.to_string();
            let request = Request::new(ListChargesRequest { bracelet: bracelet.clone() });
            let charges = api.list_charges(request).await.unwrap().into_inner().charges;
            assert!(charges.iter().all(|charge| charge.bracelet.as_deref() == Some(&bracelet)));
            assert!(charges.is_sorted_by_key(|charge| Reverse(charge.created_at.map(|at| at.seconds))));
            paid += charges.len();
        }
        let saved: u32 = sqlx::query_scalar("SELECT COUNT(*) FROM charges").fetch_one(&api.0.db).await.unwrap();
        assert!(saved > 100);
        assert_eq!(u32::try_from(paid), Ok(saved));
    }
}
