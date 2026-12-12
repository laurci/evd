use std::net::SocketAddr;

use evd_proto::v1::{Delivered, event};
use evd_protocol::advert::AppEvent;
use evd_protocol::gateway::{Seen, StationDown, StationUp};
use evd_protocol::{BasestationId, BraceletId, MAX_WEARER_NAME, Payload, Target};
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
                for reply in handle(message, peer, &mut station, state).await? {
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

async fn handle(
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
            let reply = respond(bracelet, station, event, state).await?;
            return Ok([Some(receipt), reply].into_iter().flatten().collect());
        }
        (_, None) => anyhow::bail!("basestation sent data before hello"),
    }
    Ok(Vec::new())
}

async fn respond(
    bracelet: BraceletId,
    station: BasestationId,
    event: AppEvent,
    state: &AppState,
) -> anyhow::Result<Option<StationDown>> {
    let payload = match event {
        AppEvent::FindFriend { .. } => {
            state.analytics.device_event(DeviceEvent::new(bracelet, station, DeviceEventKind::FindFriend));
            let title = String::try_from("friend nearby").unwrap_or_default();
            Payload::Notify { title, body: String::new() }
        }
        AppEvent::WhoAmI => {
            let wearer: Option<std::string::String> =
                sqlx::query_scalar("SELECT display_name FROM bracelets WHERE id = ? AND display_name != ''")
                    .bind(bracelet.to_string())
                    .fetch_optional(&state.db)
                    .await?;
            let Some(wearer) = wearer else {
                return Ok(None);
            };
            Payload::Paired { wearer: first_name(&wearer) }
        }
    };
    Ok(Some(StationDown::Deliver { to: Target::Bracelet(bracelet), msg: state.next_message_id(), payload }))
}

fn first_name(display_name: &str) -> String<MAX_WEARER_NAME> {
    let mut name = String::new();
    for c in display_name.split_whitespace().next().unwrap_or_default().chars() {
        if name.push(c).is_err() {
            break;
        }
    }
    name
}

#[cfg(test)]
mod tests {
    #[test]
    fn bracelets_greet_by_a_first_name_that_fits_an_advert() {
        assert_eq!(first_name("Ana Popescu").as_str(), "Ana");
        assert_eq!(first_name("Maximilianowski").as_str(), "Maximilianow");
        assert_eq!(first_name("Ștefăniță").as_str(), "Ștefăniț");
    }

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

    async fn send(state: &AppState, seq: u16, event: AppEvent) -> Vec<StationDown> {
        let peer = SocketAddr::from(([127, 0, 0, 1], 1));
        handle(StationUp::Event { bracelet: ANA, seq, event }, peer, &mut Some(STATION), state).await.unwrap()
    }

    #[tokio::test]
    async fn find_friend_is_answered_once_with_a_message_that_fits_an_advert() {
        let state = state();
        let event = AppEvent::FindFriend { friend: BraceletId::from_serial(2) };
        let receipt = StationDown::Receipt { to: ANA, seq: 7 };

        let replies = send(&state, 7, event).await;
        let [first, StationDown::Deliver { to, payload, .. }] = &replies[..] else { panic!("{replies:?}") };
        assert_eq!(first, &receipt);
        let after_a_million_messages = MessageId(FIRST_MESSAGE.end() + 1_000_000);
        let advert = StationAdvert::Deliver { to: *to, msg: after_a_million_messages, payload: payload.clone() };
        assert!(advert::encode(&advert, &mut [0; MAX_ADVERT]).is_some());

        assert_eq!(send(&state, 7, event).await, [receipt]);
    }

    #[tokio::test]
    async fn a_bracelet_learns_its_wearer_once_paired() {
        let config = Config::from_env().unwrap();
        let db = crate::config::Database::Demo.open().await.unwrap();
        let state = AppState::new(
            db,
            Analytics::spawn(&config.clickhouse),
            config.auth,
            Apple::new(Vec::new()),
            Default::default(),
        );

        assert_eq!(send(&state, 1, AppEvent::WhoAmI).await, [StationDown::Receipt { to: ANA, seq: 1 }]);

        sqlx::query("INSERT INTO bracelets (id, display_name) VALUES (?, 'Ana Popescu')")
            .bind(ANA.to_string())
            .execute(&state.db)
            .await
            .unwrap();
        let replies = send(&state, 2, AppEvent::WhoAmI).await;
        let [_, StationDown::Deliver { payload: Payload::Paired { wearer }, .. }] = &replies[..] else {
            panic!("{replies:?}")
        };
        assert_eq!(wearer.as_str(), "Ana");
    }
}
