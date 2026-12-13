#![no_std]
#![no_main]

use core::cell::RefCell;

use bt_hci::controller::ExternalController;
use bt_hci::param::{FilterDuplicates, LeAdvReportsIter};
use embassy_executor::Spawner;
use embassy_futures::join::{join, join3};
use embassy_sync::blocking_mutex::raw::NoopRawMutex;
use embassy_sync::signal::Signal;
use embassy_time::{Duration, Timer};
use esp_backtrace as _;
use esp_hal::clock::CpuClock;
use esp_hal::efuse;
use esp_hal::rng::Rng;
use esp_hal::timer::timg::TimerGroup;
use esp_radio::ble::controller::BleConnector;
use evd_protocol::advert::{self, AppEvent, BraceletAdvert, MAX_ADVERT, Outgoing, StationAdvert};
use evd_protocol::{AttendeeId, BraceletId, MessageId, Target};
use log::info;
use trouble_host::prelude::*;

esp_bootloader_esp_idf::esp_app_desc!();

const ADVERTISE_EVERY: Duration = Duration::from_secs(1);
const SCAN_INTERVAL: Duration = Duration::from_millis(100);
const EVENT_EVERY: Duration = Duration::from_secs(20);
const FRIEND: AttendeeId = AttendeeId(1);
const REMEMBERED_MESSAGES: usize = 16;

fn bracelet_id() -> BraceletId {
    let [_, _, a, b, c, d] = efuse::base_mac_address().as_bytes().try_into().unwrap_or([0; 6]);
    BraceletId::from_serial(u32::from_be_bytes([a, b, c, d]))
}

struct Inbox {
    advert: BraceletAdvert,
    seen: heapless::Deque<MessageId, REMEMBERED_MESSAGES>,
    received: u32,
    repeats: u32,
}

struct Bracelet {
    id: BraceletId,
    inbox: RefCell<Inbox>,
    changed: Signal<NoopRawMutex, ()>,
}

impl Inbox {
    fn new(id: BraceletId) -> Self {
        Self {
            advert: BraceletAdvert { id, event: None, got: None },
            seen: heapless::Deque::new(),
            received: 0,
            repeats: 0,
        }
    }
}

impl Bracelet {
    fn is_for(&self, target: Target) -> bool {
        match target {
            Target::Bracelet(to) => to == self.id,
            Target::Broadcast => true,
            Target::Group(_) => false,
        }
    }

    fn advert(&self) -> BraceletAdvert {
        self.inbox.borrow().advert
    }

    fn send(&self, seq: u16, event: AppEvent) -> bool {
        let mut inbox = self.inbox.borrow_mut();
        if inbox.advert.event.is_some() {
            return false;
        }
        inbox.advert.event = Some(Outgoing { seq, event });
        drop(inbox);
        self.changed.signal(());
        true
    }
}

impl EventHandler for Bracelet {
    fn on_adv_reports(&self, reports: LeAdvReportsIter) {
        for report in reports.flatten() {
            let Some(station) = advert::decode::<StationAdvert>(report.data) else {
                continue;
            };
            let mut inbox = self.inbox.borrow_mut();
            match station {
                StationAdvert::Deliver { to, msg, payload } if self.is_for(to) => {
                    if inbox.seen.iter().any(|seen| *seen == msg) {
                        inbox.repeats += 1;
                        continue;
                    }
                    info!("received message {} at {} dBm: {payload:?}", msg.0, report.rssi);
                    if inbox.seen.is_full() {
                        inbox.seen.pop_front();
                    }
                    let _room_was_made = inbox.seen.push_back(msg);
                    inbox.received += 1;
                    inbox.advert.got = Some(msg);
                    self.changed.signal(());
                }
                StationAdvert::Receipt { to, seq } if to == self.id => {
                    if inbox.advert.event.is_some_and(|pending| pending.seq == seq) {
                        info!("event {seq} acknowledged by the server");
                        inbox.advert.event = None;
                        self.changed.signal(());
                    }
                }
                StationAdvert::Deliver { .. }
                | StationAdvert::Receipt { .. }
                | StationAdvert::OnStage(_)
                | StationAdvert::Clock { .. } => {}
            }
        }
    }
}

#[esp_rtos::main]
async fn main(_spawner: Spawner) -> ! {
    esp_println::logger::init_logger_from_env();
    let peripherals = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    esp_alloc::heap_allocator!(#[esp_hal::ram(reclaimed)] size: 66320);
    esp_alloc::heap_allocator!(size: 64 * 1024);

    let timg0 = TimerGroup::new(peripherals.TIMG0);
    esp_rtos::start(timg0.timer0, peripherals.FROM_CPU_INTR0);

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
    let bracelet = Bracelet { id, inbox: RefCell::new(Inbox::new(id)), changed: Signal::new() };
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
            let mut data = [0u8; MAX_ADVERT];
            let len = advert::encode(&bracelet.advert(), &mut data).expect("bracelet advert fits");
            let _advertiser = peripheral
                .advertise(&params, Advertisement::NonconnectableNonscannableUndirected { adv_data: &data[..len] })
                .await
                .expect("advertising starts");
            bracelet.changed.wait().await;
        }
    };

    let events = async {
        let [a, b, ..] = Rng::new().random().to_le_bytes();
        let mut seq = u16::from_le_bytes([a, b]);
        loop {
            Timer::after(EVENT_EVERY).await;
            let inbox = bracelet.inbox.borrow();
            info!("received {} messages, ignored {} repeats", inbox.received, inbox.repeats);
            drop(inbox);
            let next = seq.wrapping_add(1);
            if bracelet.send(next, AppEvent::FindFriend { friend: FRIEND }) {
                seq = next;
                info!("sending event {seq}: find friend {}", FRIEND.0);
            }
        }
    };

    let (stopped, _) = join(runner.run_with_handler(&bracelet), join3(scanning, advertising, events)).await;
    panic!("ble host stopped: {stopped:?}");
}
