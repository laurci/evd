use std::collections::HashSet;
use std::iter;
use std::mem;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::ops::{Range, RangeInclusive};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use evd_proto::v1::{Charge, ChargeStatus, Delivered, Gender, PlaceKind, event};
use evd_protocol::{BasestationId, BraceletId};
use prost_types::Timestamp;
use rand::rngs::StdRng;
use rand::seq::IndexedRandom;
use rand::{RngExt, SeedableRng};
use sqlx::{SqliteConnection, SqliteExecutor, SqlitePool};

use crate::attendees::current_year;
use crate::festivals::FestivalId;
use crate::history::SimulatedHistory;
use crate::live::Live;
use crate::state::AppState;

pub const FIRST: FestivalId = FestivalId(1);
const ACCOUNTS: u32 = 640;
const ACCOUNTS_AT_A_VENUE: RangeInclusive<u32> = 280..=760;
const SIMULATED_PEER: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);

const MAP: &[u8] = include_bytes!("demo-map.svg");

struct SeedPlace {
    station: BasestationId,
    name: &'static str,
    kind: PlaceKind,
    x: f64,
    y: f64,
}

impl SeedPlace {
    const fn new(id: u16, name: &'static str, kind: PlaceKind, (x, y): (f64, f64)) -> Self {
        Self { station: BasestationId(id), name, kind, x, y }
    }
}

static PLACES: [SeedPlace; 10] = [
    SeedPlace::new(1, "Main stage", PlaceKind::Stage, (0.265, 0.40)),
    SeedPlace::new(2, "Forest stage", PlaceKind::Stage, (0.745, 0.31)),
    SeedPlace::new(3, "Summit bar", PlaceKind::Bar, (0.50, 0.20)),
    SeedPlace::new(4, "Creek bar", PlaceKind::Bar, (0.83, 0.56)),
    SeedPlace::new(5, "Food court", PlaceKind::Food, (0.475, 0.57)),
    SeedPlace::new(6, "Merch tent", PlaceKind::Shop, (0.17, 0.66)),
    SeedPlace::new(7, "North gate", PlaceKind::Entrance, (0.35, 0.09)),
    SeedPlace::new(8, "South gate", PlaceKind::Entrance, (0.325, 0.90)),
    SeedPlace::new(9, "Camping", PlaceKind::Camping, (0.69, 0.80)),
    SeedPlace::new(10, "Toilets", PlaceKind::Toilets, (0.615, 0.46)),
];

const MERCHANTS: [(u16, &str); 4] =
    [(3, "Summit Beers"), (4, "Creek Cocktails"), (5, "Goulash Hut"), (6, "Merch Tent")];

type Menu = [(&'static str, u32); 4];

const DRINKS: Menu = [("Draft beer", 1_800), ("Gin tonic", 3_200), ("Lemonade", 1_500), ("Water", 800)];
const FOOD: Menu = [("Burger", 3_800), ("Goulash", 3_500), ("Langoș", 2_400), ("Fries", 1_600)];
const MERCH: Menu = [("T-shirt", 12_000), ("Cap", 7_000), ("Tote bag", 5_000), ("Poster", 3_000)];

const fn menu(kind: PlaceKind) -> &'static Menu {
    match kind {
        PlaceKind::Food => &FOOD,
        PlaceKind::Shop => &MERCH,
        PlaceKind::Bar
        | PlaceKind::Stage
        | PlaceKind::Entrance
        | PlaceKind::Camping
        | PlaceKind::Toilets
        | PlaceKind::Unspecified => &DRINKS,
    }
}

#[derive(Clone, Copy)]
struct Place {
    station: BasestationId,
    kind: PlaceKind,
    merchant: Option<u32>,
}

impl Place {
    fn pull(&self) -> u32 {
        let usual = match self.kind {
            PlaceKind::Stage => 24,
            PlaceKind::Bar | PlaceKind::Food => 11,
            PlaceKind::Camping | PlaceKind::Unspecified => 8,
            PlaceKind::Toilets => 5,
            PlaceKind::Shop | PlaceKind::Entrance => 4,
        };
        // From 6 to 14, so that places of one kind aren't all as busy.
        let popularity = 6 + u32::from(self.station.0) * 7 % 9;
        usual * popularity
    }

    fn shop(&self) -> Option<(u32, &'static Menu)> {
        self.merchant.map(|merchant| (merchant, menu(self.kind)))
    }

    const fn is_passed_through(&self) -> bool {
        matches!(self.kind, PlaceKind::Entrance | PlaceKind::Toilets)
    }
}

async fn load_places(db: &SqlitePool, festival: FestivalId) -> sqlx::Result<Vec<Place>> {
    sqlx::query(
        "INSERT INTO merchants (festival_id, name, place_id) SELECT festival_id, name, id FROM places
         WHERE festival_id = ? AND kind IN (?, ?, ?) AND id NOT IN (SELECT place_id FROM merchants WHERE place_id IS NOT NULL)",
    )
    .bind(festival)
    .bind(i32::from(PlaceKind::Bar))
    .bind(i32::from(PlaceKind::Food))
    .bind(i32::from(PlaceKind::Shop))
    .execute(db)
    .await?;
    stock_merchants(db).await?;
    let rows: Vec<(u16, i32, Option<u32>)> = sqlx::query_as(
        "SELECT places.id, kind, MIN(merchants.id) FROM places LEFT JOIN merchants ON place_id = places.id
         WHERE places.festival_id = ? GROUP BY places.id",
    )
    .bind(festival)
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, kind, merchant)| Place {
            station: BasestationId(id),
            kind: PlaceKind::try_from(kind).unwrap_or_default(),
            merchant,
        })
        .collect())
}

async fn stock_merchants(db: &SqlitePool) -> sqlx::Result<()> {
    let empty: Vec<(u32, i32)> = sqlx::query_as(
        "SELECT merchants.id, kind FROM merchants JOIN places ON place_id = places.id
         WHERE merchants.id NOT IN (SELECT merchant_id FROM items)",
    )
    .fetch_all(db)
    .await?;
    for (merchant, kind) in empty {
        for (name, price_cents) in menu(PlaceKind::try_from(kind).unwrap_or_default()) {
            sqlx::query("INSERT INTO items (merchant_id, name, price_cents) VALUES (?, ?, ?)")
                .bind(merchant)
                .bind(name)
                .bind(price_cents)
                .execute(db)
                .await?;
        }
    }
    Ok(())
}

pub struct Venue {
    pub festival: FestivalId,
    pub places: SqlitePool,
}

impl Venue {
    async fn copy_places(&self, to: &SqlitePool) -> sqlx::Result<()> {
        let places: Vec<(u16, String, i32)> = sqlx::query_as("SELECT id, name, kind FROM places WHERE festival_id = ?")
            .bind(self.festival)
            .fetch_all(&self.places)
            .await?;
        let copied: Vec<u16> = sqlx::query_scalar("SELECT id FROM places").fetch_all(to).await?;
        let mut tx = to.begin().await?;
        sqlx::query("INSERT OR IGNORE INTO festivals (id, name) VALUES (?, 'Demo')")
            .bind(self.festival)
            .execute(&mut *tx)
            .await?;
        for deleted in copied.iter().filter(|copy| places.iter().all(|(id, ..)| id != *copy)) {
            for statement in
                ["UPDATE merchants SET place_id = NULL WHERE place_id = ?", "DELETE FROM places WHERE id = ?"]
            {
                sqlx::query(statement).bind(deleted).execute(&mut *tx).await?;
            }
        }
        for (id, name, kind) in places {
            sqlx::query(
                "INSERT INTO places (id, name, kind, festival_id) VALUES (?, ?, ?, ?)
                 ON CONFLICT (id) DO UPDATE SET name = excluded.name, kind = excluded.kind",
            )
            .bind(id)
            .bind(name)
            .bind(kind)
            .bind(self.festival)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await
    }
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

const STAYS_MIN: [(u32, u32); 4] = [(4, 30), (12, 35), (28, 25), (55, 10)];

const AT_PLACE_RSSI: RangeInclusive<i8> = -64..=-58;
const WALKING_UP_RSSI: i8 = -45;

#[derive(Clone, Copy)]
enum Happening {
    Walk,
    Pay,
    Receive,
    StationFlap,
}

const HAPPENINGS: [(Happening, u32); 4] =
    [(Happening::Walk, 55), (Happening::Pay, 28), (Happening::Receive, 6), (Happening::StationFlap, 2)];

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
    festival: FestivalId,
    live: Arc<Live>,
    history: SimulatedHistory,
    venue: Option<Venue>,
    rng: StdRng,
    places: Vec<Place>,
    wearers: Vec<Wearer>,
    messages: u32,
}

impl Demo {
    pub async fn seed(state: AppState, history: SimulatedHistory) -> sqlx::Result<Self> {
        seed_map(&state.db).await?;
        Self::fill(state, history, FIRST, None, StdRng::seed_from_u64(1), ACCOUNTS).await
    }

    pub async fn seed_at(venue: Venue, state: AppState, history: SimulatedHistory) -> sqlx::Result<Self> {
        venue.copy_places(&state.db).await?;
        let festival = venue.festival;
        let mut rng = StdRng::seed_from_u64(festival.0.into());
        let accounts = rng.random_range(ACCOUNTS_AT_A_VENUE);
        Self::fill(state, history, festival, Some(venue), rng, accounts).await
    }

    async fn fill(
        state: AppState,
        history: SimulatedHistory,
        festival: FestivalId,
        venue: Option<Venue>,
        mut rng: StdRng,
        accounts: u32,
    ) -> sqlx::Result<Self> {
        let places = load_places(&state.db, festival).await?;
        let accounts = if places.is_empty() { 0 } else { accounts };
        let mut wearers = seed_people(&state.db, &mut rng, festival, &places, accounts).await?;
        seed_crews(&state.db, &mut rng, festival, &places, &mut wearers).await?;
        seed_past(&state.db, &mut rng, &places, &wearers, &history).await?;
        for place in &places {
            state.station_connected(place.station, SIMULATED_PEER);
        }
        let live = state.live(festival);
        let mut demo = Self { state, festival, live, history, venue, rng, places, wearers, messages: 0 };
        demo.beacon();
        Ok(demo)
    }

    async fn reload_places(&mut self) -> sqlx::Result<()> {
        if let Some(venue) = &self.venue {
            venue.copy_places(&self.state.db).await?;
        }
        let places = load_places(&self.state.db, self.festival).await?;
        self.follow_edits(places);
        Ok(())
    }

    pub async fn run(mut self) {
        loop {
            if let Err(error) = self.reload_places().await {
                tracing::warn!(%error, "demo could not reload places");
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
            let Ok(next) = self.places.choose_weighted(&mut self.rng, Place::pull) else { return };
            if added.contains(&next.station) || !current.contains(&wearer.at) {
                wearer.at = next.station;
                self.live.bracelet_heard(wearer.bracelet, wearer.at, WALKING_UP_RSSI);
                self.history.arrive(wearer.bracelet, wearer.at, SystemTime::now());
            }
        }
    }

    fn beacon(&mut self) {
        for wearer in &self.wearers {
            if self.state.is_online(wearer.at) {
                let rssi = self.rng.random_range(AT_PLACE_RSSI);
                self.live.bracelet_heard(wearer.bracelet, wearer.at, rssi);
            }
        }
    }

    fn walk(&mut self, walker: Wearer, to: BasestationId) {
        let crew = walker.crew.filter(|_| self.rng.random_bool(0.6));
        for wearer in &mut self.wearers {
            if wearer.bracelet == walker.bracelet || (crew.is_some() && wearer.crew == crew) {
                wearer.at = to;
                self.live.bracelet_heard(wearer.bracelet, to, WALKING_UP_RSSI);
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
                if let Ok(next) = reachable.choose_weighted(&mut self.rng, Place::pull) {
                    self.walk(wearer, next.station);
                }
            }
            Happening::Pay => {
                let here = self.places.iter().find(|place| place.station == wearer.at);
                if let Some((merchant, menu)) = here.and_then(Place::shop) {
                    let sale = Sale::random(&mut self.rng, merchant, menu, wearer.bracelet, SystemTime::now());
                    let charge = sale.save(&self.state.db).await?;
                    self.live.publish(event::Kind::Charge(charge));
                }
            }
            Happening::Receive if heard => {
                self.messages += 1;
                let message_id = self.messages;
                self.live.publish(event::Kind::Delivered(Delivered { bracelet, message_id, place_id }));
            }
            Happening::StationFlap => match self.places.iter().find(|place| !self.state.is_online(place.station)) {
                Some(offline) => self.state.station_connected(offline.station, SIMULATED_PEER),
                None => self.state.station_disconnected(wearer.at, SIMULATED_PEER),
            },
            Happening::Receive => {}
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
    fn random(rng: &mut StdRng, merchant: u32, menu: &Menu, bracelet: BraceletId, at: SystemTime) -> Self {
        let amount_cents = (0..rng.random_range(1..=3)).map(|_| pick_evenly(rng, menu).1).sum();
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
    sqlx::query("INSERT INTO festival_maps (festival_id, image) VALUES (1, ?)").bind(MAP).execute(db).await?;
    for place in &PLACES {
        sqlx::query("INSERT INTO places (id, name, kind, x, y, festival_id) VALUES (?, ?, ?, ?, ?, 1)")
            .bind(place.station.0)
            .bind(place.name)
            .bind(i32::from(place.kind))
            .bind(place.x)
            .bind(place.y)
            .execute(db)
            .await?;
    }
    for (place, name) in MERCHANTS {
        sqlx::query("INSERT INTO merchants (festival_id, id, name, place_id) VALUES (?, ?, ?, ?)")
            .bind(FIRST)
            .bind(place)
            .bind(name)
            .bind(place)
            .execute(db)
            .await?;
    }
    Ok(())
}

const MINUTE: Duration = Duration::from_secs(60);
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
const EARLIER_DAYS: u32 = 2;

async fn seed_past(
    db: &SqlitePool,
    rng: &mut StdRng,
    places: &[Place],
    wearers: &[Wearer],
    history: &SimulatedHistory,
) -> sqlx::Result<()> {
    let now = SystemTime::now();
    let mut tx = db.begin().await?;
    for wearer in wearers {
        for days_ago in (1..=EARLIER_DAYS).rev() {
            if rng.random_bool(0.3) {
                continue;
            }
            let closing = now - DAY * days_ago;
            let time = closing - MINUTE * rng.random_range(240..600)..closing - MINUTE * rng.random_range(0..180);
            wander(&mut tx, rng, places, wearer.bracelet, history, time.clone()).await?;
            history.leave(wearer.bracelet, time.end);
        }
        let time = now - MINUTE * rng.random_range(90..540)..now - MINUTE;
        let last_arrival = wander(&mut tx, rng, places, wearer.bracelet, history, time).await?;
        history.arrive(wearer.bracelet, wearer.at, last_arrival.max(now - MINUTE * 45));
    }
    tx.commit().await
}

async fn wander(
    db: &mut SqliteConnection,
    rng: &mut StdRng,
    places: &[Place],
    bracelet: BraceletId,
    history: &SimulatedHistory,
    time: Range<SystemTime>,
) -> sqlx::Result<SystemTime> {
    let entrances: Vec<&Place> = places.iter().filter(|place| place.kind == PlaceKind::Entrance).collect();
    let mut at = time.start;
    let mut here = entrances.choose(rng).map_or_else(|| pick_place(rng, places), |entrance| entrance.station);
    loop {
        history.arrive(bracelet, here, at);
        let place = places.iter().find(|place| place.station == here);
        let lingering = if place.is_some_and(Place::is_passed_through) { 0 } else { pick(rng, &STAYS_MIN) };
        let stay = MINUTE * (lingering + rng.random_range(2..9));
        if at + stay >= time.end {
            return Ok(at);
        }
        if let Some((merchant, menu)) = place.and_then(Place::shop).filter(|_| rng.random_bool(0.7)) {
            let paid_at = at + stay.mul_f64(rng.random_range(0.1..0.9));
            Sale::random(rng, merchant, menu, bracelet, paid_at).save(&mut *db).await?;
        }
        at += stay;
        here = pick_place(rng, places);
    }
}

async fn seed_people(
    db: &SqlitePool,
    rng: &mut StdRng,
    festival: FestivalId,
    places: &[Place],
    accounts: u32,
) -> sqlx::Result<Vec<Wearer>> {
    let mut wearers = Vec::new();
    let mut tx = db.begin().await?;
    for account in 1..=accounts {
        sqlx::query("INSERT INTO attendees (id, festival_id, apple_id) VALUES (?, ?, ?)")
            .bind(account)
            .bind(festival)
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
            "INSERT INTO bracelets (festival_id, id, display_name, birth_year, gender, country, battery_pct)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(festival)
        .bind(bracelet.to_string())
        .bind(&name)
        .bind(birth_year)
        .bind(gender)
        .bind(country)
        .bind(rng.random_range(20..=100))
        .execute(&mut *tx)
        .await?;
        wearers.push(Wearer { bracelet, at: pick_place(rng, places), crew: None });
    }
    tx.commit().await?;
    Ok(wearers)
}

async fn seed_crews(
    db: &SqlitePool,
    rng: &mut StdRng,
    festival: FestivalId,
    places: &[Place],
    wearers: &mut [Wearer],
) -> sqlx::Result<()> {
    let names = CREW_LAST.iter().flat_map(|last| CREW_FIRST.iter().map(move |first| format!("{first} {last}")));
    let mut tx = db.begin().await?;
    let mut rest = wearers;
    for (id, name) in iter::zip(1.., names) {
        let Some((crew, others)) = mem::take(&mut rest).split_at_mut_checked(rng.random_range(2..=7)) else { break };
        rest = others;
        sqlx::query("INSERT INTO groups (id, festival_id, name) VALUES (?, ?, ?)")
            .bind(id)
            .bind(festival)
            .bind(name)
            .execute(&mut *tx)
            .await?;
        let meeting_point = pick_place(rng, places);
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

fn pick_place(rng: &mut StdRng, places: &[Place]) -> BasestationId {
    places.choose_weighted(rng, Place::pull).expect("demo crowds have places to go").station
}

fn pick_evenly<'a, T>(rng: &mut StdRng, options: &'a [T]) -> &'a T {
    options.choose(rng).expect("demo lists are not empty")
}

#[cfg(test)]
mod tests {
    use std::cmp::Reverse;

    use evd_proto::v1::bracelets_server::Bracelets;
    use evd_proto::v1::payments_server::Payments;
    use evd_proto::v1::{ListBraceletsRequest, ListChargesRequest};
    use tonic::Request;

    use super::*;
    use crate::analytics::Analytics;
    use crate::apple::Apple;
    use crate::config::{Config, Database};
    use crate::grpc::Api;

    async fn demo() -> (Demo, AppState) {
        let config = Config::from_env().unwrap();
        let db = Database::Demo.open().await.unwrap();
        let history = SimulatedHistory::new(FIRST);
        let state =
            AppState::new(db, Analytics::Simulated(history.clone()), config.auth, Apple::default(), Default::default());
        (Demo::seed(state.clone(), history).await.unwrap(), state)
    }

    #[tokio::test]
    async fn the_crowd_follows_places_as_they_are_added_and_deleted() {
        const MAIN_STAGE: BasestationId = BasestationId(1);
        const ADDED: BasestationId = BasestationId(42);
        let (mut demo, state) = demo().await;
        assert!(demo.wearers.iter().any(|wearer| wearer.at == MAIN_STAGE));

        sqlx::query("DELETE FROM places WHERE id = 1").execute(&state.db).await.unwrap();
        sqlx::query("INSERT INTO places (id, name, kind, festival_id) VALUES (42, 'Cinema', 0, 1)")
            .execute(&state.db)
            .await
            .unwrap();
        demo.follow_edits(load_places(&state.db, FIRST).await.unwrap());
        for _ in 0..300 {
            demo.step().await.unwrap();
        }

        assert!(demo.wearers.iter().all(|wearer| wearer.at != MAIN_STAGE));
        assert!(demo.wearers.iter().any(|wearer| wearer.at == ADDED));
    }

    #[tokio::test]
    async fn a_demo_event_has_its_own_crowd_and_leaves_the_rest_alone() {
        const LAKESIDE: FestivalId = FestivalId(2);
        const STAGE: BasestationId = BasestationId(7);
        const BAR: BasestationId = BasestationId(8);
        let config = Config::from_env().unwrap();
        let db = Database::Demo.open().await.unwrap();
        let history = SimulatedHistory::new(LAKESIDE);
        let real = AppState::new(
            db.clone(),
            Analytics::Simulated(SimulatedHistory::new(FIRST)),
            config.auth,
            Apple::default(),
            Default::default(),
        );
        sqlx::query("INSERT INTO festivals (id, name) VALUES (2, 'Lakeside')").execute(&db).await.unwrap();
        sqlx::query(
            "INSERT INTO places (id, name, kind, festival_id) VALUES (1, 'Real', 1, 1), (7, 'Raft', 1, 2), (8, 'Bar', 2, 2)",
        )
        .execute(&db)
        .await
        .unwrap();
        let state = real.demo(Database::Demo.open().await.unwrap(), history.clone());
        let venue = Venue { festival: LAKESIDE, places: db.clone() };
        let mut demo = Demo::seed_at(venue, state.clone(), history).await.unwrap();
        for _ in 0..300 {
            demo.step().await.unwrap();
        }

        assert!(demo.wearers.len() > 100);
        assert!(demo.wearers.iter().all(|wearer| [STAGE, BAR].contains(&wearer.at)));
        assert_eq!(state.live(LAKESIDE).locations().len(), demo.wearers.len());
        assert!(real.live(LAKESIDE).locations().is_empty());
        let list = ListBraceletsRequest { festival_id: LAKESIDE.0 };
        let listed = Bracelets::list(&Api(state.clone()), Request::new(list)).await.unwrap().into_inner();
        assert_eq!(listed.bracelets.len(), demo.wearers.len());
        assert!(!real.is_online(BasestationId(1)));
        for count in
            ["SELECT COUNT(*) FROM attendees", "SELECT COUNT(*) FROM bracelets", "SELECT COUNT(*) FROM merchants"]
        {
            assert_eq!(sqlx::query_scalar::<_, u32>(count).fetch_one(&db).await.unwrap(), 0);
        }

        sqlx::query("DELETE FROM places WHERE id = 8").execute(&db).await.unwrap();
        demo.reload_places().await.unwrap();
        assert!(demo.wearers.iter().all(|wearer| wearer.at == STAGE));
    }

    #[tokio::test]
    async fn simulated_events_only_mention_seeded_bracelets_and_places() {
        let (mut demo, state) = demo().await;
        let mut events = state.live(FIRST).events.subscribe();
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
                event::Kind::Charge(charge) => {
                    assert!(merchants.contains(&charge.merchant_id));
                    (charge.bracelet, None)
                }
                event::Kind::PlaceStatus(status) => (None, Some(status.place_id)),
                event::Kind::Positions(_)
                | event::Kind::Lost(_)
                | event::Kind::Occupancy(_)
                | event::Kind::Readings(_) => {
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
            let visits = state.analytics.visits(FIRST, wearer.bracelet).await.unwrap();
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
            let request = Request::new(ListChargesRequest { bracelet: bracelet.clone(), festival_id: FIRST.0 });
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
