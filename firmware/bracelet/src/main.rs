#![no_std]
#![no_main]

use embassy_executor::Spawner;
use embassy_futures::select::{Either, select};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::channel::Channel;
use embassy_time::{Duration, Instant, Timer};
use esp_backtrace as _;
use esp_hal::clock::CpuClock;
use esp_hal::efuse::{self, MacAddress};
use esp_hal::rng::Rng;
use esp_hal::timer::timg::TimerGroup;
use esp_radio::esp_now::{BROADCAST_ADDRESS, EspNowReceiver, EspNowSender};
use evd_protocol::air::{BraceletFrame, StationFrame};
use evd_protocol::{BraceletId, MAX_FRAME, Target, beacon};
use log::{info, warn};

extern crate alloc;

esp_bootloader_esp_idf::esp_app_desc!();

static OUTBOX: Channel<CriticalSectionRawMutex, BraceletFrame, 4> = Channel::new();

fn bracelet_id() -> BraceletId {
    let [_, _, a, b, c, d] = efuse::base_mac_address()
        .as_bytes()
        .try_into()
        .unwrap_or([0; 6]);
    BraceletId::from_serial(u32::from_be_bytes([a, b, c, d]))
}

fn is_for(id: BraceletId, target: Target) -> bool {
    match target {
        Target::Bracelet(to) => to == id,
        Target::Broadcast => true,
        Target::Group(_) => false,
    }
}

#[embassy_executor::task]
async fn receive(id: BraceletId, mut receiver: EspNowReceiver) {
    loop {
        let received = receiver.receive_async().await;
        let Ok(StationFrame::Deliver { to, msg, payload }) =
            postcard::from_bytes_cobs::<StationFrame>(&mut alloc::vec::Vec::from(received.data()))
        else {
            continue;
        };
        if !is_for(id, to) {
            continue;
        }
        info!("delivery {msg:?}: {payload:?}");
        OUTBOX.send(BraceletFrame::Ack { from: id, msg }).await;
    }
}

async fn transmit(sender: &mut EspNowSender, frame: &BraceletFrame) {
    let mut buf = [0u8; MAX_FRAME];
    let Ok(bytes) = postcard::to_slice_cobs(frame, &mut buf) else {
        warn!("frame too large: {frame:?}");
        return;
    };
    if let Err(err) = sender.send_async(&BROADCAST_ADDRESS, bytes).await {
        warn!("esp-now send failed: {err:?}");
    }
}

#[esp_rtos::main]
async fn main(spawner: Spawner) -> ! {
    esp_println::logger::init_logger_from_env();
    let peripherals = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    esp_alloc::heap_allocator!(#[esp_hal::ram(reclaimed)] size: 66320);

    let timg0 = TimerGroup::new(peripherals.TIMG0);
    esp_rtos::start(timg0.timer0, peripherals.FROM_CPU_INTR0);

    let id = bracelet_id();
    efuse::override_mac_address(MacAddress::new_eui48(id.mac()))
        .expect("mac is overridden exactly once at boot");
    let interval = Duration::from_millis(beacon::interval_ms(id).into());
    info!("bracelet {id}, beacon every {interval}");

    let wifi = esp_radio::wifi::WifiController::new(peripherals.WIFI, Default::default())
        .expect("wifi controller init");
    let (_manager, mut sender, receiver) = wifi.esp_now().split();
    spawner.spawn(receive(id, receiver).expect("receive task spawns once"));

    let rng = Rng::new();
    let mut seq: u16 = 0;
    let mut next_beacon = Instant::now();
    loop {
        match select(Timer::at(next_beacon), OUTBOX.receive()).await {
            Either::First(()) => {
                transmit(
                    &mut sender,
                    &BraceletFrame::Beacon {
                        from: id,
                        seq,
                        battery_pct: 100,
                    },
                )
                .await;
                seq = seq.wrapping_add(1);
                let jitter =
                    Duration::from_millis((rng.random() % u32::from(beacon::MAX_JITTER_MS)).into());
                next_beacon += interval + jitter;
            }
            Either::Second(frame) => transmit(&mut sender, &frame).await,
        }
    }
}
