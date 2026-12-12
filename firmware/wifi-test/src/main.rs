#![no_std]
#![no_main]

use core::net::{Ipv4Addr, SocketAddrV4};

use embassy_executor::Spawner;
use embassy_net::tcp::TcpSocket;
use embassy_net::{Runner, Stack, StackResources};
use embassy_time::{Duration, Instant, Timer};
use embedded_io_async::Write;
use esp_backtrace as _;
use esp_hal::clock::CpuClock;
use esp_hal::rng::Rng;
use esp_hal::timer::timg::TimerGroup;
use esp_radio::wifi::scan::ScanConfig;
use esp_radio::wifi::sta::StationConfig;
use esp_radio::wifi::{AuthenticationMethodConfig, Config as WifiConfig, ControllerConfig, Interface, WifiController};
use log::{info, warn};
use static_cell::StaticCell;

extern crate alloc;

esp_bootloader_esp_idf::esp_app_desc!();

const SSID: &str = env!("EVD_WIFI_SSID");
const PASSWORD: &str = env!("EVD_WIFI_PASSWORD");
const HOST: &str = env!("EVD_TEST_HOST");
const PORT: u16 = 8000;
const PATH: &str = "/hello.txt";
const EVERY: Duration = Duration::from_secs(5);

#[embassy_executor::task]
async fn net(mut runner: Runner<'static, Interface>) -> ! {
    runner.run().await
}

#[embassy_executor::task]
async fn keep_wifi(mut wifi: WifiController<'static>) -> ! {
    loop {
        match wifi.scan_async(&ScanConfig::default().with_max(30)).await {
            Ok(found) => {
                info!("scan: {} networks", found.len());
                for ap in found {
                    info!("  {:?} ch={} rssi={} auth={:?}", ap.ssid, ap.channel, ap.signal_strength, ap.auth_method);
                }
            }
            Err(err) => warn!("scan failed: {err:?}"),
        }
        match wifi.connect_async().await {
            Ok(_) => {
                info!("wifi connected to {SSID:?}");
                if let Err(err) = wifi.wait_for_disconnect_async().await {
                    warn!("wifi disconnect wait failed: {err:?}");
                }
                warn!("wifi disconnected");
            }
            Err(err) => warn!("wifi connect failed: {err:?}"),
        }
        Timer::after(Duration::from_secs(2)).await;
    }
}

async fn fetch(stack: Stack<'static>, server: SocketAddrV4) -> Result<(), embassy_net::tcp::Error> {
    let mut rx_buf = [0u8; 1024];
    let mut tx_buf = [0u8; 256];
    let mut socket = TcpSocket::new(stack, &mut rx_buf, &mut tx_buf);
    socket.set_timeout(Some(Duration::from_secs(5)));

    let started = Instant::now();
    socket.connect(server).await.map_err(|err| {
        warn!("connect to {server} failed: {err:?}");
        embassy_net::tcp::Error::ConnectionReset
    })?;
    socket.write_all(b"GET ").await?;
    socket.write_all(PATH.as_bytes()).await?;
    socket.write_all(b" HTTP/1.0\r\nUser-Agent: evd-wifi-test\r\n\r\n").await?;

    let mut response = [0u8; 512];
    let mut len = 0;
    loop {
        let n = socket.read(&mut response[len..]).await?;
        if n == 0 || len + n == response.len() {
            len += n;
            break;
        }
        len += n;
    }
    let text = core::str::from_utf8(&response[..len]).unwrap_or("<non-utf8 response>");
    let status = text.lines().next().unwrap_or("");
    let body = text.split("\r\n\r\n").nth(1).unwrap_or("").trim();
    info!("GET http://{server}{PATH} -> {status:?} body={body:?} in {} ms", started.elapsed().as_millis());
    Ok(())
}

#[esp_rtos::main]
async fn main(spawner: Spawner) -> ! {
    esp_println::logger::init_logger_from_env();
    let peripherals = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    esp_alloc::heap_allocator!(#[esp_hal::ram(reclaimed)] size: 66320);

    let timg0 = TimerGroup::new(peripherals.TIMG0);
    esp_rtos::start(timg0.timer0, peripherals.FROM_CPU_INTR0);

    let server = SocketAddrV4::new(HOST.parse::<Ipv4Addr>().expect("EVD_TEST_HOST is an ipv4 address"), PORT);

    let station_config =
        StationConfig::default().with_ssid(SSID.try_into().expect("ssid fits 32 bytes")).with_authentication(
            AuthenticationMethodConfig::Wpa2Personal(PASSWORD.try_into().expect("password fits 64 bytes")),
        );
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

    info!("joining {SSID:?}, will fetch http://{server}{PATH}");
    stack.wait_config_up().await;
    if let Some(config) = stack.config_v4() {
        info!("dhcp: ip={} gateway={:?}", config.address, config.gateway);
    }

    loop {
        stack.wait_config_up().await;
        if let Err(err) = fetch(stack, server).await {
            warn!("fetch failed: {err:?}");
        }
        Timer::after(EVERY).await;
    }
}
