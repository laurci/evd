use core::cmp::Ordering;

use heapless::Vec;

pub const BET: u16 = 10;
pub const STAKE: u16 = 100;
const MAX_CARDS: usize = 11;
const DEALER_STANDS: u8 = 17;
const RANKS: [&str; 13] = ["A", "2", "3", "4", "5", "6", "7", "8", "9", "10", "J", "Q", "K"];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Suit {
    Hearts,
    Diamonds,
    Clubs,
    Spades,
}

impl Suit {
    pub const fn is_red(self) -> bool {
        matches!(self, Self::Hearts | Self::Diamonds)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Card {
    rank: u8,
    pub suit: Suit,
}

impl Card {
    pub fn drawn(random: u32) -> Self {
        let suit = match (random / 13) % 4 {
            0 => Suit::Hearts,
            1 => Suit::Diamonds,
            2 => Suit::Clubs,
            _ => Suit::Spades,
        };
        Self { rank: (random % 13) as u8, suit }
    }

    pub fn label(self) -> &'static str {
        RANKS[usize::from(self.rank)]
    }

    const fn points(self) -> u8 {
        match self.rank {
            0 => 1,
            rank @ 1..=9 => rank + 1,
            _ => 10,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Default)]
pub struct Hand(Vec<Card, MAX_CARDS>);

impl Hand {
    pub fn cards(&self) -> &[Card] {
        &self.0
    }

    pub fn total(&self) -> u8 {
        let hard: u8 = self.0.iter().map(|card| card.points()).sum();
        let has_ace = self.0.iter().any(|card| card.rank == 0);
        if has_ace && hard + 10 <= 21 { hard + 10 } else { hard }
    }

    fn is_blackjack(&self) -> bool {
        self.0.len() == 2 && self.total() == 21
    }

    fn take(&mut self, card: Card) {
        let _room = self.0.push(card);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Blackjack,
    Won,
    Push,
    Lost,
    Bust,
}

impl Outcome {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Blackjack => "Blackjack!",
            Self::Won => "You win",
            Self::Push => "Push",
            Self::Lost => "Dealer wins",
            Self::Bust => "Bust",
        }
    }

    pub const fn chips(self) -> i32 {
        match self {
            Self::Blackjack => BET as i32 * 3 / 2,
            Self::Won => BET as i32,
            Self::Push => 0,
            Self::Lost | Self::Bust => -(BET as i32),
        }
    }

    const fn is_win(self) -> bool {
        matches!(self, Self::Blackjack | Self::Won)
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Table {
    pub player: Hand,
    pub dealer: Hand,
}

impl Table {
    fn deal(draw: &mut impl FnMut() -> Card) -> (Game, Option<Outcome>) {
        let mut table = Self { player: Hand::default(), dealer: Hand::default() };
        for _ in 0..2 {
            table.player.take(draw());
            table.dealer.take(draw());
        }
        let outcome = match (table.player.is_blackjack(), table.dealer.is_blackjack()) {
            (true, true) => Outcome::Push,
            (true, false) => Outcome::Blackjack,
            (false, true) => Outcome::Lost,
            (false, false) => return (Game::Playing(table), None),
        };
        (Game::Over(table, outcome), Some(outcome))
    }

    fn finish(mut self, draw: &mut impl FnMut() -> Card) -> (Game, Option<Outcome>) {
        while self.dealer.total() < DEALER_STANDS {
            self.dealer.take(draw());
        }
        let (mine, theirs) = (self.player.total(), self.dealer.total());
        let outcome = match (theirs > 21, mine.cmp(&theirs)) {
            (true, _) | (false, Ordering::Greater) => Outcome::Won,
            (false, Ordering::Equal) => Outcome::Push,
            (false, Ordering::Less) => Outcome::Lost,
        };
        (Game::Over(self, outcome), Some(outcome))
    }
}

#[derive(Clone, Copy)]
pub enum Move {
    Hit,
    Stand,
}

#[derive(Clone, PartialEq, Eq)]
pub enum Game {
    Idle,
    Playing(Table),
    Over(Table, Outcome),
}

impl Game {
    pub fn play(&mut self, wanted: Move, draw: &mut impl FnMut() -> Card) -> Option<Outcome> {
        let (game, outcome) = match (core::mem::replace(self, Self::Idle), wanted) {
            (Self::Playing(mut table), Move::Hit) => {
                table.player.take(draw());
                match table.player.total() {
                    22.. => (Self::Over(table, Outcome::Bust), Some(Outcome::Bust)),
                    21 => table.finish(draw),
                    _ => (Self::Playing(table), None),
                }
            }
            (Self::Playing(table), Move::Stand) => table.finish(draw),
            (Self::Idle | Self::Over(..), _) => Table::deal(draw),
        };
        *self = game;
        outcome
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Score {
    pub won: u16,
    pub played: u16,
    pub chips: u16,
}

impl Score {
    pub const FRESH: Self = Self { won: 0, played: 0, chips: STAKE };

    pub fn settle(&mut self, outcome: Outcome) {
        self.played = self.played.saturating_add(1);
        self.won = self.won.saturating_add(u16::from(outcome.is_win()));
        self.chips = u16::try_from((i32::from(self.chips) + outcome.chips()).max(0)).unwrap_or(u16::MAX);
    }

    pub const fn is_broke(&self) -> bool {
        self.chips < BET
    }
}
