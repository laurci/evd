use std::net::SocketAddr;
use std::time::Instant;

use evd_proto::v1::{Delivered, event};
use evd_protocol::advert::AppEvent;
use evd_protocol::gateway::{Seen, StationDown, StationUp};
use evd_protocol::{BasestationId, BraceletId, MAX_PLACE_NAME, Payload, Show, Target, When};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

use crate::analytics::{DeviceEvent, DeviceEventKind, Score, Sighting};
use crate::attendees::AttendeeId;
use crate::festivals::FestivalId;
use crate::state::AppState;
use crate::terminal::wearer;
use crate::{groups, outbox, reminders};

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
            let now = Instant::now();
            let mut replies = state.outbox.next_for(festival, &near, now);
            replies.extend(state.reminders.next_for(festival, &near, now));
            replies.push(StationDown::OnStage(on_stage(state, festival, station).await?));
            return Ok(replies);
        }
        (StationUp::Delivered { bracelet, msg }, Some(station)) => {
            if !state.is_first_delivery(msg) {
                tracing::debug!(station = station.0, %bracelet, msg = msg.0, "repeated delivery");
                return Ok(Vec::new());
            }
            reminders::delivered(state, msg).await?;
            state.outbox.confirmed(msg);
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
        AppEvent::FindFriend { friend } => {
            state.analytics.device_event(DeviceEvent::new(bracelet, station, festival, DeviceEventKind::FindFriend));
            match festival {
                Some(festival) => friend_at(state, festival, bracelet, friend.into()).await?,
                None => Payload::FriendNotSeen,
            }
        }
        AppEvent::Blackjack { won, played } => {
            let Some(festival) = festival else { return Ok(None) };
            state.analytics.score(festival, bracelet, station, Score { won, played });
            return Ok(None);
        }
        AppEvent::WhoAmI => {
            let Some(festival) = festival else { return Ok(None) };
            match wearer(&state.db, festival, &bracelet.to_string()).await? {
                Some(wearer) => outbox::paired(&wearer),
                None => Payload::Unpaired,
            }
        }
    };
    Ok(Some(StationDown::Deliver { to: Target::Bracelet(bracelet), msg: state.next_message_id(), payload }))
}

async fn friend_at(
    state: &AppState,
    festival: FestivalId,
    bracelet: BraceletId,
    friend: AttendeeId,
) -> anyhow::Result<Payload> {
    let asker: Option<AttendeeId> = sqlx::query_scalar(
        "SELECT attendee_id FROM bracelets WHERE festival_id = ? AND id = ? AND attendee_id IS NOT NULL",
    )
    .bind(festival)
    .bind(bracelet.to_string())
    .fetch_optional(&state.db)
    .await?;
    let Some(asker) = asker else { return Ok(Payload::FriendNotSeen) };
    let mut whereabouts = groups::whereabouts(state, asker).await?;
    Ok(whereabouts
        .remove(&friend)
        .map_or(Payload::FriendNotSeen, |seen| Payload::FriendAt { place: place_name(&seen.place) }))
}

async fn on_stage(state: &AppState, festival: FestivalId, station: BasestationId) -> sqlx::Result<Option<Show>> {
    let show: Option<(String, i64, i64, i64)> = sqlx::query_as(
        "SELECT artist, starts_at, ends_at, unixepoch() FROM performances
         WHERE festival_id = ? AND place_id = ? AND ends_at > unixepoch()
         ORDER BY starts_at LIMIT 1",
    )
    .bind(festival)
    .bind(station.0)
    .fetch_optional(&state.db)
    .await?;
    Ok(show.map(|(artist, starts_at, ends_at, now)| {
        let (when, at) = if starts_at <= now { (When::Playing, ends_at) } else { (When::Next, starts_at) };
        Show { when, artist: short(&artist), secs: u16::try_from(at - now).unwrap_or(u16::MAX) }
    }))
}

fn place_name(place: &str) -> heapless::String<MAX_PLACE_NAME> {
    short(place)
}

fn short<const N: usize>(text: &str) -> heapless::String<N> {
    let short: String = deunicode::deunicode(text).chars().take(N).collect();
    heapless::String::try_from(short.trim_end()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use evd_proto::v1::bracelets_server::Bracelets;
    use evd_proto::v1::{PlaceStatus, UnpairRequest};
    use evd_protocol::MessageId;
    use evd_protocol::advert::{self, MAX_ADVERT, StationAdvert};
    use evd_protocol::gateway::SeenList;
    use tokio::io::AsyncWriteExt;
    use tokio::task::JoinHandle;
    use tonic::Request;

    use super::*;
    use crate::analytics::Analytics;
    use crate::apple::Apple;
    use crate::config::{Config, Database};
    use crate::grpc::Api;
    use crate::reminders::RESEND_AFTER;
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
        let event = AppEvent::FindFriend { friend: evd_protocol::AttendeeId(2) };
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
    async fn a_blackjack_score_is_kept_as_the_latest_one() {
        let db = Database::Demo.open().await.unwrap();
        let analytics = Analytics::Simulated(crate::history::SimulatedHistory::new(FESTIVAL));
        let state = AppState::new(db, analytics, Apple::default(), Default::default());
        run(&state, "INSERT INTO places (id, name, kind, festival_id) VALUES (1, 'Stage', 1, 1)").await;
        assert_eq!(
            send(&state, 1, AppEvent::Blackjack { won: 1, played: 2 }).await,
            [StationDown::Receipt { to: ANA, seq: 1 }]
        );
        send(&state, 2, AppEvent::Blackjack { won: 3, played: 5 }).await;
        let scores = state.analytics.scores(FESTIVAL, &[ANA]).await.unwrap();
        assert_eq!(scores, [(ANA, Score { won: 3, played: 5 })]);
    }

    #[tokio::test]
    async fn organizers_send_notes_to_everyone_to_chosen_bracelets_or_to_whoever_is_somewhere() {
        use evd_proto::v1::messaging_server::Messaging;
        use evd_proto::v1::{BraceletList, Everyone, Notify, PlaceList, Recipients, SendRequest, recipients};

        const BAR: BasestationId = BasestationId(2);
        let state = state().await;
        for statement in [
            "INSERT INTO places (id, name, kind, festival_id) VALUES (1, 'Stage', 1, 1), (2, 'Bar', 2, 1)",
            "INSERT INTO attendees (id, festival_id, apple_id) VALUES (1, 1, 'ana'), (2, 1, 'vlad')",
            "INSERT INTO bracelets (festival_id, id, display_name, attendee_id)
             VALUES (1, ?, 'Ana', 1), (1, 'E6:D0:00:00:00:02', 'Vlad', 2)",
        ] {
            run(&state, statement).await;
        }
        let vlad = BraceletId::from_serial(2);
        state.live(FESTIVAL).bracelet_heard(ANA, STATION, -50);
        state.live(FESTIVAL).bracelet_heard(vlad, BAR, -50);
        let api = Api(state);
        let send = async |title: &str, kind| {
            let notify = Some(Notify { title: title.into(), body: "Fireworks at 23:00".into() });
            let request = SendRequest { festival_id: 1, notify, to: Some(Recipients { kind: Some(kind) }) };
            api.send(Request::new(request)).await.map(|sent| sent.into_inner().bracelets)
        };
        assert_eq!(send("Tonight", recipients::Kind::Everyone(Everyone {})).await.unwrap(), 2);
        let chosen = BraceletList { ids: vec!["E6:D0:00:00:00:02".into(), "E6:D0:00:00:00:09".into()] };
        assert_eq!(send("Tonight", recipients::Kind::Bracelets(chosen)).await.unwrap(), 1);
        let at_bar = PlaceList { ids: vec![2] };
        assert_eq!(send("Tonight", recipients::Kind::Places(at_bar)).await.unwrap(), 1);
        let nameless = send(" ", recipients::Kind::Everyone(Everyone {})).await.unwrap_err();
        assert_eq!(nameless.code(), tonic::Code::InvalidArgument);
    }

    async fn run(state: &AppState, statement: &'static str) {
        sqlx::query(statement).bind(ANA.to_string()).execute(&state.db).await.unwrap();
    }

    #[tokio::test]
    async fn a_bracelet_finds_where_a_group_mate_was_last_heard_but_not_a_stranger() {
        let state = state().await;
        for statement in [
            "INSERT INTO places (id, name, kind, festival_id) VALUES (1, 'Scena Pădurii Sud', 1, 1)",
            "INSERT INTO attendees (id, festival_id, apple_id) VALUES (1, 1, 'ana'), (2, 1, 'mihai'), (3, 1, 'ioana')",
            "INSERT INTO bracelets (festival_id, id, display_name, attendee_id)
             VALUES (1, ?, 'Ana', 1), (1, 'E6:D0:00:00:00:02', 'Mihai', 2), (1, 'E6:D0:00:00:00:03', 'Ioana', 3)",
            "INSERT INTO groups (id, festival_id, name) VALUES (1, 1, 'Crew')",
            "INSERT INTO group_members (group_id, attendee_id, role) VALUES (1, 1, 2), (1, 2, 1)",
        ] {
            run(&state, statement).await;
        }
        let live = state.live(FESTIVAL);
        for serial in 1..=3 {
            live.bracelet_heard(BraceletId::from_serial(serial), STATION, -60);
        }
        let find = async |seq, friend| {
            let replies = send(&state, seq, AppEvent::FindFriend { friend: evd_protocol::AttendeeId(friend) }).await;
            let [_, StationDown::Deliver { payload, .. }] = &replies[..] else { panic!("{replies:?}") };
            payload.clone()
        };

        let place = heapless::String::try_from("Scena Padurii").unwrap();
        assert_eq!(find(1, 2).await, Payload::FriendAt { place });
        assert_eq!(find(2, 3).await, Payload::FriendNotSeen);
    }

    #[tokio::test]
    async fn an_unpaired_bracelet_is_told_so_until_it_confirms() {
        let state = state().await;
        run(&state, "INSERT INTO places (id, name, kind, festival_id) VALUES (1, 'Stage', 1, 1)").await;
        run(&state, "INSERT INTO bracelets (festival_id, id, display_name) VALUES (1, ?, 'Ana Popescu')").await;
        let unpair = UnpairRequest { id: ANA.to_string(), festival_id: 1 };
        Bracelets::unpair(&Api(state.clone()), Request::new(unpair)).await.unwrap();

        let sent = report(&state, STATION, -60).await;
        let [StationDown::Deliver { to: Target::Bracelet(ANA), msg, payload: Payload::Unpaired }] = &sent[..] else {
            panic!("{sent:?}")
        };
        assert_eq!(report(&state, STATION, -60).await, []);
        let later = Instant::now() + RESEND_AFTER;
        let [StationDown::Deliver { msg: again, .. }] = &state.outbox.next_for(FESTIVAL, &[ANA], later)[..] else {
            panic!("an unconfirmed message is sent again")
        };
        assert_eq!(again, msg);

        let peer = SocketAddr::from(([127, 0, 0, 1], 1));
        handle(StationUp::Delivered { bracelet: ANA, msg: *msg }, peer, &mut Some(STATION), &state).await.unwrap();
        assert_eq!(state.outbox.next_for(FESTIVAL, &[ANA], later + RESEND_AFTER), []);
    }

    #[tokio::test]
    async fn a_bracelet_learns_its_wearer_or_that_it_is_unpaired_at_the_basestations_festival() {
        let state = state().await;
        run(&state, "INSERT INTO festivals (id, name) VALUES (2, 'Lakeside')").await;
        run(&state, "INSERT INTO places (id, name, kind, festival_id) VALUES (1, 'Stage', 1, 1)").await;
        run(&state, "INSERT INTO bracelets (festival_id, id, display_name) VALUES (2, ?, 'Vlad Marin')").await;
        let replies = send(&state, 1, AppEvent::WhoAmI).await;
        let [_, StationDown::Deliver { payload: Payload::Unpaired, .. }] = &replies[..] else { panic!("{replies:?}") };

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
        let replies = handle(StationUp::Report { seen }, peer, &mut Some(station), state).await.unwrap();
        replies.into_iter().filter(|down| !matches!(down, StationDown::OnStage(_))).collect()
    }

    #[tokio::test]
    async fn someone_elsewhere_when_their_favourite_starts_is_nudged_once() {
        const BAR: BasestationId = BasestationId(2);
        let state = state().await;
        for statement in [
            "INSERT INTO places (id, name, kind, festival_id) VALUES (1, 'Main Stage', 1, 1), (2, 'Bar', 2, 1)",
            "INSERT INTO attendees (id, festival_id, apple_id) VALUES (1, 1, 'ana')",
            "INSERT INTO bracelets (festival_id, id, display_name, attendee_id) VALUES (1, ?, 'Ana', 1)",
            "INSERT INTO performances (id, festival_id, artist, place_id, starts_at, ends_at)
             VALUES (1, 1, 'Subcarpați', 1, unixepoch() - 60, unixepoch() + 3600)",
            "INSERT INTO interests (attendee_id, performance_id, remind_minutes_before) VALUES (1, 1, 30)",
        ] {
            run(&state, statement).await;
        }
        reminders::nudge(&state).await.unwrap();
        assert_eq!(report(&state, BAR, -50).await, []);

        reminders::nudge(&state).await.unwrap();
        let parts = report(&state, BAR, -50).await;
        let text: String = parts
            .iter()
            .map(|down| match down {
                StationDown::Deliver { to: Target::Bracelet(ANA), payload: Payload::Part { text, .. }, .. } => {
                    text.as_str()
                }
                other => panic!("{other:?}"),
            })
            .collect();
        assert!(text.starts_with("Subcarpati is on\nat Main"), "{text}");

        reminders::nudge(&state).await.unwrap();
        let later = Instant::now() + Duration::from_secs(60);
        let resent = state.outbox.next_for(FESTIVAL, &[ANA], later);
        assert!(resent.len() <= parts.len(), "only the first nudge is queued");
    }

    #[tokio::test]
    async fn a_stage_station_hears_what_is_playing_there_and_then_what_is_next() {
        let state = state().await;
        let on_stage = async |station| {
            let seen = SeenList::new();
            let peer = SocketAddr::from(([127, 0, 0, 1], 1));
            let replies = handle(StationUp::Report { seen }, peer, &mut Some(station), &state).await.unwrap();
            let [StationDown::OnStage(show)] = &replies[..] else { panic!("{replies:?}") };
            show.clone()
        };
        for statement in [
            "INSERT INTO places (id, name, kind, festival_id) VALUES (1, 'Stage', 1, 1), (2, 'Bar', 2, 1)",
            "INSERT INTO performances (id, festival_id, artist, place_id, starts_at, ends_at)
             VALUES (1, 1, 'Subcarpați', 1, unixepoch() - 600, unixepoch() + 300),
                    (2, 1, 'Golan', 1, unixepoch() + 900, unixepoch() + 4500)",
        ] {
            run(&state, statement).await;
        }
        let Some(Show { when: When::Playing, artist, secs }) = on_stage(STATION).await else { panic!() };
        assert_eq!(artist.as_str(), "Subcarpati");
        assert!((299..=300).contains(&secs), "{secs}");
        assert_eq!(on_stage(BasestationId(2)).await, None);

        run(&state, "DELETE FROM performances WHERE id = 1").await;
        let Some(Show { when: When::Next, artist, secs }) = on_stage(STATION).await else { panic!() };
        assert_eq!(artist.as_str(), "Golan");
        assert!((899..=900).contains(&secs), "{secs}");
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
