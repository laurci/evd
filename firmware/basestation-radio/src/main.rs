#![no_std]
#![no_main]

use embassy_executor::Spawner;
use esp_backtrace as _;
use esp_hal::Async;
use esp_hal::clock::CpuClock;
use esp_hal::timer::timg::TimerGroup;
use esp_hal::uart::{Config as UartConfig, Uart, UartRx, UartTx};
use esp_radio::esp_now::{BROADCAST_ADDRESS, EspNowReceiver, EspNowSender, ReceivedData};
use evd_protocol::MAX_FRAME;
use evd_protocol::air::{BraceletFrame, StationFrame};
use evd_protocol::gateway::{StationDown, StationUp};
use log::{info, warn};
use postcard::accumulator::{CobsAccumulator, FeedResult};

extern crate alloc;

esp_bootloader_esp_idf::esp_app_desc!();

const LINK_BAUD: u32 = 921_600;

fn to_gateway(received: &ReceivedData) -> Option<StationUp> {
    let mut bytes = alloc::vec::Vec::from(received.data());
    let frame = postcard::from_bytes_cobs::<BraceletFrame>(&mut bytes).ok()?;
    let rssi = i8::try_from(received.info.rx_control.rssi).unwrap_or(i8::MIN);
    Some(match frame {
        BraceletFrame::Beacon {
            from,
            seq,
            battery_pct,
        } => StationUp::Sighting {
            bracelet: from,
            rssi,
            seq,
            battery_pct,
        },
        BraceletFrame::Ack { from, msg } => StationUp::Delivered {
            bracelet: from,
            msg,
        },
        BraceletFrame::Input { from, input } => StationUp::Input {
            bracelet: from,
            input,
        },
    })
}

#[embassy_executor::task]
async fn radio_to_link(mut receiver: EspNowReceiver, mut link: UartTx<'static, Async>) {
    let mut buf = [0u8; MAX_FRAME];
    loop {
        let received = receiver.receive_async().await;
        let Some(up) = to_gateway(&received) else {
            continue;
        };
        let Ok(bytes) = postcard::to_slice_cobs(&up, &mut buf) else {
            continue;
        };
        if let Err(err) = embedded_io_async::Write::write_all(&mut link, bytes).await {
            warn!("uart write failed: {err:?}");
        }
    }
}

async fn broadcast(sender: &mut EspNowSender, down: StationDown) {
    let StationDown::Deliver { to, msg, payload } = down;
    let mut buf = [0u8; MAX_FRAME];
    let Ok(bytes) = postcard::to_slice_cobs(&StationFrame::Deliver { to, msg, payload }, &mut buf)
    else {
        return;
    };
    if let Err(err) = sender.send_async(&BROADCAST_ADDRESS, bytes).await {
        warn!("esp-now send failed: {err:?}");
    }
}

async fn link_to_radio(mut link: UartRx<'static, Async>, mut sender: EspNowSender) -> ! {
    let mut acc = CobsAccumulator::<{ MAX_FRAME * 2 }>::new();
    let mut chunk = [0u8; 64];
    loop {
        let n = match link.read_async(&mut chunk).await {
            Ok(n) => n,
            Err(err) => {
                warn!("uart read failed: {err:?}");
                continue;
            }
        };
        let mut window = &chunk[..n];
        while !window.is_empty() {
            window = match acc.feed::<StationDown>(window) {
                FeedResult::Consumed => break,
                FeedResult::OverFull(rest) | FeedResult::DeserError(rest) => rest,
                FeedResult::Success { data, remaining } => {
                    broadcast(&mut sender, data).await;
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
    esp_alloc::heap_allocator!(#[esp_hal::ram(reclaimed)] size: 66320);

    let timg0 = TimerGroup::new(peripherals.TIMG0);
    esp_rtos::start(timg0.timer0, peripherals.FROM_CPU_INTR0);

    let (link_rx, link_tx) = Uart::new(
        peripherals.UART1,
        UartConfig::default().with_baudrate(LINK_BAUD),
    )
    .expect("uart config is valid")
    .with_tx(peripherals.GPIO21)
    .with_rx(peripherals.GPIO20)
    .into_async()
    .split();

    let wifi = esp_radio::wifi::WifiController::new(peripherals.WIFI, Default::default())
        .expect("wifi controller init");
    let (_manager, sender, receiver) = wifi.esp_now().split();
    info!("basestation radio up");

    spawner.spawn(radio_to_link(receiver, link_tx).expect("radio task spawns once"));
    link_to_radio(link_rx, sender).await
}
