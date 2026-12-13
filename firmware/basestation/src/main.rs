#![no_std]
#![no_main]

use core::cell::{Cell, RefCell};

use bt_hci::controller::ExternalController;
use bt_hci::param::{FilterDuplicates, LeAdvReportsIter};
use embassy_executor::Spawner;
use embassy_futures::join::{join, join4};
use embassy_futures::select::{Either, select};
use embassy_sync::blocking_mutex::raw::NoopRawMutex;
use embassy_sync::channel::Channel;
use embassy_time::{Duration, Instant, Timer};
use embedded_io_async::{Read, Write};
use esp_backtrace as _;
use esp_hal::Async;
use esp_hal::clock::CpuClock;
use esp_hal::timer::timg::TimerGroup;
use esp_hal::usb::usb_serial_jtag::{UsbSerialJtag, UsbSerialJtagRx, UsbSerialJtagTx};
use esp_radio::ble::controller::BleConnector;
use evd_protocol::Show;
use evd_protocol::advert::{self, BraceletAdvert, MAX_ADVERT, Outgoing, StationAdvert};
use evd_protocol::air::AirFrame;
use evd_protocol::gateway::{MAX_SEEN, MAX_STATION_FRAME, Seen, SeenList, StationDown, StationUp};
use evd_protocol::{BasestationId, BraceletId, MAX_FRAME, MessageId};
use postcard::accumulator::{CobsAccumulator, FeedResult};
use trouble_host::prelude::*;

esp_bootloader_esp_idf::esp_app_desc!();

const STATION_ID: &str = env!("EVD_STATION_ID");
const FIRMWARE: u16 = 8;
const REPORT_EVERY: Duration = Duration::from_secs(1);
const FORGET_AFTER: Duration = Duration::from_secs(5);
const SCAN_INTERVAL: Duration = Duration::from_millis(100);
const RSSI_SCALE: i32 = 16;
const NEW_SAMPLE_PERCENT: i32 = 50;
const OUTBOX_LEN: usize = 8;
const OUTBOX_TTL: Duration = Duration::from_secs(10);
const ADVERT_INTERVAL: Duration = Duration::from_millis(100);
const STAGE_EVERY: Duration = Duration::from_secs(1);
const CLOCK_EVERY: Duration = Duration::from_secs(5);
const ADVERTISE_EACH: Duration = Duration::from_millis(400);
const REFORWARD_AFTER: Duration = Duration::from_secs(3);

fn station_id() -> BasestationId {
    BasestationId(STATION_ID.parse().expect("EVD_STATION_ID is a u16"))
}

struct Heard {
    bracelet: BraceletId,
    scaled_rssi: i32,
    at: Instant,
    forwarded: Option<(u16, Instant)>,
    got: Option<MessageId>,
}

impl Heard {
    fn new(bracelet: BraceletId, rssi: i8, at: Instant) -> Self {
        Self { bracelet, scaled_rssi: i32::from(rssi) * RSSI_SCALE, at, forwarded: None, got: None }
    }

    fn update(&mut self, rssi: i8, at: Instant) {
        self.scaled_rssi += (i32::from(rssi) * RSSI_SCALE - self.scaled_rssi) * NEW_SAMPLE_PERCENT / 100;
        self.at = at;
    }

    fn rssi(&self) -> i8 {
        i8::try_from(self.scaled_rssi / RSSI_SCALE).unwrap_or(i8::MIN)
    }

    fn should_forward(&mut self, seq: u16, now: Instant) -> bool {
        let fresh = match self.forwarded {
            Some((last, at)) => last != seq || at + REFORWARD_AFTER <= now,
            None => true,
        };
        if fresh {
            self.forwarded = Some((seq, now));
        }
        fresh
    }
}

struct Pending {
    advert: StationAdvert,
    until: Instant,
}

struct Station {
    heard: RefCell<heapless::Vec<Heard, MAX_SEEN>>,
    outbox: RefCell<heapless::Deque<Pending, OUTBOX_LEN>>,
    stage: RefCell<Option<(Show, Instant)>>,
    stage_told: Cell<Instant>,
    clock: Cell<Option<(u32, Instant)>>,
    clock_told: Cell<Instant>,
    uplink: Channel<NoopRawMutex, StationUp, 16>,
}

impl Station {
    fn new() -> Self {
        Self {
            heard: RefCell::default(),
            outbox: RefCell::default(),
            stage: RefCell::new(None),
            stage_told: Cell::new(Instant::from_ticks(0)),
            clock: Cell::new(None),
            clock_told: Cell::new(Instant::from_ticks(0)),
            uplink: Channel::new(),
        }
    }

    fn report(&self, now: Instant) -> SeenList {
        let mut heard = self.heard.borrow_mut();
        heard.retain(|h| h.at + FORGET_AFTER > now);
        heard.iter().map(|h| Seen { bracelet: h.bracelet, rssi: h.rssi() }).collect()
    }

    fn enqueue(&self, down: StationDown, now: Instant) {
        let advert = match down {
            StationDown::Deliver { to, msg, payload } => StationAdvert::Deliver { to, msg, payload },
            StationDown::Receipt { to, seq } => StationAdvert::Receipt { to, seq },
            StationDown::Clock { unix } => {
                self.clock.set(Some((unix, now)));
                return;
            }
            StationDown::OnStage(show) => {
                *self.stage.borrow_mut() = show.map(|show| {
                    let until = now + Duration::from_secs(show.secs.into());
                    (show, until)
                });
                return;
            }
        };
        if advert::encode(&advert, &mut [0; MAX_ADVERT]).is_none() {
            return;
        }
        let mut outbox = self.outbox.borrow_mut();
        if outbox.is_full() {
            outbox.pop_front();
        }
        let _room_was_made = outbox.push_back(Pending { advert, until: now + OUTBOX_TTL });
    }

    fn on_stage(&self, now: Instant) -> Option<StationAdvert> {
        let stage = self.stage.borrow();
        let (show, until) = stage.as_ref().filter(|(_, until)| *until > now)?;
        let secs = u16::try_from((*until - now).as_secs()).unwrap_or(u16::MAX);
        Some(StationAdvert::OnStage(Show { secs, ..show.clone() }))
    }

    fn next_advert(&self, now: Instant) -> Option<StationAdvert> {
        if let Some((unix, at)) = self.clock.get()
            && self.clock_told.get() + CLOCK_EVERY <= now
        {
            self.clock_told.set(now);
            let since = u32::try_from((now - at).as_secs()).unwrap_or(u32::MAX);
            return Some(StationAdvert::Clock { unix: unix.saturating_add(since) });
        }
        let quiet = self.outbox.borrow().is_empty();
        if (quiet || self.stage_told.get() + STAGE_EVERY <= now)
            && let Some(stage) = self.on_stage(now)
        {
            self.stage_told.set(now);
            return Some(stage);
        }
        let mut outbox = self.outbox.borrow_mut();
        while let Some(pending) = outbox.pop_front() {
            if pending.until > now {
                let advert = pending.advert.clone();
                let _rotated_back = outbox.push_back(pending);
                return Some(advert);
            }
        }
        None
    }

    fn delivered(&self, msg: MessageId) {
        self.outbox
            .borrow_mut()
            .retain(|p| !matches!(p.advert, StationAdvert::Deliver { msg: pending, .. } if pending == msg));
    }
}

impl EventHandler for Station {
    fn on_adv_reports(&self, reports: LeAdvReportsIter) {
        let now = Instant::now();
        for report in reports.flatten() {
            let Ok(mut mac) = <[u8; 6]>::try_from(report.addr.raw()) else {
                continue;
            };
            // HCI carries BLE addresses least-significant byte first.
            mac.reverse();
            let Some(bracelet) = BraceletId::from_mac(mac) else {
                continue;
            };
            let mut heard = self.heard.borrow_mut();
            let known = match heard.iter().position(|h| h.bracelet == bracelet) {
                Some(index) => {
                    heard[index].update(report.rssi, now);
                    &mut heard[index]
                }
                None => {
                    if heard.push(Heard::new(bracelet, report.rssi, now)).is_err() {
                        continue;
                    }
                    let last = heard.len() - 1;
                    &mut heard[last]
                }
            };
            let Some(BraceletAdvert { event, got, .. }) = advert::decode(report.data) else {
                continue;
            };
            if let Some(Outgoing { seq, event }) = event
                && known.should_forward(seq, now)
            {
                let _full_uplink_retries_in_three_seconds =
                    self.uplink.try_send(StationUp::Event { bracelet, seq, event });
            }
            if let Some(msg) = got
                && known.got != Some(msg)
            {
                known.got = Some(msg);
                drop(heard);
                self.delivered(msg);
                let _full_uplink_drops_the_ack = self.uplink.try_send(StationUp::Delivered { bracelet, msg });
            }
        }
    }
}

async fn to_usb(usb: &mut UsbSerialJtagTx<'static, Async>, station: BasestationId, up: StationUp) {
    let mut buf = [0u8; MAX_STATION_FRAME];
    if let Ok(frame) = postcard::to_slice_cobs(&AirFrame::Backhaul { station, up }, &mut buf) {
        let _host_not_reading = usb.write_all(frame).await;
    }
}

async fn from_usb(mut usb: UsbSerialJtagRx<'static, Async>, station: &Station) {
    let mut acc = CobsAccumulator::<{ MAX_FRAME * 2 }>::new();
    let mut chunk = [0u8; 64];
    loop {
        let Ok(n) = usb.read(&mut chunk).await;
        let mut window = &chunk[..n];
        while !window.is_empty() {
            window = match acc.feed::<AirFrame>(window) {
                FeedResult::Consumed => break,
                FeedResult::OverFull(rest) | FeedResult::DeserError(rest) => rest,
                FeedResult::Success { data: AirFrame::Downhaul(down), remaining } => {
                    station.enqueue(down, Instant::now());
                    remaining
                }
                FeedResult::Success { remaining, .. } => remaining,
            };
        }
    }
}

#[esp_rtos::main]
async fn main(_spawner: Spawner) -> ! {
    let peripherals = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    esp_alloc::heap_allocator!(#[esp_hal::ram(reclaimed)] size: 66320);
    esp_alloc::heap_allocator!(size: 64 * 1024);

    let timg0 = TimerGroup::new(peripherals.TIMG0);
    esp_rtos::start(timg0.timer0, peripherals.FROM_CPU_INTR0);

    let (usb_rx, mut usb_tx) = UsbSerialJtag::new(peripherals.USB_DEVICE).into_async().split();
    let transport = BleConnector::new(peripherals.BT, Default::default()).expect("ble controller init");
    let controller = ExternalController::<_, 20>::new(transport);
    let mut resources: HostResources<_, DefaultPacketPool, 1, 1> = HostResources::new();
    let stack = trouble_host::new(controller, &mut resources).build();
    let mut runner = stack.runner();
    let mut scanner = Scanner::new(stack.central());
    let mut peripheral = stack.peripheral();
    let station = Station::new();
    let id = station_id();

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
            interval_min: ADVERT_INTERVAL,
            interval_max: ADVERT_INTERVAL,
            ..Default::default()
        };
        loop {
            let Some(next) = station.next_advert(Instant::now()) else {
                Timer::after(ADVERT_INTERVAL).await;
                continue;
            };
            let mut data = [0u8; MAX_ADVERT];
            let Some(len) = advert::encode(&next, &mut data) else {
                continue;
            };
            let started = peripheral
                .advertise(&params, Advertisement::NonconnectableNonscannableUndirected { adv_data: &data[..len] })
                .await;
            match started {
                Ok(_advertiser) => Timer::after(ADVERTISE_EACH).await,
                Err(_) => Timer::after(ADVERT_INTERVAL).await,
            }
        }
    };

    let uplink = async {
        to_usb(&mut usb_tx, id, StationUp::Hello { station: id, firmware: FIRMWARE }).await;
        let mut next_report = Instant::now() + REPORT_EVERY;
        loop {
            match select(station.uplink.receive(), Timer::at(next_report)).await {
                Either::First(up) => to_usb(&mut usb_tx, id, up).await,
                Either::Second(()) => {
                    to_usb(&mut usb_tx, id, StationUp::Report { seen: station.report(Instant::now()) }).await;
                    next_report = Instant::now() + REPORT_EVERY;
                }
            }
        }
    };

    let (stopped, _) =
        join(runner.run_with_handler(&station), join4(scanning, advertising, from_usb(usb_rx, &station), uplink)).await;
    panic!("ble host stopped: {stopped:?}");
}
