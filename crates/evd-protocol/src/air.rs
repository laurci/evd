use serde::{Deserialize, Serialize};

use crate::{BraceletId, Input, MessageId, Payload, Target};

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

    #[test]
    fn largest_delivery_fits_one_radio_frame() {
        let frame = StationFrame::Deliver {
            to: Target::Bracelet(BraceletId::from_serial(u32::MAX)),
            msg: MessageId(u32::MAX),
            payload: Payload::Notify {
                title: heapless::String::try_from("x".repeat(32).as_str()).unwrap(),
                body: heapless::String::try_from("y".repeat(96).as_str()).unwrap(),
            },
        };
        let bytes = postcard::to_allocvec_cobs(&frame).unwrap();
        assert!(bytes.len() <= MAX_FRAME);
    }
}
