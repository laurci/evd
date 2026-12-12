use std::net::SocketAddr;

use evd_proto::v1::{Delivered, event};
use evd_protocol::advert::AppEvent;
use evd_protocol::gateway::{Seen, StationDown, StationUp};
use evd_protocol::{BasestationId, BraceletId, Payload, Target};
use heapless::String;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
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
    let (read, mut write) = stream.into_split();
    let mut reader = BufReader::new(read);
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
            Ok(message) => {
                let mut replies = Vec::new();
                for reply in handle(message, peer, &mut station, state)? {
                    replies.extend(postcard::to_stdvec_cobs(&reply)?);
                }
                if let Err(error) = write.write_all(&replies).await {
                    break Err(error.into());
                }
            }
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
) -> anyhow::Result<Vec<StationDown>> {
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
            if !state.is_first_delivery(msg) {
                tracing::debug!(station = station.0, %bracelet, msg = msg.0, "repeated delivery");
                return Ok(Vec::new());
            }
            state.analytics.device_event(DeviceEvent::new(bracelet, station, DeviceEventKind::Delivered(msg)));
            state.publish(event::Kind::Delivered(Delivered {
                bracelet: bracelet.to_string(),
                message_id: msg.0,
                place_id: station.0.into(),
            }));
        }
        (StationUp::Event { bracelet, seq, event }, Some(station)) => {
            let receipt = StationDown::Receipt { to: bracelet, seq };
            if !state.is_new_event(bracelet, seq) {
                tracing::debug!(station = station.0, %bracelet, seq, "repeated event");
                return Ok(vec![receipt]);
            }
            tracing::info!(station = station.0, %bracelet, seq, ?event, "bracelet event");
            return Ok(vec![receipt, respond(bracelet, station, event, state)]);
        }
        (_, None) => anyhow::bail!("basestation sent data before hello"),
    }
    Ok(Vec::new())
}

fn respond(bracelet: BraceletId, station: BasestationId, event: AppEvent, state: &AppState) -> StationDown {
    match event {
        AppEvent::FindFriend { .. } => {
            state.analytics.device_event(DeviceEvent::new(bracelet, station, DeviceEventKind::FindFriend));
            let title = String::try_from("friend nearby").unwrap_or_default();
            StationDown::Deliver {
                to: Target::Bracelet(bracelet),
                msg: state.next_message_id(),
                payload: Payload::Notify { title, body: String::new() },
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use evd_proto::v1::PlaceStatus;
    use evd_protocol::MessageId;
    use evd_protocol::advert::{self, MAX_ADVERT, StationAdvert};
    use sqlx::SqlitePool;
    use tokio::io::AsyncWriteExt;
    use tokio::task::JoinHandle;

    use super::*;
    use crate::analytics::Analytics;
    use crate::apple::Apple;
    use crate::config::Config;
    use crate::state::FIRST_MESSAGE;

    const STATION: BasestationId = BasestationId(1);
    const ANA: BraceletId = BraceletId::from_serial(1);

    fn state() -> AppState {
        let config = Config::from_env().unwrap();
        let db = SqlitePool::connect_lazy("sqlite::memory:").unwrap();
        AppState::new(db, Analytics::spawn(&config.clickhouse), config.auth, Apple::new(Vec::new()), Default::default())
    }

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
        let state = state();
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

    #[tokio::test]
    async fn find_friend_is_answered_once_with_a_message_that_fits_an_advert() {
        let state = state();
        let peer = SocketAddr::from(([127, 0, 0, 1], 1));
        let send = || {
            let event = AppEvent::FindFriend { friend: BraceletId::from_serial(2) };
            handle(StationUp::Event { bracelet: ANA, seq: 7, event }, peer, &mut Some(STATION), &state).unwrap()
        };
        let receipt = StationDown::Receipt { to: ANA, seq: 7 };

        let replies = send();
        let [first, StationDown::Deliver { to, payload, .. }] = &replies[..] else { panic!("{replies:?}") };
        assert_eq!(first, &receipt);
        let after_a_million_messages = MessageId(FIRST_MESSAGE.end() + 1_000_000);
        let advert = StationAdvert::Deliver { to: *to, msg: after_a_million_messages, payload: payload.clone() };
        assert!(advert::encode(&advert, &mut [0; MAX_ADVERT]).is_some());

        assert_eq!(send(), [receipt]);
    }
}
