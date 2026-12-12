use evd_proto::v1::{Delivered, InputEvent, PlaceStatus, event};
use evd_protocol::gateway::StationUp;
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
                    if let Err(error) = session(stream, &state).await {
                        tracing::warn!(%peer, error = format!("{error:#}"), "basestation session ended");
                    }
                });
            }
            Err(error) => tracing::warn!(%error, "gateway accept failed"),
        }
    }
}

async fn session(stream: TcpStream, state: &AppState) -> anyhow::Result<()> {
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
            Ok(message) => handle(message, &mut station, state)?,
            Err(error) => tracing::debug!(%error, "dropping malformed gateway frame"),
        }
    };

    if let Some(BasestationId(id)) = station {
        state.publish(event::Kind::PlaceStatus(PlaceStatus { place_id: id.into(), online: false }));
    }
    result
}

fn handle(message: StationUp, station: &mut Option<BasestationId>, state: &AppState) -> anyhow::Result<()> {
    match (message, *station) {
        (StationUp::Hello { station: id, firmware }, _) => {
            tracing::info!(station = id.0, firmware, "basestation online");
            *station = Some(id);
            state.publish(event::Kind::PlaceStatus(PlaceStatus { place_id: id.0.into(), online: true }));
        }
        (StationUp::Sighting { bracelet, rssi, seq, battery_pct }, Some(BasestationId(place_id))) => {
            state.analytics.sighting(Sighting { bracelet: bracelet.to_string(), place_id, rssi, seq, battery_pct });
        }
        (StationUp::Delivered { bracelet, msg }, Some(BasestationId(place))) => {
            state.analytics.device_event(DeviceEvent::new(
                bracelet.to_string(),
                place,
                DeviceEventKind::Delivered,
                msg.0,
            ));
            state.publish(event::Kind::Delivered(Delivered {
                bracelet: bracelet.to_string(),
                message_id: msg.0,
                place_id: place.into(),
            }));
        }
        (StationUp::Input { bracelet, input }, Some(BasestationId(place))) => {
            let (input, kind) = match input {
                Input::ButtonPress => (evd_proto::v1::Input::ButtonPress, DeviceEventKind::ButtonPress),
                Input::ButtonHold => (evd_proto::v1::Input::ButtonHold, DeviceEventKind::ButtonHold),
            };
            state.analytics.device_event(DeviceEvent::new(bracelet.to_string(), place, kind, 0));
            state.publish(event::Kind::Input(InputEvent {
                bracelet: bracelet.to_string(),
                input: input.into(),
                place_id: place.into(),
            }));
        }
        (_, None) => anyhow::bail!("basestation sent data before hello"),
    }
    Ok(())
}
