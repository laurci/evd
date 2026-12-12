#![no_std]
#![no_main]

use core::cell::RefCell;

use bt_hci::controller::ExternalController;
use bt_hci::param::{FilterDuplicates, LeAdvReportsIter};
use embassy_executor::Spawner;
use embassy_futures::join::join;
use embassy_time::{Duration, Instant, Timer};
use embedded_io_async::Write;
use esp_backtrace as _;
use esp_hal::Async;
use esp_hal::clock::CpuClock;
use esp_hal::timer::timg::TimerGroup;
use esp_hal::usb::usb_serial_jtag::UsbSerialJtag;
use esp_radio::ble::controller::BleConnector;
use evd_protocol::air::AirFrame;
use evd_protocol::gateway::{MAX_SEEN, MAX_STATION_FRAME, Seen, SeenList, StationUp};
use evd_protocol::{BasestationId, BraceletId};
use trouble_host::prelude::*;

esp_bootloader_esp_idf::esp_app_desc!();

const STATION_ID: &str = env!("EVD_STATION_ID");
const FIRMWARE: u16 = 5;
const REPORT_EVERY: Duration = Duration::from_secs(1);
const FORGET_AFTER: Duration = Duration::from_secs(5);
const SCAN_INTERVAL: Duration = Duration::from_millis(100);
const RSSI_SCALE: i32 = 16;
const NEW_SAMPLE_PERCENT: i32 = 30;

fn station() -> BasestationId {
    BasestationId(STATION_ID.parse().expect("EVD_STATION_ID is a u16"))
}

struct Heard {
    bracelet: BraceletId,
    scaled_rssi: i32,
    at: Instant,
}

impl Heard {
    fn new(bracelet: BraceletId, rssi: i8, at: Instant) -> Self {
        Self { bracelet, scaled_rssi: i32::from(rssi) * RSSI_SCALE, at }
    }

    fn update(&mut self, rssi: i8, at: Instant) {
        self.scaled_rssi += (i32::from(rssi) * RSSI_SCALE - self.scaled_rssi) * NEW_SAMPLE_PERCENT / 100;
        self.at = at;
    }

    fn rssi(&self) -> i8 {
        i8::try_from(self.scaled_rssi / RSSI_SCALE).unwrap_or(i8::MIN)
    }
}

#[derive(Default)]
struct Tracker(RefCell<heapless::Vec<Heard, MAX_SEEN>>);

impl Tracker {
    fn report(&self, now: Instant) -> SeenList {
        let mut heard = self.0.borrow_mut();
        heard.retain(|h| h.at + FORGET_AFTER > now);
        heard.iter().map(|h| Seen { bracelet: h.bracelet, rssi: h.rssi() }).collect()
    }
}

impl EventHandler for Tracker {
    fn on_adv_reports(&self, reports: LeAdvReportsIter) {
        let at = Instant::now();
        let mut heard = self.0.borrow_mut();
        for report in reports.flatten() {
            let Ok(mut mac) = <[u8; 6]>::try_from(report.addr.raw()) else {
                continue;
            };
            // HCI carries BLE addresses least-significant byte first.
            mac.reverse();
            let Some(bracelet) = BraceletId::from_mac(mac) else {
                continue;
            };
            match heard.iter_mut().find(|h| h.bracelet == bracelet) {
                Some(known) => known.update(report.rssi, at),
                None => {
                    let _full_table_skips_newcomers = heard.push(Heard::new(bracelet, report.rssi, at));
                }
            }
        }
    }
}

async fn to_usb(usb: &mut UsbSerialJtag<'static, Async>, station: BasestationId, up: StationUp) {
    let mut buf = [0u8; MAX_STATION_FRAME];
    if let Ok(frame) = postcard::to_slice_cobs(&AirFrame::Backhaul { station, up }, &mut buf) {
        let _host_not_reading = usb.write_all(frame).await;
    }
}

#[esp_rtos::main]
async fn main(_spawner: Spawner) -> ! {
    let peripherals = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    esp_alloc::heap_allocator!(#[esp_hal::ram(reclaimed)] size: 66320);
    esp_alloc::heap_allocator!(size: 64 * 1024);

    let timg0 = TimerGroup::new(peripherals.TIMG0);
    esp_rtos::start(timg0.timer0, peripherals.FROM_CPU_INTR0);

    let mut usb = UsbSerialJtag::new(peripherals.USB_DEVICE).into_async();
    let transport = BleConnector::new(peripherals.BT, Default::default()).expect("ble controller init");
    let controller = ExternalController::<_, 20>::new(transport);
    let mut resources: HostResources<_, DefaultPacketPool, 1, 1> = HostResources::new();
    let stack = trouble_host::new(controller, &mut resources).build();
    let mut runner = stack.runner();
    let mut scanner = Scanner::new(stack.central());
    let tracker = Tracker::default();
    let station = station();

    let reporting = async {
        let config = ScanConfig {
            active: false,
            interval: SCAN_INTERVAL,
            window: SCAN_INTERVAL,
            filter_duplicates: FilterDuplicates::Disabled,
            ..Default::default()
        };
        let _scanning = scanner.scan(&config).await.expect("ble scan starts");
        to_usb(&mut usb, station, StationUp::Hello { station, firmware: FIRMWARE }).await;
        let mut next_report = Instant::now() + REPORT_EVERY;
        loop {
            Timer::at(next_report).await;
            to_usb(&mut usb, station, StationUp::Report { seen: tracker.report(Instant::now()) }).await;
            next_report += REPORT_EVERY;
        }
    };

    let (stopped, _) = join(runner.run_with_handler(&tracker), reporting).await;
    panic!("ble host stopped: {stopped:?}");
}
