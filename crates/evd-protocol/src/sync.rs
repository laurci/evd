//! What the wearer's phone writes to their bracelet: their name and picture, their festival's look, and the
//! people they can look for. The phone sends a `Begin`, then the profile in `Data` writes, then a `Commit`.
//!
//! A profile is, in order:
//! - `u8` version, [`VERSION`]
//! - festival name, a text
//! - primary and highlight colour, 3 bytes each: red, green, blue
//! - `u8` 0 when the balance is unknown, or `u8` 1, the balance in cents as an `i32` little-endian and its
//!   currency as a text, at most [`MAX_CURRENCY`] bytes
//! - the wearer, a person
//! - `u8` crew size, at most [`MAX_CREW`], then that many people
//! - the phone's clock when it wrote the profile, `u32` little-endian Unix seconds, then its offset from UTC in
//!   minutes, `i16` little-endian
//! - `u8` count of the wearer's favourite shows still to end, at most [`MAX_SHOWS`], soonest first, then that
//!   many shows
//!
//! A show is its artist and its stage, two texts, then when it starts and ends, `u32` little-endian Unix seconds.
//!
//! A person is a `u32` little-endian attendee ID, their name as a text, then `u8` 1 and an avatar, or `u8` 0.
//! A text is a `u8` length and that many bytes of UTF-8, at most [`MAX_NAME`]. An avatar is
//! [`AVATAR_SIDE`] rows of [`AVATAR_SIDE`] RGB565 pixels, two bytes each, most significant byte first.

use crate::AttendeeId;

pub const VERSION: u8 = 3;
pub const AVATAR_SIDE: usize = 56;
pub const AVATAR_BYTES: usize = AVATAR_SIDE * AVATAR_SIDE * 2;
pub const MAX_CREW: usize = 6;
pub const MAX_NAME: usize = 24;
pub const MAX_CURRENCY: usize = 3;
pub const MAX_SHOWS: usize = 8;
const PERSON: usize = 4 + 1 + MAX_NAME + 1 + AVATAR_BYTES;
const SHOW: usize = 2 * (1 + MAX_NAME) + 8;
pub const MAX_PROFILE: usize =
    1 + 1 + MAX_NAME + 6 + 1 + 4 + 1 + MAX_CURRENCY + PERSON + 1 + MAX_CREW * PERSON + 6 + 1 + MAX_SHOWS * SHOW;

const BEGIN: u8 = 1;
const DATA: u8 = 2;
const COMMIT: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Write<'a> {
    Begin { len: u32 },
    Data(&'a [u8]),
    Commit,
}

impl<'a> Write<'a> {
    pub fn decode(bytes: &'a [u8]) -> Option<Self> {
        match bytes {
            [BEGIN, len @ ..] => Some(Self::Begin { len: u32::from_le_bytes(len.try_into().ok()?) }),
            [DATA, data @ ..] => Some(Self::Data(data)),
            [COMMIT] => Some(Self::Commit),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Person<'a> {
    pub attendee: AttendeeId,
    pub name: &'a str,
    pub avatar: Option<&'a [u8]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Money<'a> {
    pub cents: i32,
    pub currency: &'a str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock {
    pub unix: u32,
    pub utc_offset_minutes: i16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Favourite<'a> {
    pub artist: &'a str,
    pub stage: &'a str,
    pub starts_at: u32,
    pub ends_at: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile<'a> {
    pub festival: &'a str,
    pub primary: Rgb,
    pub highlight: Rgb,
    pub balance: Option<Money<'a>>,
    pub me: Person<'a>,
    pub crew: heapless::Vec<Person<'a>, MAX_CREW>,
    pub clock: Clock,
    pub favourites: heapless::Vec<Favourite<'a>, MAX_SHOWS>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncError {
    UnknownVersion(u8),
    Truncated,
    BadText,
    TooLong,
    TooManyPeople,
    TooManyShows,
    TrailingBytes,
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], SyncError> {
        let (taken, rest) = self.0.split_at_checked(n).ok_or(SyncError::Truncated)?;
        self.0 = rest;
        Ok(taken)
    }

    fn byte(&mut self) -> Result<u8, SyncError> {
        Ok(self.take(1)?[0])
    }

    fn text(&mut self) -> Result<&'a str, SyncError> {
        self.text_of(MAX_NAME)
    }

    fn text_of(&mut self, most: usize) -> Result<&'a str, SyncError> {
        let len = usize::from(self.byte()?);
        (len <= most).then_some(()).ok_or(SyncError::TooLong)?;
        core::str::from_utf8(self.take(len)?).map_err(|_| SyncError::BadText)
    }

    fn rgb(&mut self) -> Result<Rgb, SyncError> {
        let [r, g, b] = self.take(3)?.try_into().map_err(|_| SyncError::Truncated)?;
        Ok(Rgb(r, g, b))
    }

    fn balance(&mut self) -> Result<Option<Money<'a>>, SyncError> {
        match self.byte()? {
            0 => Ok(None),
            _ => {
                let cents = self.take(4)?.try_into().map_err(|_| SyncError::Truncated)?;
                Ok(Some(Money { cents: i32::from_le_bytes(cents), currency: self.text_of(MAX_CURRENCY)? }))
            }
        }
    }

    fn u32(&mut self) -> Result<u32, SyncError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().map_err(|_| SyncError::Truncated)?))
    }

    fn clock(&mut self) -> Result<Clock, SyncError> {
        let unix = self.u32()?;
        let offset = self.take(2)?.try_into().map_err(|_| SyncError::Truncated)?;
        Ok(Clock { unix, utc_offset_minutes: i16::from_le_bytes(offset) })
    }

    fn favourite(&mut self) -> Result<Favourite<'a>, SyncError> {
        Ok(Favourite { artist: self.text()?, stage: self.text()?, starts_at: self.u32()?, ends_at: self.u32()? })
    }

    fn person(&mut self) -> Result<Person<'a>, SyncError> {
        let id = self.take(4)?.try_into().map_err(|_| SyncError::Truncated)?;
        let attendee = AttendeeId(u32::from_le_bytes(id));
        let name = self.text()?;
        let avatar = match self.byte()? {
            0 => None,
            _ => Some(self.take(AVATAR_BYTES)?),
        };
        Ok(Person { attendee, name, avatar })
    }
}

pub fn parse(profile: &[u8]) -> Result<Profile<'_>, SyncError> {
    let mut reader = Reader(profile);
    match reader.byte()? {
        VERSION => {}
        other => return Err(SyncError::UnknownVersion(other)),
    }
    let festival = reader.text()?;
    let primary = reader.rgb()?;
    let highlight = reader.rgb()?;
    let balance = reader.balance()?;
    let me = reader.person()?;
    let mut crew = heapless::Vec::new();
    for _ in 0..reader.byte()? {
        crew.push(reader.person()?).map_err(|_| SyncError::TooManyPeople)?;
    }
    let clock = reader.clock()?;
    let mut favourites = heapless::Vec::new();
    for _ in 0..reader.byte()? {
        favourites.push(reader.favourite()?).map_err(|_| SyncError::TooManyShows)?;
    }
    reader.0.is_empty().then_some(()).ok_or(SyncError::TrailingBytes)?;
    Ok(Profile { festival, primary, highlight, balance, me, crew, clock, favourites })
}

#[cfg(test)]
mod tests {
    extern crate alloc;

    use alloc::vec::Vec;

    use super::*;

    fn text(out: &mut Vec<u8>, text: &str) {
        out.push(u8::try_from(text.len()).unwrap());
        out.extend_from_slice(text.as_bytes());
    }

    fn person(out: &mut Vec<u8>, id: u32, name: &str, avatar: Option<u8>) {
        out.extend_from_slice(&id.to_le_bytes());
        text(out, name);
        match avatar {
            Some(fill) => {
                out.push(1);
                out.extend(core::iter::repeat_n(fill, AVATAR_BYTES));
            }
            None => out.push(0),
        }
    }

    fn profile(crew: usize) -> Vec<u8> {
        profile_with(crew, MAX_SHOWS)
    }

    fn profile_with(crew: usize, shows: usize) -> Vec<u8> {
        let mut out = alloc::vec![VERSION];
        text(&mut out, "Mountain Please");
        out.extend_from_slice(&[0x96, 0xA1, 0xDD, 0xE0, 0x83, 0x3C, 1]);
        out.extend_from_slice(&(-1_250i32).to_le_bytes());
        text(&mut out, "RON");
        person(&mut out, 1, "Ana Popescu", Some(0xAB));
        out.push(u8::try_from(crew).unwrap());
        for friend in 0..crew {
            person(&mut out, 2 + u32::try_from(friend).unwrap(), "Vlad", None);
        }
        out.extend_from_slice(&1_784_000_000u32.to_le_bytes());
        out.extend_from_slice(&180i16.to_le_bytes());
        out.push(u8::try_from(shows).unwrap());
        for show in 0..shows {
            let starts = 1_784_000_000 + 3_600 * u32::try_from(show).unwrap();
            text(&mut out, "Wwwwwwwwwwwwwwwwwwwwwwww");
            text(&mut out, "Wwwwwwwwwwwwwwwwwwwwwwww");
            out.extend_from_slice(&starts.to_le_bytes());
            out.extend_from_slice(&(starts + 2_700).to_le_bytes());
        }
        out
    }

    #[test]
    fn a_full_crew_parses_and_fits_the_largest_profile() {
        let bytes = profile(MAX_CREW);
        let parsed = parse(&bytes).unwrap();
        assert_eq!(parsed.festival, "Mountain Please");
        assert_eq!(parsed.highlight, Rgb(0xE0, 0x83, 0x3C));
        assert_eq!(parsed.balance, Some(Money { cents: -1_250, currency: "RON" }));
        assert_eq!((parsed.me.attendee, parsed.me.name), (AttendeeId(1), "Ana Popescu"));
        assert_eq!(parsed.me.avatar.map(<[u8]>::len), Some(AVATAR_BYTES));
        assert_eq!(parsed.crew.len(), MAX_CREW);
        assert_eq!(parsed.crew[1].attendee, AttendeeId(3));
        assert_eq!(parsed.clock, Clock { unix: 1_784_000_000, utc_offset_minutes: 180 });
        assert_eq!(parsed.favourites.len(), MAX_SHOWS);
        assert_eq!(parsed.favourites[1].starts_at, 1_784_003_600);
        assert_eq!(parsed.favourites[1].ends_at, 1_784_006_300);
        assert!(bytes.len() <= MAX_PROFILE);
    }

    #[test]
    fn broken_profiles_are_refused() {
        assert_eq!(parse(&profile(MAX_CREW + 1)), Err(SyncError::TooManyPeople));
        assert_eq!(parse(&profile_with(0, MAX_SHOWS + 1)), Err(SyncError::TooManyShows));
        let full = profile(1);
        assert_eq!(parse(&full[..full.len() - 1]), Err(SyncError::Truncated));
        assert_eq!(parse(&[1]), Err(SyncError::UnknownVersion(1)));
        let mut longer = profile(0);
        longer.push(0);
        assert_eq!(parse(&longer), Err(SyncError::TrailingBytes));
    }

    #[test]
    fn writes_decode() {
        assert_eq!(Write::decode(&[1, 0x10, 0x27, 0, 0]), Some(Write::Begin { len: 10_000 }));
        assert_eq!(Write::decode(&[2, 9, 9]), Some(Write::Data(&[9, 9])));
        assert_eq!(Write::decode(&[3]), Some(Write::Commit));
        assert_eq!(Write::decode(&[4]), None);
    }
}
