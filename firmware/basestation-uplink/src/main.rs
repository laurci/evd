#![no_std]
#![no_main]

use core::net::{Ipv4Addr, SocketAddrV4};

use embassy_executor::Spawner;
use embassy_futures::select::{Either, select};
use embassy_net::tcp::TcpSocket;
use embassy_net::{Runner, Stack, StackResources};
use embassy_time::{Duration, Timer};
use embedded_io_async::Write;
use esp_backtrace as _;
use esp_hal::Async;
use esp_hal::clock::CpuClock;
use esp_hal::rng::Rng;
use esp_hal::timer::timg::TimerGroup;
use esp_hal::uart::{Config as UartConfig, Uart, UartRx, UartTx};
use esp_radio::wifi::sta::StationConfig;
use esp_radio::wifi::{
    AuthenticationMethodConfig, Config as WifiConfig, ControllerConfig, Interface, WifiController,
};
use evd_protocol::gateway::StationUp;
use evd_protocol::{BasestationId, MAX_FRAME};
use log::{info, warn};
use static_cell::StaticCell;

extern crate alloc;

esp_bootloader_esp_idf::esp_app_desc!();

const SSID: &str = env!("EVD_WIFI_SSID");
const PASSWORD: &str = env!("EVD_WIFI_PASSWORD");
const API_HOST: &str = env!("EVD_API_HOST");
const API_PORT: Option<&str> = option_env!("EVD_GATEWAY_PORT");
const STATION_ID: &str = env!("EVD_STATION_ID");
const FIRMWARE: u16 = 1;
const LINK_BAUD: u32 = 921_600;

fn gateway() -> SocketAddrV4 {
    let ip: Ipv4Addr = API_HOST.parse().expect("EVD_API_HOST is an ipv4 address");
    let port = API_PORT.map_or(7070, |p| p.parse().expect("EVD_GATEWAY_PORT is a port"));
    SocketAddrV4::new(ip, port)
}

fn station() -> BasestationId {
    BasestationId(STATION_ID.parse().expect("EVD_STATION_ID is a u16"))
}

#[embassy_executor::task]
async fn net(mut runner: Runner<'static, Interface>) -> ! {
    runner.run().await
}

#[embassy_executor::task]
async fn keep_wifi(mut wifi: WifiController<'static>) -> ! {
    loop {
        match wifi.connect_async().await {
            Ok(_) => {
                info!("wifi connected to {SSID}");
                if let Err(err) = wifi.wait_for_disconnect_async().await {
                    warn!("wifi disconnect wait failed: {err:?}");
                }
            }
            Err(err) => warn!("wifi connect failed: {err:?}"),
        }
        Timer::after(Duration::from_secs(2)).await;
    }
}

async fn session(
    stack: Stack<'static>,
    link_rx: &mut UartRx<'static, Async>,
    link_tx: &mut UartTx<'static, Async>,
) -> Result<(), embassy_net::tcp::Error> {
    let mut rx_buf = [0u8; 1024];
    let mut tx_buf = [0u8; 1024];
    let mut socket = TcpSocket::new(stack, &mut rx_buf, &mut tx_buf);
    socket
        .connect(gateway())
        .await
        .map_err(|_| embassy_net::tcp::Error::ConnectionReset)?;
    info!("gateway connected");

    let mut hello = [0u8; MAX_FRAME];
    let hello = postcard::to_slice_cobs(
        &StationUp::Hello {
            station: station(),
            firmware: FIRMWARE,
        },
        &mut hello,
    )
    .expect("hello fits a frame");
    socket.write_all(hello).await?;

    let (mut tcp_rx, mut tcp_tx) = socket.split();
    let uplink = async {
        let mut chunk = [0u8; 256];
        loop {
            let Ok(n) = link_rx.read_async(&mut chunk).await else {
                continue;
            };
            tcp_tx.write_all(&chunk[..n]).await?;
        }
    };
    let downlink = async {
        let mut chunk = [0u8; 256];
        loop {
            let n = tcp_rx.read(&mut chunk).await?;
            if n == 0 {
                return Err(embassy_net::tcp::Error::ConnectionReset);
            }
            if let Err(err) = link_tx.write_all(&chunk[..n]).await {
                warn!("uart write failed: {err:?}");
            }
        }
    };
    match select(uplink, downlink).await {
        Either::First(ended) | Either::Second(ended) => ended,
    }
}

#[esp_rtos::main]
async fn main(spawner: Spawner) -> ! {
    esp_println::logger::init_logger_from_env();
    let peripherals = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    esp_alloc::heap_allocator!(#[esp_hal::ram(reclaimed)] size: 66320);

    let timg0 = TimerGroup::new(peripherals.TIMG0);
    esp_rtos::start(timg0.timer0, peripherals.FROM_CPU_INTR0);

    let (mut link_rx, mut link_tx) = Uart::new(
        peripherals.UART1,
        UartConfig::default().with_baudrate(LINK_BAUD),
    )
    .expect("uart config is valid")
    .with_tx(peripherals.GPIO21)
    .with_rx(peripherals.GPIO20)
    .into_async()
    .split();

    let station_config = StationConfig::default()
        .with_ssid(SSID.try_into().expect("ssid fits 32 bytes"))
        .with_authentication(AuthenticationMethodConfig::Wpa2Personal(
            PASSWORD.try_into().expect("password fits 64 bytes"),
        ));
    let wifi = WifiController::new(
        peripherals.WIFI,
        ControllerConfig::default().with_initial_config(WifiConfig::Station(station_config)),
    )
    .expect("wifi controller init");

    let rng = Rng::new();
    let seed = (u64::from(rng.random()) << 32) | u64::from(rng.random());
    static RESOURCES: StaticCell<StackResources<3>> = StaticCell::new();
    let (stack, runner) = embassy_net::new(
        Interface::station(),
        embassy_net::Config::dhcpv4(Default::default()),
        RESOURCES.init(StackResources::new()),
        seed,
    );

    spawner.spawn(keep_wifi(wifi).expect("wifi task spawns once"));
    spawner.spawn(net(runner).expect("net task spawns once"));

    loop {
        stack.wait_config_up().await;
        if let Err(err) = session(stack, &mut link_rx, &mut link_tx).await {
            warn!("gateway session ended: {err:?}");
        }
        Timer::after(Duration::from_secs(2)).await;
    }
}
