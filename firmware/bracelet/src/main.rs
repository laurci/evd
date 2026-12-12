#![no_std]
#![no_main]

extern crate alloc;

use core::cell::RefCell;
use core::fmt::Write as _;

use bt_hci::controller::ExternalController;
use bt_hci::param::{FilterDuplicates, LeAdvReportsIter};
use embassy_executor::Spawner;
use embassy_futures::join::{join, join4};
use embassy_futures::select::{Either, select};
use embassy_sync::blocking_mutex::raw::NoopRawMutex;
use embassy_sync::signal::Signal;
use embassy_time::{Delay, Duration, Instant, Timer};
use embedded_graphics::mono_font::MonoTextStyle;
use embedded_graphics::mono_font::ascii::{FONT_6X10, FONT_10X20};
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;
use embedded_graphics::text::{Alignment, Baseline, Text, TextStyleBuilder};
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
use evd_protocol::{BraceletId, MAX_WEARER_NAME, MessageId, Payload, Target};
use heapless::String;
use log::info;
use mipidsi::interface::SpiInterface;
use mipidsi::models::ST7789;
use mipidsi::options::{ColorInversion, Orientation, Rotation};
use qrcodegen_no_heap::{QrCode, QrCodeEcc, Version};
use trouble_host::prelude::*;

esp_bootloader_esp_idf::esp_app_desc!();

const ADVERTISE_EVERY: Duration = Duration::from_secs(1);
const SCAN_INTERVAL: Duration = Duration::from_millis(100);
const ASK_EVERY: Duration = Duration::from_secs(10);
const REMEMBERED_MESSAGES: usize = 16;
const HOLD_TO_SLEEP: Duration = Duration::from_secs(5);
const BUTTON_POLL: Duration = Duration::from_millis(20);
const DEBOUNCE_MS: u32 = 50;

const WIDTH: u16 = 172;
const HEIGHT: u16 = 320;
// The 172-px panel sits centred in the controller's 240-px GRAM.
const PANEL_OFFSET: u16 = 34;
const SPI_FREQ: Rate = Rate::from_mhz(80);
const QR_VERSION: Version = Version::new(3);
const QR_PIXELS: u32 = 5;
const QR_TOP: i32 = 40;
const MARGIN: i32 = 8;
const TITLE_COLUMNS: usize = 15;
const BODY_COLUMNS: usize = 26;
const QR_QUIET_MODULES: i32 = 2;

const CANVAS: Rgb565 = Rgb565::new(2, 3, 6);
const ACCENT: Rgb565 = Rgb565::new(31, 33, 7);
const MUTED: Rgb565 = Rgb565::new(21, 44, 24);

fn bracelet_id() -> BraceletId {
    let [_, _, a, b, c, d] = efuse::base_mac_address().as_bytes().try_into().unwrap_or([0; 6]);
    BraceletId::from_serial(u32::from_be_bytes([a, b, c, d]))
}

#[derive(Clone, PartialEq, Eq)]
struct Note {
    title: String<32>,
    body: String<96>,
}

#[derive(Clone, PartialEq, Eq)]
enum Screen {
    Unpaired,
    Paired { wearer: String<MAX_WEARER_NAME>, note: Option<Note> },
}

struct State {
    advert: BraceletAdvert,
    seen: heapless::Deque<MessageId, REMEMBERED_MESSAGES>,
    screen: Screen,
}

struct Bracelet {
    id: BraceletId,
    state: RefCell<State>,
    advert_changed: Signal<NoopRawMutex, ()>,
    screen_changed: Signal<NoopRawMutex, ()>,
}

impl Bracelet {
    fn new(id: BraceletId) -> Self {
        let state = State {
            advert: BraceletAdvert { id, event: None, got: None },
            seen: heapless::Deque::new(),
            screen: Screen::Unpaired,
        };
        Self { id, state: RefCell::new(state), advert_changed: Signal::new(), screen_changed: Signal::new() }
    }

    fn is_for(&self, target: Target) -> bool {
        match target {
            Target::Bracelet(to) => to == self.id,
            Target::Broadcast => true,
            Target::Group(_) => false,
        }
    }

    fn ask_who_am_i(&self, seq: u16) -> bool {
        let mut state = self.state.borrow_mut();
        if state.screen != Screen::Unpaired || state.advert.event.is_some() {
            return false;
        }
        state.advert.event = Some(Outgoing { seq, event: AppEvent::WhoAmI });
        self.advert_changed.signal(());
        true
    }

    fn show(&self, state: &mut State, payload: Payload) {
        let next = match (payload, &state.screen) {
            (Payload::Paired { wearer }, _) => Screen::Paired { wearer, note: None },
            (Payload::Notify { title, body }, Screen::Paired { wearer, .. }) => {
                Screen::Paired { wearer: wearer.clone(), note: Some(Note { title, body }) }
            }
            (Payload::Notify { .. } | Payload::Buzz(_) | Payload::JoinGroup(_) | Payload::LeaveGroup(_), _) => return,
        };
        state.screen = next;
        self.screen_changed.signal(());
    }
}

impl EventHandler for Bracelet {
    fn on_adv_reports(&self, reports: LeAdvReportsIter) {
        for report in reports.flatten() {
            let Some(station) = advert::decode::<StationAdvert>(report.data) else {
                continue;
            };
            let mut state = self.state.borrow_mut();
            match station {
                StationAdvert::Deliver { to, msg, payload } if self.is_for(to) => {
                    if state.seen.iter().any(|seen| *seen == msg) {
                        continue;
                    }
                    info!("message {} at {} dBm: {payload:?}", msg.0, report.rssi);
                    if state.seen.is_full() {
                        state.seen.pop_front();
                    }
                    let _room_was_made = state.seen.push_back(msg);
                    state.advert.got = Some(msg);
                    self.advert_changed.signal(());
                    self.show(&mut state, payload);
                }
                StationAdvert::Receipt { to, seq } if to == self.id => {
                    if state.advert.event.is_some_and(|pending| pending.seq == seq) {
                        state.advert.event = None;
                        self.advert_changed.signal(());
                    }
                }
                StationAdvert::Deliver { .. } | StationAdvert::Receipt { .. } => {}
            }
        }
    }
}

struct Buttons<'d> {
    left: Input<'d>,
    right: Input<'d>,
}

impl Buttons<'_> {
    fn any_held(&self) -> bool {
        self.left.is_low() || self.right.is_low()
    }

    async fn both_held_long(&self) {
        let mut both_since = None;
        loop {
            let now = Instant::now();
            both_since = match (self.left.is_low() && self.right.is_low(), both_since) {
                (true, None) => Some(now),
                (true, since) => since,
                (false, _) => None,
            };
            if both_since.is_some_and(|since| now - since >= HOLD_TO_SLEEP) {
                return;
            }
            Timer::after(BUTTON_POLL).await;
        }
    }

    fn wait_released(&self) {
        let delay = esp_hal::delay::Delay::new();
        while self.any_held() {
            delay.delay_millis(DEBOUNCE_MS);
        }
        delay.delay_millis(DEBOUNCE_MS);
    }

    fn sleep_until_right_pressed(mut self, backlight: &mut Output<'_>, mut low_power: LowPower<'_>) -> ! {
        self.wait_released();
        backlight.set_pad_hold(true);
        self.right
            .apply_wakeup_config(&WakeupConfig::default().with_low_power_path(true))
            .expect("GPIO5 can wake the C3 from deep sleep");
        self.right.listen(Event::LowLevel);
        low_power.sleep_deep(RtcSleepConfig::deep())
    }
}

fn wrapped(text: &str, columns: usize) -> impl Iterator<Item = &str> {
    let mut rest = text.trim();
    core::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let line = match rest.char_indices().nth(columns) {
            None => rest,
            Some((cut, _)) => match rest[..cut].rfind(' ') {
                Some(space) if space > 0 => &rest[..space],
                _ => &rest[..cut],
            },
        };
        rest = rest[line.len()..].trim_start();
        Some(line)
    })
}

fn draw<D: DrawTarget<Color = Rgb565>>(display: &mut D, id: BraceletId, screen: &Screen) -> Result<(), D::Error> {
    display.clear(CANVAS)?;
    let big = MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE);
    let small = MonoTextStyle::new(&FONT_6X10, MUTED);
    let centred = TextStyleBuilder::new().alignment(Alignment::Center).baseline(Baseline::Top).build();
    let middle = i32::from(WIDTH) / 2;
    match screen {
        Screen::Unpaired => {
            let mut text = String::<24>::new();
            let _fits = write!(text, "EVD:{id}");
            let mut temp = [0u8; QR_VERSION.buffer_len()];
            let mut out = [0u8; QR_VERSION.buffer_len()];
            if let Ok(qr) =
                QrCode::encode_text(&text, &mut temp, &mut out, QrCodeEcc::Medium, Version::MIN, QR_VERSION, None, true)
            {
                let pixels = i32::try_from(QR_PIXELS).unwrap_or(1);
                let side = (qr.size() + 2 * QR_QUIET_MODULES) * pixels;
                let origin = Point::new((i32::from(WIDTH) - side) / 2, QR_TOP);
                let square = u32::try_from(side).unwrap_or_default();
                display.fill_solid(&Rectangle::new(origin, Size::new(square, square)), Rgb565::WHITE)?;
                for y in 0..qr.size() {
                    for x in 0..qr.size() {
                        if qr.get_module(x, y) {
                            let at = origin + Point::new(x + QR_QUIET_MODULES, y + QR_QUIET_MODULES) * pixels;
                            display.fill_solid(&Rectangle::new(at, Size::new(QR_PIXELS, QR_PIXELS)), Rgb565::BLACK)?;
                        }
                    }
                }
                let below = QR_TOP + side + 20;
                Text::with_text_style("Scan to pair", Point::new(middle, below), big, centred).draw(display)?;
                let mut short = String::<12>::new();
                let [_, _, a, b, c, d] = id.mac();
                let _fits = write!(short, "{a:02X}{b:02X}{c:02X}{d:02X}");
                Text::with_text_style(&short, Point::new(middle, below + 30), small, centred).draw(display)?;
            }
        }
        Screen::Paired { wearer, note } => {
            let mut hello = String::<24>::new();
            let _fits = write!(hello, "Hi {wearer}");
            let accent = MonoTextStyle::new(&FONT_10X20, ACCENT);
            Text::with_baseline(&hello, Point::new(MARGIN, 24), accent, Baseline::Top).draw(display)?;
            if let Some(Note { title, body }) = note {
                let mut y = 72;
                for line in wrapped(title, TITLE_COLUMNS) {
                    Text::with_baseline(line, Point::new(MARGIN, y), big, Baseline::Top).draw(display)?;
                    y += 22;
                }
                y += 8;
                for line in wrapped(body, BODY_COLUMNS) {
                    Text::with_baseline(line, Point::new(MARGIN, y), small, Baseline::Top).draw(display)?;
                    y += 12;
                }
            }
        }
    }
    Ok(())
}

#[esp_rtos::main]
async fn main(_spawner: Spawner) -> ! {
    esp_println::logger::init_logger_from_env();
    let peripherals = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    esp_alloc::heap_allocator!(#[esp_hal::ram(reclaimed)] size: 66320);
    esp_alloc::heap_allocator!(size: 64 * 1024);

    let timg0 = TimerGroup::new(peripherals.TIMG0);
    esp_rtos::start(timg0.timer0, peripherals.FROM_CPU_INTR0);

    let spi = Spi::new(peripherals.SPI2, SpiConfig::default().with_frequency(SPI_FREQ).with_mode(Mode::_0))
        .expect("spi config is valid")
        .with_sck(peripherals.GPIO8)
        .with_mosi(peripherals.GPIO10);
    let cs = Output::new(peripherals.GPIO21, Level::High, OutputConfig::default());
    let dc = Output::new(peripherals.GPIO7, Level::High, OutputConfig::default());
    let rst = Output::new(peripherals.GPIO6, Level::High, OutputConfig::default());
    let mut backlight = Output::new(peripherals.GPIO4, Level::High, OutputConfig::default());
    backlight.set_pad_hold(false);
    let pulled_up = InputConfig::default().with_pull(Pull::Up);
    let buttons =
        Buttons { left: Input::new(peripherals.GPIO9, pulled_up), right: Input::new(peripherals.GPIO5, pulled_up) };
    let low_power = LowPower::new(peripherals.LPWR);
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
        let bracelet = Bracelet::new(id);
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
                let current = bracelet.state.borrow().advert;
                let len = advert::encode(&current, &mut data).expect("bracelet advert fits");
                let _advertiser = peripheral
                    .advertise(&params, Advertisement::NonconnectableNonscannableUndirected { adv_data: &data[..len] })
                    .await
                    .expect("advertising starts");
                bracelet.advert_changed.wait().await;
            }
        };

        let asking = async {
            let [a, b, ..] = Rng::new().random().to_le_bytes();
            let mut seq = u16::from_le_bytes([a, b]);
            loop {
                let next = seq.wrapping_add(1);
                if bracelet.ask_who_am_i(next) {
                    seq = next;
                }
                Timer::after(ASK_EVERY).await;
            }
        };

        let showing = async {
            loop {
                let screen = bracelet.state.borrow().screen.clone();
                if let Err(error) = draw(&mut display, id, &screen) {
                    log::warn!("draw failed: {error:?}");
                }
                bracelet.screen_changed.wait().await;
            }
        };

        let running = join(runner.run_with_handler(&bracelet), join4(scanning, advertising, asking, showing));
        match select(running, buttons.both_held_long()).await {
            Either::First((stopped, _)) => panic!("ble host stopped: {stopped:?}"),
            Either::Second(()) => {}
        }
    };

    info!("going to sleep, the right button wakes the bracelet");
    backlight.set_low();
    if let Err(error) = display.sleep(&mut Delay) {
        log::warn!("display sleep failed: {error:?}");
    }
    buttons.sleep_until_right_pressed(&mut backlight, low_power)
}
