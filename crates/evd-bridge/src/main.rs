use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Context;
use evd_protocol::BasestationId;
use evd_protocol::air::AirFrame;
use evd_protocol::gateway::{StationDown, StationUp};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio_serial::SerialPortBuilderExt;
use tracing_subscriber::EnvFilter;

const BRIDGE_FIRMWARE: u16 = 0;
const SILENCE_TIMEOUT: Duration = Duration::from_secs(15);
const DEFAULT_GATEWAY: &str = "127.0.0.1:7070";
const CLOCK_EVERY: Duration = Duration::from_secs(10);

#[expect(clippy::large_enum_variant, reason = "a full station report is inline so the protocol stays alloc-free")]
enum ToSession {
    Frame(StationUp),
    Heartbeat,
}

type Stations = HashMap<BasestationId, mpsc::Sender<ToSession>>;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "evd_bridge=info".into()))
        .init();

    let ports: Vec<String> = std::env::args().skip(1).collect();
    anyhow::ensure!(
        !ports.is_empty(),
        "usage: evd-bridge <serial-port>... (EVD_GATEWAY_ADDR, default {DEFAULT_GATEWAY})"
    );
    let gateway: SocketAddr =
        std::env::var("EVD_GATEWAY_ADDR").as_deref().unwrap_or(DEFAULT_GATEWAY).parse().context("EVD_GATEWAY_ADDR")?;

    let stations = Arc::new(Mutex::new(Stations::new()));
    let mut readers = tokio::task::JoinSet::new();
    for port in ports {
        let serial =
            tokio_serial::new(&port, 115_200).open_native_async().with_context(|| format!("opening {port}"))?;
        tracing::info!(%port, %gateway, "bridging serial port to api");
        readers.spawn(bridge_port(port, serial, gateway, Arc::clone(&stations)));
    }
    while let Some(ended) = readers.join_next().await {
        if let Ok(Err(error)) = ended {
            tracing::error!(error = format!("{error:#}"), "serial port stopped");
        }
    }
    anyhow::bail!("all serial ports stopped")
}

async fn bridge_port(
    port: String,
    serial: tokio_serial::SerialStream,
    gateway: SocketAddr,
    stations: Arc<Mutex<Stations>>,
) -> anyhow::Result<()> {
    let (serial_rx, mut serial_tx) = tokio::io::split(serial);
    let (downhaul_tx, mut downhaul_rx) = mpsc::channel::<StationDown>(64);
    let writer_port = port.clone();
    let clock = downhaul_tx.clone();
    tokio::spawn(async move {
        let mut ticks = tokio::time::interval(CLOCK_EVERY);
        loop {
            ticks.tick().await;
            let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
            if clock.send(StationDown::Clock { unix: u32::try_from(unix).unwrap_or(u32::MAX) }).await.is_err() {
                return;
            }
        }
    });
    tokio::spawn(async move {
        while let Some(down) = downhaul_rx.recv().await {
            let frame = match postcard::to_stdvec_cobs(&AirFrame::Downhaul(down)) {
                Ok(frame) => frame,
                Err(error) => {
                    tracing::warn!(%error, "downhaul frame does not encode");
                    continue;
                }
            };
            if let Err(error) = serial_tx.write_all(&frame).await {
                tracing::error!(port = %writer_port, %error, "writing to serial port failed");
                return;
            }
        }
    });

    let mut reader = BufReader::new(serial_rx);
    let mut frame = Vec::with_capacity(evd_protocol::MAX_FRAME);
    loop {
        frame.clear();
        if reader.read_until(0, &mut frame).await.with_context(|| format!("reading {port}"))? == 0 {
            anyhow::bail!("{port} disconnected");
        }
        let Ok(air) = postcard::from_bytes_cobs::<AirFrame>(&mut frame) else {
            tracing::trace!(%port, len = frame.len(), "skipping non-evd bytes");
            continue;
        };
        match air {
            AirFrame::Backhaul { station, up } => {
                let mut stations = stations.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                route(&mut stations, station, up, gateway, &downhaul_tx);
            }
            AirFrame::Bracelet(frame) => tracing::debug!(%port, ?frame, "overheard a bracelet"),
            AirFrame::Station(_) | AirFrame::Downhaul(_) => {}
        }
    }
}

fn route(
    stations: &mut Stations,
    station: BasestationId,
    up: StationUp,
    gateway: SocketAddr,
    downhaul: &mpsc::Sender<StationDown>,
) {
    let live = stations.get(&station).filter(|tx| !tx.is_closed()).cloned();
    if let (StationUp::Hello { .. }, Some(tx)) = (&up, &live) {
        tracing::debug!(station = station.0, "heartbeat");
        let _backlogged_session_is_alive_anyway = tx.try_send(ToSession::Heartbeat);
        return;
    }
    let tx = live.unwrap_or_else(|| {
        let (tx, rx) = mpsc::channel(256);
        tokio::spawn(session(station, gateway, rx, downhaul.clone()));
        stations.insert(station, tx.clone());
        if !matches!(up, StationUp::Hello { .. }) {
            let _fresh_channel_has_room =
                tx.try_send(ToSession::Frame(StationUp::Hello { station, firmware: BRIDGE_FIRMWARE }));
        }
        tx
    });
    match &up {
        StationUp::Report { seen } => tracing::debug!(station = station.0, ?seen, "report"),
        other => tracing::info!(station = station.0, frame = ?other, "uplink"),
    }
    if tx.try_send(ToSession::Frame(up)).is_err() {
        tracing::warn!(station = station.0, "session backlog full, dropping frame");
    }
}

async fn session(
    station: BasestationId,
    gateway: SocketAddr,
    mut frames: mpsc::Receiver<ToSession>,
    downhaul: mpsc::Sender<StationDown>,
) {
    tracing::info!(station = station.0, "basestation heard, opening api session");
    if let Err(error) = run_session(station, gateway, &mut frames, downhaul).await {
        tracing::warn!(station = station.0, error = format!("{error:#}"), "api session ended");
    }
}

async fn run_session(
    station: BasestationId,
    gateway: SocketAddr,
    frames: &mut mpsc::Receiver<ToSession>,
    downhaul: mpsc::Sender<StationDown>,
) -> anyhow::Result<()> {
    let stream = TcpStream::connect(gateway).await.context("connecting to api gateway")?;
    let (api_rx, mut api_tx) = stream.into_split();

    let downlink = tokio::spawn(async move {
        let mut reader = BufReader::new(api_rx);
        let mut frame = Vec::new();
        loop {
            frame.clear();
            match reader.read_until(0, &mut frame).await {
                Ok(0) | Err(_) => return,
                Ok(_) => {}
            }
            match postcard::from_bytes_cobs::<StationDown>(&mut frame) {
                Ok(down) => {
                    tracing::info!(station = station.0, frame = ?down, "downlink");
                    if downhaul.send(down).await.is_err() {
                        return;
                    }
                }
                Err(error) => tracing::warn!(station = station.0, %error, "malformed frame from api"),
            }
        }
    });

    let result = loop {
        match tokio::time::timeout(SILENCE_TIMEOUT, frames.recv()).await {
            Ok(Some(ToSession::Heartbeat)) => {}
            Ok(Some(ToSession::Frame(up))) => {
                if let Err(error) = api_tx.write_all(&postcard::to_stdvec_cobs(&up)?).await {
                    break Err(error.into());
                }
            }
            Ok(None) => break Ok(()),
            Err(_) => {
                tracing::info!(station = station.0, "basestation silent, closing api session");
                break Ok(());
            }
        }
    };
    downlink.abort();
    result
}
