use alloc::vec;
use alloc::vec::Vec;

use esp_hal::peripherals::FLASH;
use esp_storage::FlashStorage;
use evd_protocol::MAX_WEARER_NAME;
use evd_protocol::sync::MAX_PROFILE;
use heapless::String;

use crate::blackjack::Score;
use crate::profile::Synced;
use crate::ui::Pairing;

// The last 64 KB of the 4 MB flash, far past the app image, which espflash never erases.
const AT: u32 = 0x3F_0000;
const MAGIC: [u8; 4] = *b"EVD2";
const HEADER: usize = 28;
// The last 4 KB sector of that space, past the largest profile, so a hand of 21 rewrites only this.
const SCORE_AT: u32 = AT + 0xF000;
const SCORE_MAGIC: [u8; 4] = *b"BJ21";

pub struct Saved {
    pub pairing: Pairing,
    pub profile: Option<Synced>,
    pub balance: Option<i32>,
}

pub struct Store<'d>(FlashStorage<'d>);

impl<'d> Store<'d> {
    pub fn new(flash: FLASH<'d>) -> Self {
        Self(FlashStorage::new(flash))
    }

    pub fn load(&mut self) -> Saved {
        let nothing = Saved { pairing: Pairing::Unpaired, profile: None, balance: None };
        let mut header = [0u8; HEADER];
        if self.0.read(AT, &mut header).is_err() {
            return nothing;
        }
        let [m0, m1, m2, m3, name_len, rest @ ..] = header;
        let (name, [l0, l1, l2, l3, known, b0, b1, b2, b3, ..]) = rest.split_at(MAX_WEARER_NAME) else {
            return nothing;
        };
        let Some(Ok(name)) =
            (MAGIC == [m0, m1, m2, m3]).then(|| name.get(..usize::from(name_len)).map(str::from_utf8)).flatten()
        else {
            return nothing;
        };
        let Ok(wearer) = String::try_from(name) else { return nothing };
        let len = usize::try_from(u32::from_le_bytes([*l0, *l1, *l2, *l3])).unwrap_or(usize::MAX);
        let profile = (1..=MAX_PROFILE).contains(&len).then(|| {
            let mut bytes = vec![0u8; len];
            self.0.read(AT + HEADER as u32, &mut bytes).ok().and_then(|()| Synced::restore(bytes))
        });
        let balance = (*known == 1).then(|| i32::from_le_bytes([*b0, *b1, *b2, *b3]));
        Saved { pairing: Pairing::Paired { wearer }, profile: profile.flatten(), balance }
    }

    pub fn score(&mut self) -> Score {
        let mut bytes = [0u8; 10];
        match self.0.read(SCORE_AT, &mut bytes) {
            Ok(()) => match bytes {
                [m0, m1, m2, m3, w0, w1, p0, p1, c0, c1] if SCORE_MAGIC == [m0, m1, m2, m3] => Score {
                    won: u16::from_le_bytes([w0, w1]),
                    played: u16::from_le_bytes([p0, p1]),
                    chips: u16::from_le_bytes([c0, c1]),
                },
                _ => Score::FRESH,
            },
            Err(_) => Score::FRESH,
        }
    }

    pub fn save_score(&mut self, score: Score) {
        let mut bytes = [0u8; 10];
        let parts =
            [SCORE_MAGIC.as_slice(), &score.won.to_le_bytes(), &score.played.to_le_bytes(), &score.chips.to_le_bytes()];
        for (slot, byte) in bytes.iter_mut().zip(parts.into_iter().flatten()) {
            *slot = *byte;
        }
        if let Err(error) = self.0.write(SCORE_AT, &bytes) {
            log::warn!("saving the 21 score failed: {error:?}");
        }
    }

    pub fn save(&mut self, pairing: &Pairing, profile: Option<&Synced>, balance: Option<i32>) {
        let written = match pairing {
            Pairing::Unpaired => {
                self.save_score(Score::FRESH);
                self.0.write(AT, &[0; 4])
            }
            Pairing::Paired { wearer } => {
                let bytes = profile.map_or(&[][..], Synced::bytes);
                let mut blob = Vec::with_capacity(HEADER + bytes.len());
                blob.extend_from_slice(&MAGIC);
                blob.push(wearer.len() as u8);
                blob.extend_from_slice(wearer.as_bytes());
                blob.resize(4 + 1 + MAX_WEARER_NAME, 0);
                blob.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
                blob.push(u8::from(balance.is_some()));
                blob.extend_from_slice(&balance.unwrap_or(0).to_le_bytes());
                blob.resize(HEADER, 0);
                blob.extend_from_slice(bytes);
                self.0.write(AT, &blob)
            }
        };
        match written {
            Ok(()) => log::info!("saved the pairing"),
            Err(error) => log::warn!("saving the pairing failed: {error:?}"),
        }
    }
}
