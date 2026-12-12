use alloc::vec::Vec;

use evd_protocol::MAX_WEARER_NAME;
use evd_protocol::sync::{self, MAX_PROFILE, Profile, Write};
use heapless::String;

pub struct Synced(Vec<u8>);

impl Synced {
    pub fn restore(bytes: Vec<u8>) -> Option<Self> {
        let valid = sync::parse(&bytes).is_ok();
        valid.then_some(Self(bytes))
    }

    pub fn bytes(&self) -> &[u8] {
        &self.0
    }

    pub fn profile(&self) -> Profile<'_> {
        sync::parse(&self.0).expect("a profile is checked when it arrives")
    }

    pub fn wearer(&self) -> String<MAX_WEARER_NAME> {
        let name = self.profile().me.name;
        let mut wearer = String::new();
        let first = name.split_whitespace().next().unwrap_or(name);
        let _full = first.chars().try_for_each(|c| wearer.push(c));
        wearer
    }
}

#[derive(Default)]
pub enum Incoming {
    #[default]
    Idle,
    Receiving {
        buffer: Vec<u8>,
        len: usize,
    },
}

impl Incoming {
    pub fn progress(&self) -> Option<(usize, usize)> {
        match self {
            Self::Idle => None,
            Self::Receiving { buffer, len } => Some((buffer.len(), *len)),
        }
    }

    pub fn feed(&mut self, bytes: &[u8]) -> Option<Synced> {
        match (Write::decode(bytes), core::mem::take(self)) {
            (Some(Write::Begin { len }), _) => {
                let len = usize::try_from(len).unwrap_or(usize::MAX);
                if len <= MAX_PROFILE {
                    *self = Self::Receiving { buffer: Vec::with_capacity(len), len };
                }
                None
            }
            (Some(Write::Data(data)), Self::Receiving { mut buffer, len }) if buffer.len() + data.len() <= len => {
                buffer.extend_from_slice(data);
                *self = Self::Receiving { buffer, len };
                None
            }
            (Some(Write::Commit), Self::Receiving { buffer, len }) if buffer.len() == len => {
                let checked = sync::parse(&buffer)
                    .map(|profile| log::info!("profile of {} with {} friends", profile.me.name, profile.crew.len()));
                match checked {
                    Ok(()) => Some(Synced(buffer)),
                    Err(error) => {
                        log::warn!("refused a profile: {error:?}");
                        None
                    }
                }
            }
            _ => None,
        }
    }
}
