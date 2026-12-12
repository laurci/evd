use std::net::SocketAddr;
use std::time::Instant;

use evd_proto::v1::{Delivered, event};
use evd_protocol::advert::AppEvent;
use evd_protocol::gateway::{Seen, StationDown, StationUp};
use evd_protocol::{BasestationId, BraceletId, MAX_WEARER_NAME, Payload, Target};
use heapless::String;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

use crate::analytics::{DeviceEvent, DeviceEventKind, Sighting};
use crate::reminders;
use crate::state::AppState;
use crate::terminal::wearer;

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
            let festival = state.festival_at(station).await?;
            for Seen { bracelet, rssi } in &seen {
                state.analytics.sighting(Sighting::new(*bracelet, station, festival, *rssi));
            }
            let Some(festival) = festival else { return Ok(Vec::new()) };
            let live = state.live(festival);
            for Seen { bracelet, rssi } in &seen {
                live.bracelet_heard(*bracelet, station, *rssi);
            }
            let near: Vec<BraceletId> =
                seen.iter().map(|seen| seen.bracelet).filter(|bracelet| live.is_at(*bracelet, station)).collect();
            return Ok(state.reminders.next_for(festival, &near, Instant::now()));
        }
        (StationUp::Delivered { bracelet, msg }, Some(station)) => {
            if !state.is_first_delivery(msg) {
                tracing::debug!(station = station.0, %bracelet, msg = msg.0, "repeated delivery");
                return Ok(Vec::new());
            }
            reminders::delivered(state, msg).await?;
            let festival = state.festival_at(station).await?;
            let kind = DeviceEventKind::Delivered(msg);
            state.analytics.device_event(DeviceEvent::new(bracelet, station, festival, kind));
            if let Some(festival) = festival {
                state.live(festival).publish(event::Kind::Delivered(Delivered {
                    bracelet: bracelet.to_string(),
                    message_id: msg.0,
                    place_id: station.0.into(),
                }));
            }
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
    let festival = state.festival_at(station).await?;
    let payload = match event {
        AppEvent::FindFriend { .. } => {
            state.analytics.device_event(DeviceEvent::new(bracelet, station, festival, DeviceEventKind::FindFriend));
            let title = String::try_from("friend nearby").unwrap_or_default();
            Payload::Notify { title, body: String::new() }
        }
        AppEvent::WhoAmI => {
            let Some(festival) = festival else { return Ok(None) };
            match wearer(&state.db, festival, &bracelet.to_string()).await? {
                Some(wearer) => Payload::Paired { wearer: first_name(&wearer) },
                None => return Ok(None),
            }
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
    use std::time::Duration;

    #[test]
    fn bracelets_greet_by_a_first_name_that_fits_an_advert() {
        assert_eq!(first_name("Ana Popescu").as_str(), "Ana");
        assert_eq!(first_name("Maximilianowski").as_str(), "Maximilianow");
        assert_eq!(first_name("Ștefăniță").as_str(), "Ștefăniț");
    }

    use evd_proto::v1::PlaceStatus;
    use evd_protocol::MessageId;
    use evd_protocol::advert::{self, MAX_ADVERT, StationAdvert};
    use tokio::io::AsyncWriteExt;
    use tokio::task::JoinHandle;

    use super::*;
    use crate::analytics::Analytics;
    use crate::apple::Apple;
    use crate::config::{Config, Database};
    use crate::festivals::FestivalId;
    use crate::state::FIRST_MESSAGE;

    const FESTIVAL: FestivalId = FestivalId(1);
    const STATION: BasestationId = BasestationId(1);
    const ANA: BraceletId = BraceletId::from_serial(1);

    async fn state() -> AppState {
        let config = Config::from_env().unwrap();
        let db = Database::Demo.open().await.unwrap();
        AppState::new(db, Analytics::spawn(&config.clickhouse), Apple::default(), Default::default())
    }

    async fn connect(listener: &TcpListener, state: &AppState) -> (TcpStream, JoinHandle<anyhow::Result<()>>) {
        let mut client = TcpStream::connect(listener.local_addr().unwrap()).await.unwrap();
        let (stream, peer) = listener.accept().await.unwrap();
        let mut events = state.live(FESTIVAL).events.subscribe();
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
        let state = state().await;
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();

        let (stale, stale_session) = connect(&listener, &state).await;
        let (current, current_session) = connect(&listener, &state).await;
        let mut events = state.live(FESTIVAL).events.subscribe();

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
        let state = state().await;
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

    async fn run(state: &AppState, statement: &'static str) {
        sqlx::query(statement).bind(ANA.to_string()).execute(&state.db).await.unwrap();
    }

    #[tokio::test]
    async fn a_bracelet_learns_its_wearer_once_paired_at_the_basestations_festival() {
        let state = state().await;
        run(&state, "INSERT INTO festivals (id, name) VALUES (2, 'Lakeside')").await;
        run(&state, "INSERT INTO places (id, name, kind, festival_id) VALUES (1, 'Stage', 1, 1)").await;
        run(&state, "INSERT INTO bracelets (festival_id, id, display_name) VALUES (2, ?, 'Vlad Marin')").await;
        assert_eq!(send(&state, 1, AppEvent::WhoAmI).await, [StationDown::Receipt { to: ANA, seq: 1 }]);

        run(&state, "INSERT INTO bracelets (festival_id, id, display_name) VALUES (1, ?, 'Ana Popescu')").await;
        let replies = send(&state, 2, AppEvent::WhoAmI).await;
        let [_, StationDown::Deliver { payload: Payload::Paired { wearer }, .. }] = &replies[..] else {
            panic!("{replies:?}")
        };
        assert_eq!(wearer.as_str(), "Ana");
    }

    #[tokio::test]
    async fn bracelets_are_only_located_at_the_festival_that_hears_them() {
        let state = state().await;
        let heard_at = |festival| state.live(FestivalId(festival)).locations().len();

        report(&state, STATION, -60).await;
        assert_eq!([heard_at(1), heard_at(2)], [0, 0]);

        run(&state, "INSERT INTO festivals (id, name) VALUES (2, 'Lakeside')").await;
        run(&state, "INSERT INTO places (id, name, kind, festival_id) VALUES (1, 'Raft', 1, 2)").await;
        report(&state, STATION, -60).await;
        assert_eq!([heard_at(1), heard_at(2)], [0, 1]);
    }

    async fn report(state: &AppState, station: BasestationId, rssi: i8) -> Vec<StationDown> {
        let seen = [Seen { bracelet: ANA, rssi }].into_iter().collect();
        let peer = SocketAddr::from(([127, 0, 0, 1], 1));
        handle(StationUp::Report { seen }, peer, &mut Some(station), state).await.unwrap()
    }

    #[tokio::test]
    async fn a_bracelet_is_reminded_once_by_the_nearest_basestation_of_its_event() {
        const BAR: BasestationId = BasestationId(2);
        const ELSEWHERE: BasestationId = BasestationId(3);
        let state = state().await;
        for statement in [
            "INSERT INTO festivals (id, name) VALUES (2, 'Lakeside')",
            "INSERT INTO places (id, name, kind, festival_id) VALUES (1, 'Stage', 1, 1), (2, 'Bar', 2, 1), (3, 'Raft', 1, 2)",
            "INSERT INTO attendees (id, festival_id, apple_id) VALUES (1, 1, 'ana')",
            "INSERT INTO bracelets (festival_id, id, display_name, attendee_id) VALUES (1, ?, 'Ana', 1)",
            "INSERT INTO performances (id, festival_id, artist, place_id, starts_at, ends_at)
             VALUES (1, 1, 'Subcarpați', 1, unixepoch() + 1795, unixepoch() + 7200),
                    (2, 1, 'Golan', 2, unixepoch() + 1900, unixepoch() + 7200),
                    (3, 1, 'Irina', 2, unixepoch() - 10, unixepoch() + 7200)",
            "INSERT INTO interests (attendee_id, performance_id, remind_minutes_before)
             VALUES (1, 1, 30), (1, 2, 30), (1, 3, 30)",
        ] {
            run(&state, statement).await;
        }
        assert_eq!(report(&state, STATION, -60).await, []);
        reminders::refresh(&state).await.unwrap();

        assert_eq!(report(&state, ELSEWHERE, -30).await, []);
        assert_eq!(report(&state, BAR, -70).await, []);
        let sent = report(&state, STATION, -60).await;
        let [StationDown::Deliver { to, msg, payload: Payload::Notify { title, body } }] = &sent[..] else {
            panic!("{sent:?}")
        };
        assert_eq!((*to, title.as_str(), body.as_str()), (Target::Bracelet(ANA), "Subcarpati", "30m"));
        assert_eq!(report(&state, STATION, -60).await, []);

        reminders::refresh(&state).await.unwrap();
        let later = Instant::now() + Duration::from_secs(10);
        let [StationDown::Deliver { msg: again, .. }] = &state.reminders.next_for(FESTIVAL, &[ANA], later)[..] else {
            panic!("an unconfirmed reminder is sent again")
        };
        assert_eq!(again, msg);

        let peer = SocketAddr::from(([127, 0, 0, 1], 1));
        let delivered = StationUp::Delivered { bracelet: ANA, msg: *msg };
        handle(delivered, peer, &mut Some(STATION), &state).await.unwrap();
        reminders::refresh(&state).await.unwrap();
        assert_eq!(state.reminders.next_for(FESTIVAL, &[ANA], later + Duration::from_secs(10)), []);
        let reminded: Vec<u32> =
            sqlx::query_scalar("SELECT performance_id FROM interests WHERE reminded_at IS NOT NULL")
                .fetch_all(&state.db)
                .await
                .unwrap();
        assert_eq!(reminded, [1]);
    }
}
