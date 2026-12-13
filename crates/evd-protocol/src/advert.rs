use serde::{Deserialize, Serialize};

use crate::{AttendeeId, BraceletId, MessageId, Payload, Show, Target};

pub const COMPANY_ID: u16 = 0xFFFF;
pub const MAX_ADVERT: usize = 31;
pub const MAX_PAYLOAD: usize = MAX_ADVERT - MANUFACTURER_HEADER;

const AD_MANUFACTURER_DATA: u8 = 0xFF;
const MANUFACTURER_HEADER: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AppEvent {
    FindFriend { friend: AttendeeId },
    WhoAmI,
    Blackjack { won: u16, played: u16 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outgoing {
    pub seq: u16,
    pub event: AppEvent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BraceletAdvert {
    pub id: BraceletId,
    pub event: Option<Outgoing>,
    pub got: Option<MessageId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StationAdvert {
    Deliver { to: Target, msg: MessageId, payload: Payload },
    Receipt { to: BraceletId, seq: u16 },
    OnStage(Show),
    Clock { unix: u32 },
}

pub fn encode<T: Serialize>(value: &T, advert: &mut [u8; MAX_ADVERT]) -> Option<usize> {
    let [length, kind, company_lo, company_hi, payload @ ..] = advert;
    let used = postcard::to_slice(value, payload).ok()?.len();
    *length = u8::try_from(used + MANUFACTURER_HEADER - 1).ok()?;
    *kind = AD_MANUFACTURER_DATA;
    [*company_lo, *company_hi] = COMPANY_ID.to_le_bytes();
    Some(used + MANUFACTURER_HEADER)
}

pub fn decode<'a, T: Deserialize<'a>>(advert: &'a [u8]) -> Option<T> {
    let mut rest = advert;
    while let [length, structure @ ..] = rest {
        let (field, next) = structure.split_at_checked(usize::from(*length))?;
        if let [AD_MANUFACTURER_DATA, company_lo, company_hi, payload @ ..] = field
            && u16::from_le_bytes([*company_lo, *company_hi]) == COMPANY_ID
        {
            return postcard::from_bytes(payload).ok();
        }
        rest = next;
    }
    None
}

#[cfg(test)]
mod tests {
    use heapless::String;

    use crate::When;

    use super::*;

    fn round_trip<T: Serialize + for<'a> Deserialize<'a> + PartialEq + core::fmt::Debug>(value: T) {
        let mut advert = [0u8; MAX_ADVERT];
        let len = encode(&value, &mut advert).expect("fits one legacy advert");
        assert_eq!(decode::<T>(&advert[..len]), Some(value));
    }

    #[test]
    fn a_bracelet_event_with_an_ack_fits_one_advert() {
        round_trip(BraceletAdvert {
            id: BraceletId::from_serial(u32::MAX),
            event: Some(Outgoing { seq: u16::MAX, event: AppEvent::FindFriend { friend: AttendeeId(u32::MAX) } }),
            got: Some(MessageId(u32::MAX)),
        });
    }

    #[test]
    fn receipts_and_short_notes_fit_one_advert() {
        round_trip(StationAdvert::Receipt { to: BraceletId::from_serial(u32::MAX), seq: u16::MAX });
        round_trip(StationAdvert::Deliver {
            to: Target::Bracelet(BraceletId::from_serial(u32::MAX)),
            msg: MessageId(u32::MAX),
            payload: Payload::Notify { title: String::try_from("friend").unwrap(), body: String::new() },
        });
    }

    #[test]
    fn the_longest_wearer_name_fits_one_advert() {
        round_trip(StationAdvert::Deliver {
            to: Target::Bracelet(BraceletId::from_serial(u32::MAX)),
            msg: MessageId((1 << 21) - 1),
            payload: Payload::Paired { wearer: String::try_from("Wwwwwwwwwwww").unwrap() },
        });
    }

    #[test]
    fn the_longest_place_name_fits_one_advert() {
        round_trip(StationAdvert::Deliver {
            to: Target::Bracelet(BraceletId::from_serial(u32::MAX)),
            msg: MessageId((1 << 21) - 1),
            payload: Payload::FriendAt { place: String::try_from("Wwwwwwwwwwwwww").unwrap() },
        });
    }

    #[test]
    fn the_longest_note_part_fits_one_advert() {
        round_trip(StationAdvert::Deliver {
            to: Target::Bracelet(BraceletId::from_serial(u32::MAX)),
            msg: MessageId((1 << 21) - 1),
            payload: Payload::Part {
                note: u16::MAX,
                index: u8::MAX,
                count: u8::MAX,
                text: String::try_from("WwwwwwwwW").unwrap(),
            },
        });
    }

    #[test]
    fn a_blackjack_score_fits_one_bracelet_advert() {
        round_trip(BraceletAdvert {
            id: BraceletId::from_serial(u32::MAX),
            event: Some(Outgoing { seq: u16::MAX, event: AppEvent::Blackjack { won: u16::MAX, played: u16::MAX } }),
            got: Some(MessageId((1 << 21) - 1)),
        });
    }

    #[test]
    fn the_longest_artist_fits_one_advert() {
        round_trip(StationAdvert::OnStage(Show {
            when: When::Playing,
            artist: String::try_from("Wwwwwwwwwwwwwwwwwwww").unwrap(),
            secs: u16::MAX,
        }));
    }

    #[test]
    fn phones_find_the_bracelet_id_right_after_the_company_id() {
        let id = BraceletId::from_serial(0x6E82_9B18);
        let mut advert = [0u8; MAX_ADVERT];
        encode(&BraceletAdvert { id, event: None, got: None }, &mut advert).unwrap();
        assert_eq!(advert[2..10], [0xFF, 0xFF, 0xE6, 0xD0, 0x6E, 0x82, 0x9B, 0x18]);
    }

    #[test]
    fn other_vendors_manufacturer_data_is_ignored() {
        let foreign = [5, AD_MANUFACTURER_DATA, 0x4C, 0x00, 0x02, 0x15];
        assert_eq!(decode::<BraceletAdvert>(&foreign), None);
    }
}
