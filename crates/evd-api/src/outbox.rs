use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use evd_protocol::gateway::StationDown;
use evd_protocol::{BraceletId, MAX_WEARER_NAME, MessageId, Payload, Target};
use heapless::String;

use crate::festivals::FestivalId;
use crate::reminders::{MAX_PER_REPORT, RESEND_AFTER};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Addressee {
    festival: FestivalId,
    bracelet: BraceletId,
}

#[derive(Debug)]
struct Pending {
    msg: MessageId,
    payload: Payload,
    sent_at: Option<Instant>,
}

#[derive(Default)]
pub struct Outbox(Mutex<HashMap<Addressee, Pending>>);

fn first_name(display_name: &str) -> String<MAX_WEARER_NAME> {
    let mut name = String::new();
    for c in display_name.split_whitespace().next().unwrap_or_default().chars() {
        if name.push(c).is_err() {
            break;
        }
    }
    name
}

pub fn paired(display_name: &str) -> Payload {
    Payload::Paired { wearer: first_name(display_name) }
}

impl Outbox {
    fn pending(&self) -> MutexGuard<'_, HashMap<Addressee, Pending>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn push(&self, festival: FestivalId, bracelet: BraceletId, msg: MessageId, payload: Payload) {
        self.pending().insert(Addressee { festival, bracelet }, Pending { msg, payload, sent_at: None });
    }

    pub fn next_for(&self, festival: FestivalId, near: &[BraceletId], now: Instant) -> Vec<StationDown> {
        let mut pending = self.pending();
        let mut due: Vec<_> = pending
            .iter_mut()
            .filter(|(to, message)| {
                let is_resent = message.sent_at.is_none_or(|sent_at| now.duration_since(sent_at) >= RESEND_AFTER);
                to.festival == festival && is_resent && near.contains(&to.bracelet)
            })
            .collect();
        due.sort_by_key(|(_, message)| message.sent_at);
        due.into_iter()
            .take(MAX_PER_REPORT)
            .map(|(to, message)| {
                message.sent_at = Some(now);
                StationDown::Deliver {
                    to: Target::Bracelet(to.bracelet),
                    msg: message.msg,
                    payload: message.payload.clone(),
                }
            })
            .collect()
    }

    pub fn confirmed(&self, msg: MessageId) {
        self.pending().retain(|_, message| message.msg != msg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bracelets_greet_by_a_first_name_that_fits_an_advert() {
        assert_eq!(first_name("Ana Popescu").as_str(), "Ana");
        assert_eq!(first_name("Maximilianowski").as_str(), "Maximilianow");
        assert_eq!(first_name("Ștefăniță").as_str(), "Ștefăniț");
    }
}
