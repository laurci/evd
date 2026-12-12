use alloc::vec;
use alloc::vec::Vec;

use esp_hal::peripherals::FLASH;
use esp_storage::FlashStorage;
use evd_protocol::MAX_WEARER_NAME;
use evd_protocol::sync::MAX_PROFILE;
use heapless::String;

use crate::profile::Synced;
use crate::ui::Pairing;

// The last 64 KB of the 4 MB flash, far past the app image, which espflash never erases.
const AT: u32 = 0x3F_0000;
const MAGIC: [u8; 4] = *b"EVD2";
const HEADER: usize = 28;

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

    pub fn save(&mut self, pairing: &Pairing, profile: Option<&Synced>, balance: Option<i32>) {
        let written = match pairing {
            Pairing::Unpaired => self.0.write(AT, &[0; 4]),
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
