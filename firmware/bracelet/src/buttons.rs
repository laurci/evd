use embassy_time::{Duration, Instant};
use esp_hal::gpio::Input;

const HOLD_TO_SLEEP: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Next,
    Select,
    Back,
    Sleep,
}

#[derive(Clone, Copy)]
enum Episode {
    Idle,
    Down { left: bool, right: bool, both_since: Option<Instant> },
    Spent,
}

pub struct Buttons<'d> {
    pub left: Input<'d>,
    pub right: Input<'d>,
    episode: Episode,
}

impl<'d> Buttons<'d> {
    pub fn new(left: Input<'d>, right: Input<'d>) -> Self {
        Self { left, right, episode: Episode::Idle }
    }

    pub fn held(&self) -> [bool; 2] {
        [self.left.is_low(), self.right.is_low()]
    }

    pub fn any_held(&self) -> bool {
        self.held().contains(&true)
    }

    pub fn poll(&mut self, now: Instant) -> Option<Press> {
        let [l, r] = self.held();
        let (episode, press) = match self.episode {
            Episode::Idle if l || r => (Episode::Down { left: l, right: r, both_since: (l && r).then_some(now) }, None),
            Episode::Idle => (Episode::Idle, None),
            Episode::Down { left, right, both_since } => {
                let both_since = match (l && r, both_since) {
                    (true, None) => Some(now),
                    (true, since) => since,
                    (false, _) => None,
                };
                let (left, right) = (left || l, right || r);
                if both_since.is_some_and(|since| now - since >= HOLD_TO_SLEEP) {
                    (Episode::Spent, Some(Press::Sleep))
                } else if l || r {
                    (Episode::Down { left, right, both_since }, None)
                } else {
                    let press = match (left, right) {
                        (true, true) => Press::Back,
                        (true, false) => Press::Next,
                        (false, _) => Press::Select,
                    };
                    (Episode::Idle, Some(press))
                }
            }
            Episode::Spent if l || r => (Episode::Spent, None),
            Episode::Spent => (Episode::Idle, None),
        };
        self.episode = episode;
        press
    }
}
