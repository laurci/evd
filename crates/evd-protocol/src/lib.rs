#![no_std]

pub mod advert;
pub mod air;
pub mod beacon;
pub mod ble;
pub mod gateway;
mod ids;
pub mod sync;

pub use ids::{AttendeeId, BasestationId, BraceletId, ChargeId, GroupId, MessageId, ParseBraceletIdError};

use heapless::String;
use serde::{Deserialize, Serialize};

pub const MAX_FRAME: usize = 250;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Target {
    Bracelet(BraceletId),
    Group(GroupId),
    Broadcast,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BuzzPattern {
    Short,
    Long,
    Double,
    Heartbeat,
}

pub const MAX_WEARER_NAME: usize = 12;
pub const MAX_PLACE_NAME: usize = 14;
pub const MAX_ARTIST: usize = 20;
pub const MAX_PART: usize = 9;
/// A note sent in parts is its title, a newline, then its body.
pub const MAX_PARTS: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum When {
    Playing,
    Next,
}

/// What is on at a stage; `secs` counts down to its end while `Playing`, to its start while `Next`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Show {
    pub when: When,
    pub artist: String<MAX_ARTIST>,
    pub secs: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Payload {
    Notify {
        title: String<32>,
        body: String<96>,
    },
    Buzz(BuzzPattern),
    JoinGroup(GroupId),
    LeaveGroup(GroupId),
    Paired {
        wearer: String<MAX_WEARER_NAME>,
    },
    Unpaired,
    FriendAt {
        place: String<MAX_PLACE_NAME>,
    },
    FriendNotSeen,
    Balance {
        cents: i32,
    },
    /// Part `index` of the `count` parts of note `note`.
    Part {
        note: u16,
        index: u8,
        count: u8,
        text: String<MAX_PART>,
    },
}
