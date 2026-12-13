use serde::{Deserialize, Serialize};

use crate::advert::AppEvent;
use crate::{BasestationId, BraceletId, MessageId, Payload, Show, Target};

pub const MAX_SEEN: usize = 64;
pub const MAX_STATION_FRAME: usize = 512;

pub type SeenList = heapless::Vec<Seen, MAX_SEEN>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seen {
    pub bracelet: BraceletId,
    pub rssi: i8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(clippy::large_enum_variant, reason = "a full station report is inline so the protocol stays alloc-free")]
pub enum StationUp {
    Hello { station: BasestationId, firmware: u16 },
    Report { seen: SeenList },
    Delivered { bracelet: BraceletId, msg: MessageId },
    Event { bracelet: BraceletId, seq: u16, event: AppEvent },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StationDown {
    Deliver { to: Target, msg: MessageId, payload: Payload },
    Receipt { to: BraceletId, seq: u16 },
    OnStage(Option<Show>),
    Clock { unix: u32 },
}
