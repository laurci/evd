#![no_std]
#![no_main]

extern crate alloc;

mod blackjack;
mod buttons;
mod profile;
mod store;
mod ui;

use core::cell::{Cell, RefCell};

use bt_hci::controller::ExternalController;
use bt_hci::param::{FilterDuplicates, LeAdvReportsIter};
use embassy_executor::Spawner;
use embassy_futures::join::{join, join4};
use embassy_futures::select::{Either, select};
use embassy_sync::blocking_mutex::raw::NoopRawMutex;
use embassy_sync::channel::Channel;
use embassy_sync::signal::Signal;
use embassy_time::{Delay, Duration, Instant, Ticker, Timer};
use embedded_graphics::primitives::Rectangle;
use embedded_hal_bus::spi::ExclusiveDevice;
use esp_backtrace as _;
use esp_hal::clock::CpuClock;
use esp_hal::efuse;
use esp_hal::gpio::{Event, Input, InputConfig, Level, Output, OutputConfig, Pull, WakeupConfig};
use esp_hal::rng::Rng;
use esp_hal::rtc_cntl::sleep::{LowPower, RtcSleepConfig};
use esp_hal::spi::Mode;
use esp_hal::spi::master::{Config as SpiConfig, Spi};
use esp_hal::time::Rate;
use esp_hal::timer::timg::TimerGroup;
use esp_radio::ble::controller::BleConnector;
use evd_protocol::advert::{self, AppEvent, BraceletAdvert, MAX_ADVERT, Outgoing, StationAdvert};
use evd_protocol::sync::Clock;
use evd_protocol::{BraceletId, MAX_PART, MAX_PARTS, MessageId, Payload, Target};
use log::info;
use mipidsi::interface::SpiInterface;
use mipidsi::models::ST7789;
use mipidsi::options::{ColorInversion, Orientation, Rotation};
use trouble_host::prelude::*;

use crate::blackjack::{Card, Move, Score};
use crate::buttons::{Buttons, Press};
use crate::profile::{Incoming, Synced};
use crate::store::{Saved, Store};
use crate::ui::{Answer, BACKGROUND, BAND_ROWS, HEIGHT, Note, OnStage, Pairing, Side, Ui, Upcoming, View, WIDTH, Wall};

esp_bootloader_esp_idf::esp_app_desc!();

const ADVERTISE_EVERY: Duration = Duration::from_secs(1);
const SCAN_INTERVAL: Duration = Duration::from_millis(100);
const ASK_EVERY: Duration = Duration::from_secs(10);
const REMEMBERED_MESSAGES: usize = 16;
const CONNECTABLE_FLAGS: [u8; 3] = [2, 0x01, 0x06];
const SAVE_AFTER: Duration = Duration::from_secs(1);
const STAGE_SWITCH_DB: i16 = 6;
const FRAME: Duration = Duration::from_millis(16);
const SPIN_EVERY: Duration = Duration::from_millis(90);
const LIGHT_FOR: Duration = Duration::from_secs(30);
const DEBOUNCE_MS: u32 = 50;

// The 172-px panel sits centred in the controller's 240-px GRAM.
const PANEL_OFFSET: u16 = 34;
const SPI_FREQ: Rate = Rate::from_mhz(80);

#[gatt_server(connections_max = 1, mutex_type = NoopRawMutex, attribute_table_size = 16)]
struct Server {
    profile: ProfileService,
}

#[gatt_service(uuid = "65766400-0000-1000-8000-00805f9b34fb")]
struct ProfileService {
    #[characteristic(uuid = "65766403-0000-1000-8000-00805f9b34fb", write)]
    sync: heapless::Vec<u8, 244>,
}

fn bracelet_id() -> BraceletId {
    let [_, _, a, b, c, d] = efuse::base_mac_address().as_bytes().try_into().unwrap_or([0; 6]);
    BraceletId::from_serial(u32::from_be_bytes([a, b, c, d]))
}

enum UiEvent {
    Changed { wake: bool },
    Note(Note),
    Answer(Answer),
}

struct State {
    advert: BraceletAdvert,
    seen: heapless::Deque<MessageId, REMEMBERED_MESSAGES>,
}

struct Bracelet {
    id: BraceletId,
    state: RefCell<State>,
    seq: Cell<u16>,
    pairing: RefCell<Pairing>,
    profile: RefCell<Option<Synced>>,
    advert_changed: Signal<NoopRawMutex, ()>,
    events: Channel<NoopRawMutex, UiEvent, 8>,
    save: Signal<NoopRawMutex, ()>,
    scored: Signal<NoopRawMutex, Score>,
    syncing: Cell<Option<(usize, usize)>>,
    balance: Cell<Option<i32>>,
    stage: RefCell<Option<OnStage>>,
    wall: Cell<Option<Wall>>,
    parts: RefCell<heapless::Vec<Partial, 2>>,
}

impl Bracelet {
    fn new(id: BraceletId, saved: Saved) -> Self {
        let [a, b, ..] = Rng::new().random().to_le_bytes();
        Self {
            id,
            state: RefCell::new(State {
                advert: BraceletAdvert { id, event: None, got: None },
                seen: heapless::Deque::new(),
            }),
            seq: Cell::new(u16::from_le_bytes([a, b])),
            pairing: RefCell::new(saved.pairing),
            profile: RefCell::new(saved.profile),
            advert_changed: Signal::new(),
            events: Channel::new(),
            save: Signal::new(),
            scored: Signal::new(),
            syncing: Cell::new(None),
            balance: Cell::new(saved.balance),
            stage: RefCell::new(None),
            wall: Cell::new(None),
            parts: RefCell::new(heapless::Vec::new()),
        }
    }

    fn is_for(&self, target: Target) -> bool {
        match target {
            Target::Bracelet(to) => to == self.id,
            Target::Broadcast => true,
            Target::Group(_) => false,
        }
    }

    fn send(&self, event: AppEvent) {
        let seq = self.seq.get().wrapping_add(1);
        self.seq.set(seq);
        self.state.borrow_mut().advert.event = Some(Outgoing { seq, event });
        self.advert_changed.signal(());
    }

    fn is_waiting(&self) -> bool {
        self.state.borrow().advert.event.is_some()
    }

    fn changed(&self, wake: bool) {
        self.save.signal(());
        self.tell(UiEvent::Changed { wake });
    }

    fn tell(&self, event: UiEvent) {
        if self.events.try_send(event).is_err() {
            log::warn!("ui is behind, dropped an event");
        }
    }

    fn receive(&self, payload: Payload) {
        match payload {
            Payload::Paired { wearer } => {
                let paired = Pairing::Paired { wearer };
                if *self.pairing.borrow() != paired {
                    *self.pairing.borrow_mut() = paired;
                    self.changed(true);
                }
            }
            Payload::Unpaired => {
                if *self.pairing.borrow() != Pairing::Unpaired || self.profile.borrow().is_some() {
                    *self.pairing.borrow_mut() = Pairing::Unpaired;
                    *self.profile.borrow_mut() = None;
                    self.balance.set(None);
                    self.changed(true);
                }
            }
            Payload::Notify { title, body } => self.tell(UiEvent::Note(Note { title, body })),
            Payload::FriendAt { place } => self.tell(UiEvent::Answer(Answer::FriendAt(place))),
            Payload::FriendNotSeen => self.tell(UiEvent::Answer(Answer::FriendNotSeen)),
            Payload::Part { note, index, count, text } => {
                let mut parts = self.parts.borrow_mut();
                let at = match parts.iter().position(|partial| partial.note == note) {
                    Some(at) => at,
                    None => {
                        if parts.is_full() {
                            parts.remove(0);
                        }
                        let _room = parts.push(Partial::new(note, count));
                        parts.len() - 1
                    }
                };
                if let Some(whole) = parts[at].add(index, text) {
                    parts.remove(at);
                    self.tell(UiEvent::Note(whole));
                }
            }
            Payload::Balance { cents } => {
                self.balance.set(Some(cents));
                self.changed(true);
            }
            Payload::Buzz(_) | Payload::JoinGroup(_) | Payload::LeaveGroup(_) => {}
        }
    }
}

impl EventHandler for Bracelet {
    fn on_adv_reports(&self, reports: LeAdvReportsIter) {
        for report in reports.flatten() {
            let Some(station) = advert::decode::<StationAdvert>(report.data) else {
                continue;
            };
            match station {
                StationAdvert::Deliver { to, msg, payload } if self.is_for(to) => {
                    {
                        let mut state = self.state.borrow_mut();
                        if state.seen.iter().any(|seen| *seen == msg) {
                            if state.advert.got != Some(msg) {
                                state.advert.got = Some(msg);
                                self.advert_changed.signal(());
                            }
                            continue;
                        }
                        if state.seen.is_full() {
                            state.seen.pop_front();
                        }
                        let _room_was_made = state.seen.push_back(msg);
                        state.advert.got = Some(msg);
                    }
                    info!("message {} at {} dBm: {payload:?}", msg.0, report.rssi);
                    self.advert_changed.signal(());
                    self.receive(payload);
                }
                StationAdvert::Receipt { to, seq } if to == self.id => {
                    let mut state = self.state.borrow_mut();
                    if state.advert.event.is_some_and(|pending| pending.seq == seq) {
                        state.advert.event = None;
                        self.advert_changed.signal(());
                    }
                }
                StationAdvert::OnStage(show) => {
                    let Ok(station) = <[u8; 6]>::try_from(report.addr.raw()) else { continue };
                    let now = Instant::now();
                    let mut stage = self.stage.borrow_mut();
                    let nearer_elsewhere = stage.as_ref().is_some_and(|current| {
                        current.station != station
                            && current.is_fresh(now)
                            && i16::from(current.rssi) + STAGE_SWITCH_DB > i16::from(report.rssi)
                    });
                    if !nearer_elsewhere {
                        *stage = Some(OnStage::heard(show, station, report.rssi, now));
                    }
                }
                StationAdvert::Clock { unix } => {
                    let profile = self.profile.borrow();
                    if let Some(utc_offset_minutes) =
                        profile.as_ref().map(|synced| synced.profile().clock.utc_offset_minutes)
                    {
                        let clock = Clock { unix, utc_offset_minutes };
                        self.wall.set(Some(Wall::set(clock, Instant::now())));
                    }
                }
                StationAdvert::Deliver { .. } | StationAdvert::Receipt { .. } => {}
            }
        }
    }
}

struct Partial {
    note: u16,
    count: u8,
    texts: [heapless::String<MAX_PART>; MAX_PARTS],
    got: u32,
}

impl Partial {
    fn new(note: u16, count: u8) -> Self {
        Self { note, count, texts: core::array::from_fn(|_| heapless::String::new()), got: 0 }
    }

    fn add(&mut self, index: u8, text: heapless::String<MAX_PART>) -> Option<Note> {
        let slot = self.texts.get_mut(usize::from(index))?;
        *slot = text;
        self.got |= 1 << index;
        let all = 1u32.checked_shl(u32::from(self.count)).map_or(u32::MAX, |bit| bit - 1);
        (self.got & all == all).then(|| self.note())
    }

    fn note(&self) -> Note {
        let mut whole = heapless::String::<{ MAX_PART * MAX_PARTS }>::new();
        for text in self.texts.iter().take(usize::from(self.count)) {
            let _fits = whole.push_str(text);
        }
        let (title, body) = whole.split_once('\n').unwrap_or((&whole, ""));
        Note { title: truncated(title), body: truncated(body) }
    }
}

fn truncated<const N: usize>(text: &str) -> heapless::String<N> {
    let mut out = heapless::String::new();
    for c in text.chars() {
        if out.push(c).is_err() {
            break;
        }
    }
    out
}

async fn serve<P: PacketPool>(conn: &GattConnection<'_, '_, P>, server: &Server<'_>, bracelet: &Bracelet) {
    let mut incoming = Incoming::Idle;
    loop {
        match conn.next().await {
            GattConnectionEvent::Disconnected { reason } => {
                info!("phone disconnected: {reason:?}");
                bracelet.syncing.set(None);
                return;
            }
            GattConnectionEvent::Gatt { event } => {
                let mut synced = false;
                if let GattEvent::Write(write) = &event
                    && write.handle() == server.profile.sync.handle
                    && let Some(profile) = write.with_data(|_, data| {
                        let synced = incoming.feed(data);
                        bracelet.syncing.set(incoming.progress());
                        synced
                    })
                {
                    let first = bracelet.profile.borrow().is_none();
                    let (balance, clock) = {
                        let parsed = profile.profile();
                        (parsed.balance.map(|money| money.cents), parsed.clock)
                    };
                    if balance.is_some() {
                        bracelet.balance.set(balance);
                    }
                    bracelet.wall.set(Some(Wall::set(clock, Instant::now())));
                    *bracelet.pairing.borrow_mut() = Pairing::Paired { wearer: profile.wearer() };
                    *bracelet.profile.borrow_mut() = Some(profile);
                    bracelet.changed(first);
                    synced = true;
                }
                match event.accept() {
                    Ok(reply) => reply.send().await,
                    Err(error) => log::warn!("gatt reply failed: {error:?}"),
                }
                if synced {
                    conn.raw().disconnect();
                }
            }
            _ => {}
        }
    }
}

enum Light {
    Off,
    On { until: Instant },
}

#[esp_rtos::main]
async fn main(_spawner: Spawner) -> ! {
    esp_println::logger::init_logger_from_env();
    let peripherals = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    esp_alloc::heap_allocator!(#[esp_hal::ram(reclaimed)] size: 66320);
    esp_alloc::heap_allocator!(size: 160 * 1024);

    let timg0 = TimerGroup::new(peripherals.TIMG0);
    esp_rtos::start(timg0.timer0, peripherals.FROM_CPU_INTR0);

    let spi = Spi::new(peripherals.SPI2, SpiConfig::default().with_frequency(SPI_FREQ).with_mode(Mode::_0))
        .expect("spi config is valid")
        .with_sck(peripherals.GPIO8)
        .with_mosi(peripherals.GPIO10);
    let cs = Output::new(peripherals.GPIO21, Level::High, OutputConfig::default());
    let dc = Output::new(peripherals.GPIO7, Level::High, OutputConfig::default());
    let rst = Output::new(peripherals.GPIO6, Level::High, OutputConfig::default());
    let mut backlight = Output::new(peripherals.GPIO4, Level::Low, OutputConfig::default());
    backlight.set_pad_hold(false);
    backlight.set_low();
    let pulled_up = InputConfig::default().with_pull(Pull::Up);
    let mut buttons = Buttons::new(Input::new(peripherals.GPIO9, pulled_up), Input::new(peripherals.GPIO5, pulled_up));
    let low_power = LowPower::new(peripherals.LPWR);
    let mut store = Store::new(peripherals.FLASH);
    let saved = store.load();
    let score = store.score();
    info!(
        "restored {}, {}",
        if saved.pairing == Pairing::Unpaired { "unpaired" } else { "paired" },
        if saved.profile.is_some() { "with a profile" } else { "no profile" }
    );
    let spi = ExclusiveDevice::new(spi, cs, Delay).expect("cs pin is infallible");
    let spi_buffer = alloc::vec![0u8; 4096].leak();
    let mut display = mipidsi::Builder::new(ST7789, SpiInterface::new(spi, dc, spi_buffer))
        .display_size(WIDTH, HEIGHT)
        .display_offset(PANEL_OFFSET, 0)
        .orientation(Orientation::new().rotate(Rotation::Deg0))
        .invert_colors(ColorInversion::Inverted)
        .reset_pin(rst)
        .init(&mut Delay)
        .expect("display init");
    let band = alloc::vec![BACKGROUND; WIDTH as usize * BAND_ROWS as usize].leak();

    {
        let id = bracelet_id();
        let mut address = id.mac();
        // HCI carries BLE addresses least-significant byte first.
        address.reverse();
        let transport = BleConnector::new(peripherals.BT, Default::default()).expect("ble controller init");
        let controller = ExternalController::<_, 20>::new(transport);
        let mut resources: HostResources<_, DefaultPacketPool, 1, 1> = HostResources::new();
        let stack = trouble_host::new(controller, &mut resources).set_random_address(Address::random(address)).build();
        let mut runner = stack.runner();
        let mut scanner = Scanner::new(stack.central());
        let mut peripheral = stack.peripheral();
        let server = Server::new_with_config(GapConfig::Peripheral(PeripheralConfig {
            name: "evd",
            appearance: &appearance::UNKNOWN,
        }))
        .expect("gatt server fits its table");
        let bracelet = Bracelet::new(id, saved);
        let qr = ui::Qr::of(id);
        info!("bracelet {id} up");

        let scanning = async {
            let config = ScanConfig {
                active: false,
                interval: SCAN_INTERVAL,
                window: SCAN_INTERVAL,
                filter_duplicates: FilterDuplicates::Disabled,
                ..Default::default()
            };
            let _scanning = scanner.scan(&config).await.expect("ble scan starts");
            core::future::pending::<()>().await
        };

        let advertising = async {
            let params = AdvertisementParameters {
                interval_min: ADVERTISE_EVERY,
                interval_max: ADVERTISE_EVERY,
                ..Default::default()
            };
            loop {
                let mut encoded = [0u8; MAX_ADVERT];
                let current = bracelet.state.borrow().advert;
                let len = advert::encode(&current, &mut encoded).expect("bracelet advert fits");
                let mut data = [0u8; MAX_ADVERT];
                let (flags, rest) = data.split_at_mut(CONNECTABLE_FLAGS.len());
                flags.copy_from_slice(&CONNECTABLE_FLAGS);
                rest.get_mut(..len).expect("bracelet advert fits beside its flags").copy_from_slice(&encoded[..len]);
                let adv_data = &data[..CONNECTABLE_FLAGS.len() + len];
                let advert = Advertisement::ConnectableScannableUndirected { adv_data, scan_data: &[] };
                let advertiser = peripheral.advertise(&params, advert).await.expect("advertising starts");
                match select(advertiser.accept(), bracelet.advert_changed.wait()).await {
                    Either::First(Ok(conn)) => match conn.with_attribute_server(&server) {
                        Ok(conn) => {
                            info!("phone connected");
                            serve(&conn, &server, &bracelet).await;
                        }
                        Err(error) => log::warn!("gatt server failed: {error:?}"),
                    },
                    Either::First(Err(error)) => log::warn!("accepting a connection failed: {error:?}"),
                    Either::Second(()) => {}
                }
            }
        };

        let asking = async {
            let mut checked = false;
            loop {
                if (!checked || *bracelet.pairing.borrow() == Pairing::Unpaired) && !bracelet.is_waiting() {
                    checked = true;
                    bracelet.send(AppEvent::WhoAmI);
                }
                Timer::after(ASK_EVERY).await;
            }
        };

        let saving = async {
            loop {
                match select(bracelet.save.wait(), bracelet.scored.wait()).await {
                    Either::First(()) => {
                        Timer::after(SAVE_AFTER).await;
                        let pairing = bracelet.pairing.borrow();
                        store.save(&pairing, bracelet.profile.borrow().as_ref(), bracelet.balance.get());
                    }
                    Either::Second(score) => store.save_score(score),
                }
            }
        };

        let showing = async {
            let mut ui = Ui::new();
            ui.score = score;
            let mut draw_card = || Card::drawn(Rng::new().random());
            let mut light = Light::Off;
            let mut swallow = false;
            let mut dirty = true;
            let mut last_spin = Instant::now();
            let mut frames = Ticker::every(FRAME);
            let mut shown_percent = None;
            let mut shown_stage = None;
            let mut shown_upcoming = None;
            let mut shown_minute = None;
            if buttons.any_held() {
                light = Light::On { until: Instant::now() + LIGHT_FOR };
                swallow = true;
            }
            loop {
                let now = Instant::now();
                let mut wake = false;
                while let Ok(event) = bracelet.events.try_receive() {
                    dirty = true;
                    match event {
                        UiEvent::Changed { wake: wakes } => {
                            if *bracelet.pairing.borrow() == Pairing::Unpaired {
                                ui.go_home();
                                ui.score = Score::FRESH;
                            }
                            wake |= wakes;
                        }
                        UiEvent::Note(note) => {
                            ui.note = Some(note);
                            ui.screen = ui::Screen::Message;
                            wake = true;
                        }
                        UiEvent::Answer(answer) => wake |= ui.answer(answer),
                    }
                }
                dirty |= ui.give_up(now);
                let syncing = bracelet.syncing.get();
                wake |= syncing.is_some() && bracelet.profile.borrow().is_none() && matches!(light, Light::Off);

                let held = buttons.held();
                let press = buttons.poll(now);
                if press == Some(Press::Sleep) {
                    return;
                }
                let active = held.contains(&true) || press.is_some();
                match (&light, active || wake) {
                    (Light::Off, true) => {
                        if !wake {
                            ui.go_home();
                            swallow = active && press.is_none();
                        }
                        light = Light::On { until: now + LIGHT_FOR };
                        dirty = true;
                    }
                    (Light::On { .. }, true) => {
                        light = Light::On { until: now + LIGHT_FOR };
                        match (press, swallow) {
                            (Some(_), true) => swallow = false,
                            (Some(press), false) => {
                                let profile = bracelet.profile.borrow();
                                let parsed = profile.as_ref().map(Synced::profile);
                                let crew = parsed.as_ref().map(|profile| profile.crew.clone()).unwrap_or_default();
                                let shows =
                                    parsed.as_ref().map(|profile| profile.favourites.as_slice()).unwrap_or_default();
                                let first_show = bracelet
                                    .wall
                                    .get()
                                    .and_then(|wall| shows.iter().position(|show| show.ends_at > wall.now(now)))
                                    .unwrap_or(0);
                                let scored = match (press, ui.is_blackjack()) {
                                    (Press::Next, true) => ui.play(Move::Hit, &mut draw_card),
                                    (Press::Select, true) => ui.play(Move::Stand, &mut draw_card),
                                    (Press::Next, false) => {
                                        ui.press_next(crew.len(), shows.len());
                                        None
                                    }
                                    (Press::Select, false) => {
                                        if let Some(friend) = ui.press_select(&crew, first_show, now) {
                                            info!("looking for {}", friend.name);
                                            bracelet.send(AppEvent::FindFriend { friend: friend.attendee });
                                        }
                                        None
                                    }
                                    (Press::Back | Press::Sleep, _) => {
                                        ui.press_back();
                                        None
                                    }
                                };
                                if let Some(score) = scored {
                                    bracelet.scored.signal(score);
                                    bracelet.send(AppEvent::Blackjack { won: score.won, played: score.played });
                                }
                                dirty = true;
                            }
                            (None, _) => {}
                        }
                    }
                    (Light::On { until }, false) if now >= *until => {
                        backlight.set_low();
                        light = Light::Off;
                        ui.notches = [0.0; 2];
                    }
                    (_, false) => {}
                }

                if let Light::On { .. } = light {
                    let profile = bracelet.profile.borrow();
                    let parsed = profile.as_ref().map(Synced::profile);
                    let pairing = bracelet.pairing.borrow();
                    let waiting = *pairing != Pairing::Unpaired && parsed.is_none();
                    let mut areas = heapless::Vec::<Rectangle, 4>::new();
                    for (side, is_held) in [(Side::Left, held[0]), (Side::Right, held[1])] {
                        let slot = &mut ui.notches[side as usize];
                        let eased = ui::ease(*slot, is_held);
                        if (eased - *slot).abs() > 0.0 {
                            *slot = eased;
                            let _room = areas.push(ui::notch_area(side));
                        }
                    }
                    let percent = syncing.map(|(got, of)| got * 100 / of.max(1));
                    if waiting && percent != shown_percent {
                        shown_percent = percent;
                        let _room = areas.push(ui::progress_area());
                    }
                    if (ui.is_looking() || (waiting && syncing.is_none())) && now - last_spin >= SPIN_EVERY {
                        ui.spin = ui.spin.wrapping_add(1) % 8;
                        last_spin = now;
                        let _room = areas.push(ui::spinner_area());
                    }
                    let wall = bracelet.wall.get();
                    let wall_now = wall.map(|wall| wall.now(now));
                    if ui.is_home() {
                        let favourites =
                            parsed.as_ref().map(|profile| profile.favourites.as_slice()).unwrap_or_default();
                        let upcoming = wall_now.and_then(|wall_now| Upcoming::of(favourites, wall_now));
                        if upcoming != shown_upcoming {
                            if upcoming.is_none() || shown_upcoming.is_none() {
                                dirty = true;
                            } else {
                                let _room = areas.push(ui::next_area());
                            }
                            shown_upcoming = upcoming;
                        }
                    } else {
                        shown_upcoming = None;
                    }
                    let minute = wall_now.map(|wall_now| wall_now / 60);
                    if ui.is_lineup() && minute != shown_minute {
                        dirty = true;
                    }
                    shown_minute = minute;
                    let stage = bracelet.stage.borrow();
                    if ui.is_live() {
                        let fresh = stage.as_ref().filter(|stage| stage.is_fresh(now));
                        let showing = fresh.map(|stage| (stage.show.when, stage.show.artist.clone()));
                        let left = fresh.map(|stage| stage.secs_left(now));
                        match &shown_stage {
                            Some((was, _)) if *was != showing => dirty = true,
                            Some((_, was_left)) if *was_left != left => {
                                let _room = areas.push(ui::timer_area());
                            }
                            _ => {}
                        }
                        shown_stage = Some((showing, left));
                    } else {
                        shown_stage = None;
                    }
                    let view = View {
                        id,
                        qr: &qr,
                        pairing: &pairing,
                        profile: parsed.as_ref(),
                        syncing,
                        balance: bracelet.balance.get(),
                        stage: stage.as_ref(),
                        wall,
                        now,
                        ui: &ui,
                    };
                    let drawn = if dirty {
                        dirty = false;
                        ui::present(&mut display, band, ui::whole_screen(), &view)
                    } else {
                        areas.iter().try_for_each(|area| ui::present(&mut display, band, *area, &view))
                    };
                    if let Err(error) = drawn {
                        log::warn!("drawing failed: {error:?}");
                    }
                    if backlight.is_set_low() {
                        backlight.set_high();
                    }
                }
                frames.next().await;
            }
        };

        let running = join(runner.run_with_handler(&bracelet), join4(scanning, advertising, asking, saving));
        match select(running, showing).await {
            Either::First((stopped, _)) => panic!("ble host stopped: {stopped:?}"),
            Either::Second(()) => {}
        }
    }

    info!("going to sleep, the right button wakes the bracelet");
    backlight.set_low();
    if let Err(error) = display.sleep(&mut Delay) {
        log::warn!("display sleep failed: {error:?}");
    }
    sleep_until_right_pressed(buttons, &mut backlight, low_power)
}

fn sleep_until_right_pressed(buttons: Buttons<'_>, backlight: &mut Output<'_>, mut low_power: LowPower<'_>) -> ! {
    let delay = esp_hal::delay::Delay::new();
    while buttons.any_held() {
        delay.delay_millis(DEBOUNCE_MS);
    }
    delay.delay_millis(DEBOUNCE_MS);
    let Buttons { mut right, .. } = buttons;
    backlight.set_pad_hold(true);
    right
        .apply_wakeup_config(&WakeupConfig::default().with_low_power_path(true))
        .expect("GPIO5 can wake the C3 from deep sleep");
    right.listen(Event::LowLevel);
    low_power.sleep_deep(RtcSleepConfig::deep())
}
