//! Poker hand evaluation.
//!
//! Two independent rankings are needed for HORSE:
//!   * `HighRank`  — standard high-poker ranking (Hold'em, Stud, the high half
//!                   of the split-pot games).
//!   * `LowRank`   — California / ace-to-five lowball, where the ace is the
//!                   lowest card and straights & flushes do not count. Used by
//!                   Razz (no qualifier) and the low half of the "eight or
//!                   better" split games (qualifier: five unpaired cards, all
//!                   eight-or-lower).

use crate::cards::Card;

// ---------------------------------------------------------------------------
// High ranking
// ---------------------------------------------------------------------------

/// A comparable high-hand score. Larger is stronger. Index 0 is the hand
/// category (8 = straight flush … 0 = high card); the rest are tiebreakers.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct HighRank(pub [u8; 6]);

const CAT_STRAIGHT_FLUSH: u8 = 8;
const CAT_QUADS: u8 = 7;
const CAT_FULL_HOUSE: u8 = 6;
const CAT_FLUSH: u8 = 5;
const CAT_STRAIGHT: u8 = 4;
const CAT_TRIPS: u8 = 3;
const CAT_TWO_PAIR: u8 = 2;
const CAT_PAIR: u8 = 1;
const CAT_HIGH: u8 = 0;

fn classify_high(cards: &[Card; 5]) -> HighRank {
    let mut ranks: Vec<u8> = cards.iter().map(|c| c.rank).collect();
    ranks.sort_unstable_by(|a, b| b.cmp(a));

    let flush = cards.iter().all(|c| c.suit == cards[0].suit);

    // Straight detection (with the 5-high "wheel": A-2-3-4-5).
    let mut uniq = ranks.clone();
    uniq.dedup();
    let mut straight_high = 0u8;
    if uniq.len() == 5 {
        if uniq[0] - uniq[4] == 4 {
            straight_high = uniq[0];
        } else if uniq == [14, 5, 4, 3, 2] {
            straight_high = 5;
        }
    }

    // Rank multiplicities -> groups sorted by (count, rank) descending.
    let mut count = [0u8; 15];
    for &r in &ranks {
        count[r as usize] += 1;
    }
    let mut groups: Vec<(u8, u8)> = (2..=14u8)
        .filter(|&r| count[r as usize] > 0)
        .map(|r| (count[r as usize], r))
        .collect();
    groups.sort_unstable_by(|a, b| b.cmp(a));
    let pattern: Vec<u8> = groups.iter().map(|g| g.0).collect();

    let mut key = [0u8; 6];
    let tb: Vec<u8> = groups.iter().map(|g| g.1).collect();

    let cat = if straight_high > 0 && flush {
        key[1] = straight_high;
        CAT_STRAIGHT_FLUSH
    } else if pattern == [4, 1] {
        key[1] = tb[0];
        key[2] = tb[1];
        CAT_QUADS
    } else if pattern == [3, 2] {
        key[1] = tb[0];
        key[2] = tb[1];
        CAT_FULL_HOUSE
    } else if flush {
        for (i, &r) in ranks.iter().enumerate() {
            key[i + 1] = r;
        }
        CAT_FLUSH
    } else if straight_high > 0 {
        key[1] = straight_high;
        CAT_STRAIGHT
    } else if pattern == [3, 1, 1] {
        for (i, &r) in tb.iter().enumerate() {
            key[i + 1] = r;
        }
        CAT_TRIPS
    } else if pattern == [2, 2, 1] {
        for (i, &r) in tb.iter().enumerate() {
            key[i + 1] = r;
        }
        CAT_TWO_PAIR
    } else if pattern == [2, 1, 1, 1] {
        for (i, &r) in tb.iter().enumerate() {
            key[i + 1] = r;
        }
        CAT_PAIR
    } else {
        for (i, &r) in ranks.iter().enumerate() {
            key[i + 1] = r;
        }
        CAT_HIGH
    };
    key[0] = cat;
    HighRank(key)
}

/// Best 5-card high hand from any 5..=7 cards.
pub fn best_high(cards: &[Card]) -> HighRank {
    let mut best: Option<HighRank> = None;
    for combo in combos(cards.len(), 5) {
        let five = [
            cards[combo[0]],
            cards[combo[1]],
            cards[combo[2]],
            cards[combo[3]],
            cards[combo[4]],
        ];
        let r = classify_high(&five);
        if best.is_none_or(|b| r > b) {
            best = Some(r);
        }
    }
    best.expect("need at least 5 cards")
}

/// Best high hand under the Omaha rule: exactly two hole cards + three board.
pub fn best_high_omaha(hole: &[Card], board: &[Card]) -> HighRank {
    let mut best: Option<HighRank> = None;
    for h in combos(hole.len(), 2) {
        for b in combos(board.len(), 3) {
            let five = [hole[h[0]], hole[h[1]], board[b[0]], board[b[1]], board[b[2]]];
            let r = classify_high(&five);
            if best.is_none_or(|x| r > x) {
                best = Some(r);
            }
        }
    }
    best.expect("need 2 hole + 3 board")
}

pub fn describe_high(r: HighRank) -> &'static str {
    match r.0[0] {
        CAT_STRAIGHT_FLUSH => "straight flush",
        CAT_QUADS => "four of a kind",
        CAT_FULL_HOUSE => "full house",
        CAT_FLUSH => "flush",
        CAT_STRAIGHT => "straight",
        CAT_TRIPS => "three of a kind",
        CAT_TWO_PAIR => "two pair",
        CAT_PAIR => "a pair",
        _ => "high card",
    }
}

// ---------------------------------------------------------------------------
// Low ranking (ace-to-five)
// ---------------------------------------------------------------------------

/// A comparable low-hand score. *Smaller is a better (lower) hand.* Index 0 is
/// the pair-structure class (0 = five distinct ranks, the best); the rest are
/// the five card values sorted high-to-low (ace counts as 1).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct LowRank(pub [u8; 6]);

fn low_value(rank: u8) -> u8 {
    if rank == 14 { 1 } else { rank }
}

fn classify_low(cards: &[Card; 5]) -> LowRank {
    let mut vals: Vec<u8> = cards.iter().map(|c| low_value(c.rank)).collect();
    vals.sort_unstable_by(|a, b| b.cmp(a)); // high to low

    let mut count = [0u8; 15];
    for &v in &vals {
        count[v as usize] += 1;
    }
    // class: how paired the hand is (more/heavier pairs = worse low).
    let mut pattern: Vec<u8> = (1..=14u8)
        .filter(|&v| count[v as usize] > 0)
        .map(|v| count[v as usize])
        .collect();
    pattern.sort_unstable_by(|a, b| b.cmp(a));
    let class = match pattern.as_slice() {
        [1, 1, 1, 1, 1] => 0,
        [2, 1, 1, 1] => 1,
        [2, 2, 1] => 2,
        [3, 1, 1] => 3,
        [3, 2] => 4,
        [4, 1] => 5,
        _ => 6,
    };

    let mut key = [0u8; 6];
    key[0] = class;
    for (i, &v) in vals.iter().enumerate() {
        key[i + 1] = v;
    }
    LowRank(key)
}

/// Best (lowest) hand from 5..=7 cards, ignoring any qualifier. Used by Razz.
pub fn best_low(cards: &[Card]) -> LowRank {
    let mut best: Option<LowRank> = None;
    for combo in combos(cards.len(), 5) {
        let five = [
            cards[combo[0]],
            cards[combo[1]],
            cards[combo[2]],
            cards[combo[3]],
            cards[combo[4]],
        ];
        let r = classify_low(&five);
        if best.is_none_or(|b| r < b) {
            best = Some(r);
        }
    }
    best.expect("need at least 5 cards")
}

/// `true` if a low hand qualifies for "eight or better": five distinct ranks,
/// all eight-or-lower.
pub fn qualifies_eight(r: LowRank) -> bool {
    r.0[0] == 0 && r.0[1] <= 8
}

/// Best qualifying eight-or-better low from 5..=7 cards, or `None`.
pub fn best_low_eight(cards: &[Card]) -> Option<LowRank> {
    let r = best_low(cards);
    qualifies_eight(r).then_some(r)
}

/// Best qualifying low under the Omaha rule (2 hole + 3 board), or `None`.
pub fn best_low_eight_omaha(hole: &[Card], board: &[Card]) -> Option<LowRank> {
    let mut best: Option<LowRank> = None;
    for h in combos(hole.len(), 2) {
        for b in combos(board.len(), 3) {
            let five = [hole[h[0]], hole[h[1]], board[b[0]], board[b[1]], board[b[2]]];
            let r = classify_low(&five);
            if qualifies_eight(r) && best.is_none_or(|x| r < x) {
                best = Some(r);
            }
        }
    }
    best
}

/// "8-6-4-3-2" style description of the five low cards.
pub fn describe_low(r: LowRank) -> String {
    let label = |v: u8| -> String {
        match v {
            1 => "A".to_string(),
            n => n.to_string(),
        }
    };
    let parts: Vec<String> = r.0[1..].iter().map(|&v| label(v)).collect();
    parts.join("-")
}

// ---------------------------------------------------------------------------
// Combination helper
// ---------------------------------------------------------------------------

/// All k-of-n index combinations (n is small: at most 7).
fn combos(n: usize, k: usize) -> Vec<Vec<usize>> {
    let mut out = Vec::new();
    let mut idx: Vec<usize> = (0..k).collect();
    if k > n {
        return out;
    }
    loop {
        out.push(idx.clone());
        // advance like an odometer
        let mut i = k;
        loop {
            if i == 0 {
                return out;
            }
            i -= 1;
            if idx[i] != i + n - k {
                break;
            }
        }
        idx[i] += 1;
        for j in i + 1..k {
            idx[j] = idx[j - 1] + 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::Card;
    use crate::cards::Suit::{Clubs as C, Diamonds as D, Hearts as H, Spades as S};

    fn c(rank: u8, suit: crate::cards::Suit) -> Card {
        Card { rank, suit }
    }

    #[test]
    fn flush_beats_straight() {
        let flush = [c(2, S), c(5, S), c(9, S), c(11, S), c(14, S)];
        let straight = [c(6, S), c(7, H), c(8, D), c(9, C), c(10, S)];
        assert!(classify_high(&flush) > classify_high(&straight));
    }

    #[test]
    fn wheel_is_five_high_straight() {
        let wheel = [c(14, S), c(2, H), c(3, D), c(4, C), c(5, S)];
        let r = classify_high(&wheel);
        assert_eq!(r.0[0], CAT_STRAIGHT);
        assert_eq!(r.0[1], 5);
    }

    #[test]
    fn best_low_is_wheel() {
        // A-2-3-4-5 is the nut low.
        let cards = [c(14, S), c(2, H), c(3, D), c(4, C), c(5, S), c(13, H), c(13, D)];
        let lo = best_low(&cards);
        assert_eq!(lo.0[0], 0); // no pair
        assert_eq!(&lo.0[1..], &[5, 4, 3, 2, 1]);
        assert!(qualifies_eight(lo));
    }

    #[test]
    fn nine_low_does_not_qualify_eight() {
        let cards = [c(9, S), c(7, H), c(6, D), c(4, C), c(2, S)];
        assert!(!qualifies_eight(classify_low(&cards)));
    }

    #[test]
    fn lower_low_wins() {
        let eight = classify_low(&[c(8, S), c(6, H), c(4, D), c(3, C), c(2, S)]);
        let seven = classify_low(&[c(7, S), c(6, H), c(4, D), c(3, C), c(2, S)]);
        assert!(seven < eight);
    }
}
