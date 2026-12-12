#![no_std]
#![no_main]

use core::sync::atomic::{AtomicU32, Ordering};

use embassy_executor::Spawner;
use embassy_time::{Duration, Ticker};
use esp_backtrace as _;
use esp_hal::Async;
use esp_hal::clock::CpuClock;
use esp_hal::efuse;
use esp_hal::timer::timg::TimerGroup;
use esp_hal::uart::{Config as UartConfig, Uart, UartRx, UartTx};
use log::{info, warn};
use postcard::accumulator::{CobsAccumulator, FeedResult};
use serde::{Deserialize, Serialize};

esp_bootloader_esp_idf::esp_app_desc!();

const LINK_BAUD: u32 = 921_600;
const PING_EVERY: Duration = Duration::from_millis(500);
const REPORT_EVERY: Duration = Duration::from_secs(5);

#[derive(Serialize, Deserialize)]
struct Ping {
    from: [u8; 6],
    seq: u32,
}

static SENT: AtomicU32 = AtomicU32::new(0);
static RECEIVED: AtomicU32 = AtomicU32::new(0);
static GAPS: AtomicU32 = AtomicU32::new(0);
static GARBLED: AtomicU32 = AtomicU32::new(0);

fn bump(counter: &AtomicU32) {
    counter.store(counter.load(Ordering::Relaxed).wrapping_add(1), Ordering::Relaxed);
}

struct Mac([u8; 6]);

impl core::fmt::Display for Mac {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let [a, b, c, d, e, g] = self.0;
        write!(f, "{a:02x}:{b:02x}:{c:02x}:{d:02x}:{e:02x}:{g:02x}")
    }
}

#[embassy_executor::task]
async fn send_pings(mut link: UartTx<'static, Async>, me: [u8; 6]) {
    let mut ticker = Ticker::every(PING_EVERY);
    let mut buf = [0u8; 32];
    let mut seq = 0u32;
    loop {
        let Ok(frame) = postcard::to_slice_cobs(&Ping { from: me, seq }, &mut buf) else {
            continue;
        };
        seq = seq.wrapping_add(1);
        match embedded_io_async::Write::write_all(&mut link, frame).await {
            Ok(()) => {
                bump(&SENT);
            }
            Err(err) => warn!("tx failed: {err:?}"),
        }
        ticker.next().await;
    }
}

#[embassy_executor::task]
async fn report() {
    let mut ticker = Ticker::every(REPORT_EVERY);
    loop {
        ticker.next().await;
        info!(
            "link stats: sent={} received={} gaps={} garbled={}",
            SENT.load(Ordering::Relaxed),
            RECEIVED.load(Ordering::Relaxed),
            GAPS.load(Ordering::Relaxed),
            GARBLED.load(Ordering::Relaxed),
        );
    }
}

async fn receive_pings(mut link: UartRx<'static, Async>, me: [u8; 6]) -> ! {
    let mut acc = CobsAccumulator::<64>::new();
    let mut chunk = [0u8; 64];
    let mut last_seq: Option<u32> = None;
    loop {
        let n = match link.read_async(&mut chunk).await {
            Ok(n) => n,
            Err(err) => {
                warn!("rx failed: {err:?}");
                continue;
            }
        };
        let mut window = &chunk[..n];
        while !window.is_empty() {
            window = match acc.feed::<Ping>(window) {
                FeedResult::Consumed => break,
                FeedResult::OverFull(rest) | FeedResult::DeserError(rest) => {
                    bump(&GARBLED);
                    rest
                }
                FeedResult::Success { data, remaining } => {
                    if data.from == me {
                        warn!("received my own ping: tx is looped back to rx");
                    }
                    if let Some(prev) = last_seq
                        && data.seq != prev.wrapping_add(1)
                    {
                        bump(&GAPS);
                    }
                    if last_seq.is_none() {
                        info!("first ping from {} (seq {})", Mac(data.from), data.seq);
                    }
                    last_seq = Some(data.seq);
                    bump(&RECEIVED);
                    remaining
                }
            };
        }
    }
}

#[esp_rtos::main]
async fn main(spawner: Spawner) -> ! {
    esp_println::logger::init_logger_from_env();
    let peripherals = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));

    esp_alloc::heap_allocator!(size: 32 * 1024);

    let timg0 = TimerGroup::new(peripherals.TIMG0);
    esp_rtos::start(timg0.timer0, peripherals.FROM_CPU_INTR0);

    let me = efuse::base_mac_address().as_bytes().try_into().expect("base mac is eui-48");

    let uart = Uart::new(peripherals.UART1, UartConfig::default().with_baudrate(LINK_BAUD))
        .expect("uart config is valid");
    #[cfg(not(feature = "swap-pins"))]
    let (uart, pins) = (uart.with_tx(peripherals.GPIO4).with_rx(peripherals.GPIO5), "tx=GPIO4 rx=GPIO5");
    #[cfg(feature = "swap-pins")]
    let (uart, pins) = (uart.with_tx(peripherals.GPIO5).with_rx(peripherals.GPIO4), "tx=GPIO5 rx=GPIO4");
    let (link_rx, link_tx) = uart.into_async().split();

    info!("link test on {} ({pins}, {LINK_BAUD} baud)", Mac(me));

    spawner.spawn(send_pings(link_tx, me).expect("ping task spawns once"));
    spawner.spawn(report().expect("report task spawns once"));
    receive_pings(link_rx, me).await
}
