use serde::{Deserialize, Serialize};

use crate::{BasestationId, BraceletId, Input, MessageId, Payload, Target};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StationUp {
    Hello { station: BasestationId, firmware: u16 },
    Sighting { bracelet: BraceletId, rssi: i8, seq: u16, battery_pct: u8 },
    Delivered { bracelet: BraceletId, msg: MessageId },
    Input { bracelet: BraceletId, input: Input },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StationDown {
    Deliver { to: Target, msg: MessageId, payload: Payload },
}
