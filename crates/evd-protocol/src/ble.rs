use crate::{BraceletId, ChargeId};

pub const SERVICE_UUID: u128 = 0x6576_6400_0000_1000_8000_0080_5f9b_34fb;
pub const IDENTITY_CHAR_UUID: u128 = 0x6576_6401_0000_1000_8000_0080_5f9b_34fb;
pub const PAYMENT_CHAR_UUID: u128 = 0x6576_6402_0000_1000_8000_0080_5f9b_34fb;
// The phone writes the wearer's profile here, as `sync::Write`s.
pub const SYNC_CHAR_UUID: u128 = 0x6576_6403_0000_1000_8000_0080_5f9b_34fb;

pub const MERCHANT_NAME_MAX: usize = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PaymentRequest<'a> {
    pub charge: ChargeId,
    pub amount_cents: u32,
    pub merchant: &'a str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaymentDecision {
    Approved,
    Declined,
    TimedOut,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PaymentResponse {
    pub charge: ChargeId,
    pub bracelet: BraceletId,
    pub decision: PaymentDecision,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeError {
    TooShort,
    BadUtf8,
    UnknownDecision(u8),
    WrongVendor,
}

fn le_u32(bytes: &[u8; 4]) -> u32 {
    u32::from_le_bytes(*bytes)
}

impl<'a> PaymentRequest<'a> {
    pub fn decode(bytes: &'a [u8]) -> Result<Self, DecodeError> {
        let (charge, rest) = bytes.split_first_chunk::<4>().ok_or(DecodeError::TooShort)?;
        let (amount, name) = rest.split_first_chunk::<4>().ok_or(DecodeError::TooShort)?;
        let name = &name[..name.len().min(MERCHANT_NAME_MAX)];
        Ok(Self {
            charge: ChargeId(le_u32(charge)),
            amount_cents: le_u32(amount),
            merchant: core::str::from_utf8(name).map_err(|_| DecodeError::BadUtf8)?,
        })
    }
}

impl PaymentResponse {
    pub const LEN: usize = 11;

    pub fn encode(&self) -> [u8; Self::LEN] {
        let mut out = [0u8; Self::LEN];
        out[..4].copy_from_slice(&self.charge.0.to_le_bytes());
        out[4..10].copy_from_slice(&self.bracelet.mac());
        out[10] = match self.decision {
            PaymentDecision::Approved => 1,
            PaymentDecision::Declined => 2,
            PaymentDecision::TimedOut => 3,
        };
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, DecodeError> {
        let (charge, rest) = bytes.split_first_chunk::<4>().ok_or(DecodeError::TooShort)?;
        let (mac, rest) = rest.split_first_chunk::<6>().ok_or(DecodeError::TooShort)?;
        let decision = rest.first().ok_or(DecodeError::TooShort)?;
        Ok(Self {
            charge: ChargeId(le_u32(charge)),
            bracelet: BraceletId::from_mac(*mac).ok_or(DecodeError::WrongVendor)?,
            decision: match *decision {
                1 => PaymentDecision::Approved,
                2 => PaymentDecision::Declined,
                3 => PaymentDecision::TimedOut,
                other => return Err(DecodeError::UnknownDecision(other)),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payment_response_round_trips() {
        let response = PaymentResponse {
            charge: ChargeId(42),
            bracelet: BraceletId::from_serial(7),
            decision: PaymentDecision::Approved,
        };
        assert_eq!(PaymentResponse::decode(&response.encode()), Ok(response));
    }

    #[test]
    fn payment_request_reads_merchant_name() {
        let mut bytes = [0u8; 13];
        bytes[..4].copy_from_slice(&9u32.to_le_bytes());
        bytes[4..8].copy_from_slice(&1500u32.to_le_bytes());
        bytes[8..].copy_from_slice(b"Beers");
        let request = PaymentRequest::decode(&bytes).unwrap();
        assert_eq!(request.merchant, "Beers");
        assert_eq!(request.amount_cents, 1500);
    }
}
