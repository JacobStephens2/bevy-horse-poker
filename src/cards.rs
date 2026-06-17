//! Card model and deck shared by every HORSE variant.

use rand::seq::SliceRandom;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Suit {
    Spades,
    Hearts,
    Diamonds,
    Clubs,
}

impl Suit {
    pub fn symbol(self) -> &'static str {
        match self {
            Suit::Spades => "\u{2660}",   // ♠
            Suit::Hearts => "\u{2665}",   // ♥
            Suit::Diamonds => "\u{2666}", // ♦
            Suit::Clubs => "\u{2663}",    // ♣
        }
    }

    pub fn is_red(self) -> bool {
        matches!(self, Suit::Hearts | Suit::Diamonds)
    }

    pub fn index(self) -> u8 {
        match self {
            Suit::Spades => 0,
            Suit::Hearts => 1,
            Suit::Diamonds => 2,
            Suit::Clubs => 3,
        }
    }
}

/// A playing card. `rank` is 2..=14 with 14 == Ace (aces play low in the
/// lowball variants, which the evaluator handles separately).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Card {
    pub rank: u8,
    pub suit: Suit,
}

impl Card {
    pub fn rank_label(self) -> &'static str {
        match self.rank {
            2 => "2",
            3 => "3",
            4 => "4",
            5 => "5",
            6 => "6",
            7 => "7",
            8 => "8",
            9 => "9",
            10 => "10",
            11 => "J",
            12 => "Q",
            13 => "K",
            14 => "A",
            _ => "?",
        }
    }

    pub fn label(self) -> String {
        format!("{}{}", self.rank_label(), self.suit.symbol())
    }
}

/// A freshly shuffled 52-card deck.
pub fn fresh_deck() -> Vec<Card> {
    let suits = [Suit::Spades, Suit::Hearts, Suit::Diamonds, Suit::Clubs];
    let mut deck = Vec::with_capacity(52);
    for suit in suits {
        for rank in 2..=14u8 {
            deck.push(Card { rank, suit });
        }
    }
    deck.shuffle(&mut rand::thread_rng());
    deck
}
