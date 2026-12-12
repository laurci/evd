#![no_std]

pub mod air;
pub mod beacon;
pub mod ble;
pub mod gateway;
mod ids;

pub use ids::{BasestationId, BraceletId, ChargeId, GroupId, MessageId, ParseBraceletIdError};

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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Payload {
    Notify { title: String<32>, body: String<96> },
    Buzz(BuzzPattern),
    JoinGroup(GroupId),
    LeaveGroup(GroupId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Input {
    ButtonPress,
    ButtonHold,
}
