#![no_std]
#![no_main]

use bt_hci::controller::ExternalController;
use embassy_executor::Spawner;
use embassy_futures::join::join;
use embassy_time::{Duration, Timer};
use esp_backtrace as _;
use esp_hal::clock::CpuClock;
use esp_hal::efuse;
use esp_hal::timer::timg::TimerGroup;
use esp_radio::ble::controller::BleConnector;
use evd_protocol::BraceletId;
use log::info;
use trouble_host::prelude::*;

esp_bootloader_esp_idf::esp_app_desc!();

const ADVERTISE_EVERY: Duration = Duration::from_secs(1);

fn bracelet_id() -> BraceletId {
    let [_, _, a, b, c, d] = efuse::base_mac_address().as_bytes().try_into().unwrap_or([0; 6]);
    BraceletId::from_serial(u32::from_be_bytes([a, b, c, d]))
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
    let mut peripheral = stack.peripheral();

    let mut adv_data = [0u8; 31];
    let len = AdStructure::encode_slice(
        &[AdStructure::Flags(LE_GENERAL_DISCOVERABLE | BR_EDR_NOT_SUPPORTED), AdStructure::CompleteLocalName(b"evd")],
        &mut adv_data,
    )
    .expect("advertisement fits 31 bytes");
    let params =
        AdvertisementParameters { interval_min: ADVERTISE_EVERY, interval_max: ADVERTISE_EVERY, ..Default::default() };

    let advertising = async {
        let _advertiser = peripheral
            .advertise(&params, Advertisement::NonconnectableNonscannableUndirected { adv_data: &adv_data[..len] })
            .await
            .expect("advertising starts");
        loop {
            info!("advertising as {id}");
            Timer::after_secs(10).await;
        }
    };

    let (stopped, _) = join(runner.run(), advertising).await;
    panic!("ble host stopped: {stopped:?}");
}
