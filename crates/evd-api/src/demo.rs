use std::iter;
use std::mem;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::ops::RangeInclusive;
use std::time::{Duration, SystemTime};

use evd_proto::v1::{Charge, ChargeStatus, Delivered, Gender, Input, InputEvent, PlaceKind, event};
use evd_protocol::{BasestationId, BraceletId};
use rand::rngs::StdRng;
use rand::seq::IndexedRandom;
use rand::{RngExt, SeedableRng};
use sqlx::SqlitePool;

use crate::attendees::current_year;
use crate::state::AppState;

const ACCOUNTS: u32 = 640;
const SIMULATED_PEER: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);

struct Place {
    station: BasestationId,
    name: &'static str,
    kind: PlaceKind,
    lat: f64,
    lon: f64,
    pull: u32,
}

impl Place {
    const fn new(id: u16, name: &'static str, kind: PlaceKind, (lat, lon): (f64, f64), pull: u32) -> Self {
        Self { station: BasestationId(id), name, kind, lat, lon, pull }
    }

    const fn sells(&self) -> bool {
        matches!(self.kind, PlaceKind::Bar | PlaceKind::Food | PlaceKind::Shop)
    }
}

static PLACES: [Place; 10] = [
    Place::new(1, "Main stage", PlaceKind::Stage, (45.4135, 25.5383), 30),
    Place::new(2, "Forest stage", PlaceKind::Stage, (45.4139, 25.5428), 18),
    Place::new(3, "Summit bar", PlaceKind::Bar, (45.4138, 25.5405), 14),
    Place::new(4, "Creek bar", PlaceKind::Bar, (45.4132, 25.5439), 9),
    Place::new(5, "Food court", PlaceKind::Food, (45.4126, 25.5394), 12),
    Place::new(6, "Merch tent", PlaceKind::Shop, (45.4126, 25.5370), 4),
    Place::new(7, "North gate", PlaceKind::Entrance, (45.4146, 25.5394), 4),
    Place::new(8, "South gate", PlaceKind::Entrance, (45.4117, 25.5376), 5),
    Place::new(9, "Camping", PlaceKind::Camping, (45.4148, 25.5437), 8),
    Place::new(10, "Toilets", PlaceKind::Toilets, (45.4130, 25.5414), 6),
];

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

const NAMES: [&str; 40] = [
    "Ana",
    "Andrei",
    "Alexandra",
    "Bianca",
    "Bogdan",
    "Călin",
    "Carla",
    "Cristi",
    "Daria",
    "David",
    "Diana",
    "Elena",
    "Emma",
    "Filip",
    "Gabriela",
    "Horia",
    "Ioana",
    "Irina",
    "Iulia",
    "Jakob",
    "Lara",
    "Luca",
    "Marco",
    "Maria",
    "Matei",
    "Mihai",
    "Mira",
    "Nora",
    "Oana",
    "Paul",
    "Radu",
    "Raluca",
    "Sara",
    "Sofia",
    "Ștefan",
    "Teo",
    "Tudor",
    "Vera",
    "Vlad",
    "Zoe",
];

const INITIALS: [&str; 16] = ["A", "B", "C", "D", "E", "G", "I", "L", "M", "N", "P", "R", "S", "T", "V", "Z"];

const CREW_FIRST: [&str; 10] = ["Bass", "Trap", "Pine", "Echo", "Night", "Cabin", "Goat", "Moon", "Neon", "Thunder"];
const CREW_LAST: [&str; 6] = ["crew", "club", "squad", "pack", "union", "society"];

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
    at: &'static Place,
    crew: Option<u32>,
}

pub struct Demo {
    state: AppState,
    rng: StdRng,
    wearers: Vec<Wearer>,
    charges: u32,
    messages: u32,
}

impl Demo {
    pub async fn seed(state: AppState) -> sqlx::Result<Self> {
        let mut rng = StdRng::seed_from_u64(1);
        seed_places(&state.db).await?;
        let mut wearers = seed_people(&state.db, &mut rng).await?;
        seed_crews(&state.db, &mut rng, &mut wearers).await?;
        for place in &PLACES {
            state.station_connected(place.station, SIMULATED_PEER);
        }
        let mut demo = Self { state, rng, wearers, charges: 0, messages: 0 };
        demo.beacon();
        Ok(demo)
    }

    pub async fn run(mut self) {
        loop {
            self.beacon();
            self.step();
            tokio::time::sleep(Duration::from_millis(self.rng.random_range(300..1_500))).await;
        }
    }

    fn beacon(&mut self) {
        for wearer in &self.wearers {
            if self.state.is_online(wearer.at.station) {
                let rssi = self.rng.random_range(AT_PLACE_RSSI);
                self.state.bracelet_heard(wearer.bracelet, wearer.at.station, rssi);
            }
        }
    }

    fn walk(&mut self, walker: Wearer, to: &'static Place) {
        let crew = walker.crew.filter(|_| self.rng.random_bool(0.6));
        for wearer in &mut self.wearers {
            if wearer.bracelet == walker.bracelet || (crew.is_some() && wearer.crew == crew) {
                wearer.at = to;
                self.state.bracelet_heard(wearer.bracelet, to.station, WALKING_UP_RSSI);
            }
        }
    }

    fn step(&mut self) {
        let Some(&wearer) = self.wearers.choose(&mut self.rng) else { return };
        let bracelet = wearer.bracelet.to_string();
        let place_id = wearer.at.station.0.into();
        let heard = self.state.is_online(wearer.at.station);
        match pick(&mut self.rng, &HAPPENINGS) {
            Happening::Walk => {
                let reachable: Vec<_> = PLACES
                    .iter()
                    .filter(|place| place.station != wearer.at.station && self.state.is_online(place.station))
                    .collect();
                if let Ok(&next) = reachable.choose_weighted(&mut self.rng, |place| place.pull) {
                    self.walk(wearer, next);
                }
            }
            Happening::Press if heard => {
                let input = Input::ButtonPress.into();
                self.state.publish(event::Kind::Input(InputEvent { bracelet, input, place_id }));
            }
            Happening::Pay if wearer.at.sells() => {
                self.charges += 1;
                self.state.publish(event::Kind::Charge(Charge {
                    id: self.charges,
                    merchant_id: place_id,
                    amount_cents: self.rng.random_range(3..=18) * 500,
                    status: pick(&mut self.rng, &CHARGE_OUTCOMES).into(),
                    bracelet: Some(bracelet),
                    created_at: Some(SystemTime::now().into()),
                }));
            }
            Happening::Receive if heard => {
                self.messages += 1;
                let message_id = self.messages;
                self.state.publish(event::Kind::Delivered(Delivered { bracelet, message_id, place_id }));
            }
            Happening::StationFlap => match PLACES.iter().find(|place| !self.state.is_online(place.station)) {
                Some(offline) => self.state.station_connected(offline.station, SIMULATED_PEER),
                None => self.state.station_disconnected(wearer.at.station, SIMULATED_PEER),
            },
            Happening::Press | Happening::Pay | Happening::Receive => {}
        }
    }
}

async fn seed_places(db: &SqlitePool) -> sqlx::Result<()> {
    for place in &PLACES {
        sqlx::query("INSERT INTO places (id, name, kind, lat, lon) VALUES (?, ?, ?, ?, ?)")
            .bind(place.station.0)
            .bind(place.name)
            .bind(i32::from(place.kind))
            .bind(place.lat)
            .bind(place.lon)
            .execute(db)
            .await?;
    }
    Ok(())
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
        let name = format!("{} {}.", pick_evenly(rng, &NAMES), pick_evenly(rng, &INITIALS));
        let birth_year = pick(rng, &AGES).map(|ages| current_year() - rng.random_range(ages));
        let gender = i32::from(pick(rng, &GENDERS));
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

fn pick_place(rng: &mut StdRng) -> &'static Place {
    PLACES.choose_weighted(rng, |place| place.pull).expect("demo weights are positive")
}

fn pick_evenly<'a, T>(rng: &mut StdRng, options: &'a [T]) -> &'a T {
    options.choose(rng).expect("demo lists are not empty")
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::analytics::Analytics;
    use crate::apple::Apple;
    use crate::config::{Config, Database};

    #[tokio::test]
    async fn simulated_events_only_mention_seeded_bracelets_and_places() {
        let config = Config::from_env().unwrap();
        let db = Database::Demo.open().await.unwrap();
        let state = AppState::new(
            db,
            Analytics::spawn(&config.clickhouse),
            config.auth,
            Apple::new(Vec::new()),
            Default::default(),
        );
        let mut demo = Demo::seed(state.clone()).await.unwrap();
        let mut events = state.events.subscribe();
        (0..300).for_each(|_| demo.step());

        let bracelets: Vec<String> = sqlx::query_scalar("SELECT id FROM bracelets").fetch_all(&state.db).await.unwrap();
        let bracelets: HashSet<String> = bracelets.into_iter().collect();
        let places: Vec<u32> = sqlx::query_scalar("SELECT id FROM places").fetch_all(&state.db).await.unwrap();
        let mut seen = 0;
        while let Ok(event) = events.try_recv() {
            let (bracelet, place) = match event.kind.unwrap() {
                event::Kind::Moved(moved) => (Some(moved.bracelet), moved.to_place),
                event::Kind::Delivered(delivered) => (Some(delivered.bracelet), delivered.place_id),
                event::Kind::Input(input) => (Some(input.bracelet), input.place_id),
                event::Kind::Charge(charge) => (charge.bracelet, charge.merchant_id),
                event::Kind::PlaceStatus(status) => (None, status.place_id),
                event::Kind::Occupancy(_) => unreachable!("the demo does not simulate occupancy"),
            };
            assert!(bracelet.is_none_or(|bracelet| bracelets.contains(&bracelet)));
            assert!(places.contains(&place));
            seen += 1;
        }
        assert!(seen > 150, "{seen}");
    }
}
