use core::fmt;
use core::str::FromStr;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct BraceletId([u8; 6]);

impl BraceletId {
    pub const VENDOR_PREFIX: [u8; 2] = [0xE6, 0xD0];

    pub const fn from_mac(mac: [u8; 6]) -> Option<Self> {
        match mac {
            [0xE6, 0xD0, ..] => Some(Self(mac)),
            _ => None,
        }
    }

    pub const fn from_serial(serial: u32) -> Self {
        let [a, b, c, d] = serial.to_be_bytes();
        Self([Self::VENDOR_PREFIX[0], Self::VENDOR_PREFIX[1], a, b, c, d])
    }

    pub const fn mac(self) -> [u8; 6] {
        self.0
    }

    pub const fn serial(self) -> u32 {
        let [_, _, a, b, c, d] = self.0;
        u32::from_be_bytes([a, b, c, d])
    }
}

impl fmt::Display for BraceletId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [a, b, c, d, e, g] = self.0;
        write!(f, "{a:02X}:{b:02X}:{c:02X}:{d:02X}:{e:02X}:{g:02X}")
    }
}

impl fmt::Debug for BraceletId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "BraceletId({self})")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseBraceletIdError {
    Malformed,
    WrongVendor,
}

impl fmt::Display for ParseBraceletIdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed => f.write_str("expected six colon-separated hex octets"),
            Self::WrongVendor => f.write_str("mac does not carry the evd vendor prefix"),
        }
    }
}

impl core::error::Error for ParseBraceletIdError {}

impl FromStr for BraceletId {
    type Err = ParseBraceletIdError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let mut mac = [0u8; 6];
        let mut parts = s.split([':', '-']);
        for octet in &mut mac {
            let part = parts.next().ok_or(ParseBraceletIdError::Malformed)?;
            *octet = u8::from_str_radix(part, 16).map_err(|_| ParseBraceletIdError::Malformed)?;
        }
        parts.next().is_none().ok_or(ParseBraceletIdError::Malformed)?;
        Self::from_mac(mac).ok_or(ParseBraceletIdError::WrongVendor)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct BasestationId(pub u16);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct GroupId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct MessageId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ChargeId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct AttendeeId(pub u32);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bracelet_id_round_trips_through_display() {
        let id = BraceletId::from_serial(0x0102_0304);
        let parsed: BraceletId = heapless::format!(32; "{id}").unwrap().parse().unwrap();
        assert_eq!(parsed, id);
        assert_eq!(parsed.serial(), 0x0102_0304);
    }

    #[test]
    fn foreign_vendor_is_rejected() {
        assert_eq!("AA:BB:00:00:00:01".parse::<BraceletId>(), Err(ParseBraceletIdError::WrongVendor));
    }
}
