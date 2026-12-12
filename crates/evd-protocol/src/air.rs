use serde::{Deserialize, Serialize};

use crate::gateway::{StationDown, StationUp};
use crate::{BasestationId, BraceletId, Input, MessageId, Payload, Target};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(clippy::large_enum_variant, reason = "a full station report is inline so the protocol stays alloc-free")]
pub enum AirFrame {
    Bracelet(BraceletFrame),
    Station(StationFrame),
    Backhaul { station: BasestationId, up: StationUp },
    Downhaul(StationDown),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BraceletFrame {
    Beacon { from: BraceletId, seq: u16, battery_pct: u8 },
    Ack { from: BraceletId, msg: MessageId },
    Input { from: BraceletId, input: Input },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StationFrame {
    Deliver { to: Target, msg: MessageId, payload: Payload },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MAX_FRAME;
    use crate::gateway::{MAX_SEEN, MAX_STATION_FRAME, Seen, SeenList};

    fn largest_payload() -> Payload {
        Payload::Notify {
            title: heapless::String::try_from("x".repeat(32).as_str()).unwrap(),
            body: heapless::String::try_from("y".repeat(96).as_str()).unwrap(),
        }
    }

    #[test]
    fn largest_delivery_fits_one_radio_frame() {
        let to = Target::Bracelet(BraceletId::from_serial(u32::MAX));
        let msg = MessageId(u32::MAX);
        for frame in [
            AirFrame::Station(StationFrame::Deliver { to, msg, payload: largest_payload() }),
            AirFrame::Downhaul(StationDown::Deliver { to, msg, payload: largest_payload() }),
        ] {
            let bytes = postcard::to_allocvec_cobs(&frame).unwrap();
            assert!(bytes.len() <= MAX_FRAME);
        }
    }

    fn full_report() -> AirFrame {
        let mut seen = SeenList::new();
        for serial in 0..MAX_SEEN as u32 {
            seen.push(Seen { bracelet: BraceletId::from_serial(u32::MAX - serial), rssi: i8::MIN }).unwrap();
        }
        AirFrame::Backhaul { station: BasestationId(u16::MAX), up: StationUp::Report { seen } }
    }

    #[test]
    fn backhaul_round_trips() {
        let frame = full_report();
        let mut bytes = postcard::to_allocvec_cobs(&frame).unwrap();
        assert_eq!(postcard::from_bytes_cobs::<AirFrame>(&mut bytes).unwrap(), frame);
    }

    #[test]
    fn full_report_fits_station_frame() {
        assert!(postcard::to_allocvec_cobs(&full_report()).unwrap().len() <= MAX_STATION_FRAME);
    }
}
