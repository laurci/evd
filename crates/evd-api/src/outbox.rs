use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use evd_protocol::gateway::StationDown;
use evd_protocol::{BraceletId, MAX_PART, MAX_PARTS, MAX_WEARER_NAME, MessageId, Payload, Target};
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

const MAX_QUEUED: usize = 3 * MAX_PARTS;

#[derive(Default)]
pub struct Outbox(Mutex<HashMap<Addressee, Vec<Pending>>>);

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

pub fn parts(note: u16, title: &str, body: &str) -> Vec<Payload> {
    let text = format!("{}\n{}", deunicode::deunicode(title.trim()), deunicode::deunicode(body.trim()));
    let text = &text.as_bytes()[..text.len().min(MAX_PART * MAX_PARTS)];
    let chunks: Vec<&[u8]> = text.chunks(MAX_PART).collect();
    let count = u8::try_from(chunks.len()).unwrap_or(u8::MAX);
    (0..)
        .zip(&chunks)
        .map(|(index, chunk)| Payload::Part {
            note,
            index,
            count,
            text: String::try_from(core::str::from_utf8(chunk).unwrap_or_default()).unwrap_or_default(),
        })
        .collect()
}

impl Outbox {
    fn pending(&self) -> MutexGuard<'_, HashMap<Addressee, Vec<Pending>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn push(&self, festival: FestivalId, bracelet: BraceletId, msg: MessageId, payload: Payload) {
        let mut pending = self.pending();
        let queue = pending.entry(Addressee { festival, bracelet }).or_default();
        if !matches!(payload, Payload::Part { .. }) {
            queue.retain(|queued| std::mem::discriminant(&queued.payload) != std::mem::discriminant(&payload));
        }
        queue.push(Pending { msg, payload, sent_at: None });
        let over = queue.len().saturating_sub(MAX_QUEUED);
        queue.drain(..over);
    }

    pub fn notify(
        &self,
        festival: FestivalId,
        bracelet: BraceletId,
        title: &str,
        body: &str,
        mut next_message_id: impl FnMut() -> MessageId,
    ) {
        let first = next_message_id();
        let note = u16::try_from(first.0 & 0xFFFF).unwrap_or_default();
        for (i, part) in parts(note, title, body).into_iter().enumerate() {
            let msg = if i == 0 { first } else { next_message_id() };
            self.push(festival, bracelet, msg, part);
        }
    }

    pub fn next_for(&self, festival: FestivalId, near: &[BraceletId], now: Instant) -> Vec<StationDown> {
        let mut pending = self.pending();
        let mut due: Vec<_> = pending
            .iter_mut()
            .filter(|(to, _)| to.festival == festival && near.contains(&to.bracelet))
            .flat_map(|(to, queue)| queue.iter_mut().map(move |message| (*to, message)))
            .filter(|(_, message)| message.sent_at.is_none_or(|sent_at| now.duration_since(sent_at) >= RESEND_AFTER))
            .collect();
        due.sort_by_key(|(_, message)| (message.sent_at, message.msg.0));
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
        let mut pending = self.pending();
        for queue in pending.values_mut() {
            queue.retain(|message| message.msg != msg);
        }
        pending.retain(|_, queue| !queue.is_empty());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_note_goes_in_parts_that_spell_it_out() {
        let parts = parts(7, "Jonny got a cold one", "Want to join? Go to Bar Ștefan");
        let text: std::string::String = parts
            .iter()
            .map(|part| match part {
                Payload::Part { note: 7, count, text, .. } if usize::from(*count) == parts.len() => text.as_str(),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(text, "Jonny got a cold one\nWant to join? Go to Bar Stefan");
    }

    #[test]
    fn notes_queue_up_while_a_new_balance_replaces_the_old_one() {
        let outbox = Outbox::default();
        let bracelet = BraceletId::from_serial(1);
        let mut next = 0;
        let mut id = || {
            next += 1;
            MessageId(next)
        };
        outbox.push(FestivalId(1), bracelet, id(), Payload::Balance { cents: 100 });
        outbox.notify(FestivalId(1), bracelet, "Hi", "there", &mut id);
        outbox.push(FestivalId(1), bracelet, id(), Payload::Balance { cents: 50 });
        let now = Instant::now();
        let mut sent = Vec::new();
        for _ in 0..3 {
            for down in outbox.next_for(FestivalId(1), &[bracelet], now) {
                let StationDown::Deliver { msg, payload, .. } = down else { panic!() };
                outbox.confirmed(msg);
                sent.push(payload);
            }
        }
        let balances: Vec<_> = sent.iter().filter(|payload| matches!(payload, Payload::Balance { .. })).collect();
        assert_eq!(balances, [&Payload::Balance { cents: 50 }]);
        assert_eq!(sent.iter().filter(|payload| matches!(payload, Payload::Part { .. })).count(), 1);
    }

    #[test]
    fn bracelets_greet_by_a_first_name_that_fits_an_advert() {
        assert_eq!(first_name("Ana Popescu").as_str(), "Ana");
        assert_eq!(first_name("Maximilianowski").as_str(), "Maximilianow");
        assert_eq!(first_name("Ștefăniță").as_str(), "Ștefăniț");
    }
}
