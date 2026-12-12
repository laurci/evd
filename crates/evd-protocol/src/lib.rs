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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Payload {
    Notify { title: String<32>, body: String<96> },
    Buzz(BuzzPattern),
    JoinGroup(GroupId),
    LeaveGroup(GroupId),
    Paired { wearer: String<MAX_WEARER_NAME> },
    Unpaired,
    FriendAt { place: String<MAX_PLACE_NAME> },
    FriendNotSeen,
    Balance { cents: i32 },
}
