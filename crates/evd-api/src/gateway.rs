use std::net::SocketAddr;

use evd_proto::v1::{Delivered, InputEvent, event};
use evd_protocol::gateway::{Seen, StationUp};
use evd_protocol::{BasestationId, Input};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

use crate::analytics::{DeviceEvent, DeviceEventKind, Sighting};
use crate::state::AppState;

pub async fn serve(listener: TcpListener, state: AppState) {
    loop {
        match listener.accept().await {
            Ok((stream, peer)) => {
                let state = state.clone();
                tokio::spawn(async move {
                    if let Err(error) = session(stream, peer, &state).await {
                        tracing::warn!(%peer, error = format!("{error:#}"), "basestation session ended");
                    }
                });
            }
            Err(error) => tracing::warn!(%error, "gateway accept failed"),
        }
    }
}

async fn session(stream: TcpStream, peer: SocketAddr, state: &AppState) -> anyhow::Result<()> {
    let mut reader = BufReader::new(stream);
    let mut frame = Vec::with_capacity(evd_protocol::MAX_FRAME);
    let mut station: Option<BasestationId> = None;

    let result = loop {
        frame.clear();
        match reader.read_until(0, &mut frame).await {
            Ok(0) => break Ok(()),
            Ok(_) => {}
            Err(error) => break Err(error.into()),
        }
        match postcard::from_bytes_cobs::<StationUp>(&mut frame) {
            Ok(message) => handle(message, peer, &mut station, state)?,
            Err(error) => tracing::debug!(%error, "dropping malformed gateway frame"),
        }
    };

    if let Some(station) = station {
        state.station_disconnected(station, peer);
    }
    result
}

fn handle(
    message: StationUp,
    peer: SocketAddr,
    station: &mut Option<BasestationId>,
    state: &AppState,
) -> anyhow::Result<()> {
    match (message, *station) {
        (StationUp::Hello { station: id, firmware }, _) => {
            tracing::info!(station = id.0, firmware, "basestation online");
            *station = Some(id);
            state.station_connected(id, peer);
        }
        (StationUp::Report { seen }, Some(station)) => {
            tracing::debug!(station = station.0, bracelets = seen.len(), "report");
            for Seen { bracelet, rssi } in seen {
                state.bracelet_heard(bracelet, station, rssi);
                state.analytics.sighting(Sighting { bracelet: bracelet.to_string(), place_id: station.0, rssi });
            }
        }
        (StationUp::Delivered { bracelet, msg }, Some(station)) => {
            state.analytics.device_event(DeviceEvent::new(bracelet, station, DeviceEventKind::Delivered(msg)));
            state.publish(event::Kind::Delivered(Delivered {
                bracelet: bracelet.to_string(),
                message_id: msg.0,
                place_id: station.0.into(),
            }));
        }
        (StationUp::Input { bracelet, input }, Some(station)) => {
            let (input, kind) = match input {
                Input::ButtonPress => (evd_proto::v1::Input::ButtonPress, DeviceEventKind::ButtonPress),
                Input::ButtonHold => (evd_proto::v1::Input::ButtonHold, DeviceEventKind::ButtonHold),
            };
            state.analytics.device_event(DeviceEvent::new(bracelet, station, kind));
            state.publish(event::Kind::Input(InputEvent {
                bracelet: bracelet.to_string(),
                input: input.into(),
                place_id: station.0.into(),
            }));
        }
        (_, None) => anyhow::bail!("basestation sent data before hello"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use evd_proto::v1::PlaceStatus;
    use sqlx::SqlitePool;
    use tokio::io::AsyncWriteExt;
    use tokio::task::JoinHandle;

    use super::*;
    use crate::analytics::Analytics;
    use crate::apple::Apple;
    use crate::config::Config;

    const STATION: BasestationId = BasestationId(1);

    async fn connect(listener: &TcpListener, state: &AppState) -> (TcpStream, JoinHandle<anyhow::Result<()>>) {
        let mut client = TcpStream::connect(listener.local_addr().unwrap()).await.unwrap();
        let (stream, peer) = listener.accept().await.unwrap();
        let mut events = state.events.subscribe();
        let state = state.clone();
        let session = tokio::spawn(async move { session(stream, peer, &state).await });
        let hello = postcard::to_stdvec_cobs(&StationUp::Hello { station: STATION, firmware: 1 }).unwrap();
        client.write_all(&hello).await.unwrap();
        let online = PlaceStatus { place_id: STATION.0.into(), online: true };
        assert_eq!(events.recv().await.unwrap().kind, Some(event::Kind::PlaceStatus(online)));
        (client, session)
    }

    #[tokio::test]
    async fn stale_connection_closing_keeps_a_reconnected_station_online() {
        let config = Config::from_env().unwrap();
        let db = SqlitePool::connect_lazy("sqlite::memory:").unwrap();
        let state = AppState::new(
            db,
            Analytics::spawn(&config.clickhouse),
            config.auth,
            Apple::new(Vec::new()),
            Default::default(),
        );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();

        let (stale, stale_session) = connect(&listener, &state).await;
        let (current, current_session) = connect(&listener, &state).await;
        let mut events = state.events.subscribe();

        drop(stale);
        stale_session.await.unwrap().unwrap();
        assert!(state.is_online(STATION));
        assert!(events.is_empty());

        drop(current);
        current_session.await.unwrap().unwrap();
        assert!(!state.is_online(STATION));
        let offline = PlaceStatus { place_id: STATION.0.into(), online: false };
        assert_eq!(events.recv().await.unwrap().kind, Some(event::Kind::PlaceStatus(offline)));
    }
}
