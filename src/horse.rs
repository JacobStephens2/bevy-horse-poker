//! Heads-up HORSE engine: variant rotation, fixed-limit betting, a heuristic
//! AI opponent, and split-pot showdowns.
//!
//! HORSE rotates one hand at a time through:
//!   H  Texas Hold'em        (high)
//!   O  Omaha Eight-or-Better (hi/lo split, 2-of-4 hole rule)
//!   R  Razz                 (lowball, no qualifier)
//!   S  Seven-Card Stud      (high)
//!   E  Stud Eight-or-Better (hi/lo split)
//!
//! Simplifications vs. a casino: heads-up only, no side pots (an all-in just
//! runs the board out), and stud "first to act" is decided by the strength of
//! the showing cards rather than the full set of tie-break rules.

use crate::audio::Sfx;
use crate::cards::{Card, fresh_deck};
use crate::eval::{
    self, HighRank, LowRank, best_high, best_high_omaha, best_low, best_low_eight,
    best_low_eight_omaha,
};
use bevy::prelude::Resource;
use rand::Rng;

pub const YOU: usize = 0;
pub const AI: usize = 1;
const START_STACK: i64 = 1000;
const SMALL_BET: i64 = 20;
const BIG_BET: i64 = 40;
const MAX_RAISES: u32 = 4;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    Holdem,
    Omaha,
    Razz,
    Stud,
    StudHiLo,
}

const ORDER: [Variant; 5] = [
    Variant::Holdem,
    Variant::Omaha,
    Variant::Razz,
    Variant::Stud,
    Variant::StudHiLo,
];

impl Variant {
    pub fn letter(self) -> &'static str {
        match self {
            Variant::Holdem => "H",
            Variant::Omaha => "O",
            Variant::Razz => "R",
            Variant::Stud => "S",
            Variant::StudHiLo => "E",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Variant::Holdem => "Texas Hold'em",
            Variant::Omaha => "Omaha Hi/Lo",
            Variant::Razz => "Razz",
            Variant::Stud => "Seven-Card Stud",
            Variant::StudHiLo => "Stud Hi/Lo",
        }
    }
    fn is_flop(self) -> bool {
        matches!(self, Variant::Holdem | Variant::Omaha)
    }
    fn is_split(self) -> bool {
        matches!(self, Variant::Omaha | Variant::StudHiLo)
    }
    fn is_low_only(self) -> bool {
        matches!(self, Variant::Razz)
    }
    fn hole_count(self) -> usize {
        match self {
            Variant::Holdem => 2,
            Variant::Omaha => 4,
            _ => 0, // stud games are dealt street by street
        }
    }
    /// Total streets (betting rounds) in this variant.
    fn streets(self) -> u32 {
        if self.is_flop() { 4 } else { 5 }
    }
}

#[derive(PartialEq, Eq, Clone, Copy)]
pub enum Phase {
    Betting,
    HandOver,
}

#[derive(Clone, Copy)]
pub enum Action {
    Fold,
    CheckCall,
    BetRaise,
}

#[derive(Resource)]
pub struct Table {
    pub variant: Variant,
    pub hand_num: u32,
    pub button: usize,
    pub stacks: [i64; 2],
    pub cards: [Vec<Card>; 2],
    pub up: [Vec<bool>; 2],
    pub board: Vec<Card>,
    deck: Vec<Card>,
    pub pot: i64,
    committed: [i64; 2],
    pub street: u32,
    pub to_act: usize,
    bet_level: i64,
    num_raises: u32,
    acted: [bool; 2],
    pub phase: Phase,
    pub message: String,
    pub showdown_lines: Vec<String>,
    pub revealed: bool,
    pub dirty: bool,
    pub pending: Vec<Sfx>,
}

impl Table {
    pub fn new() -> Self {
        let mut t = Table {
            variant: Variant::Holdem,
            hand_num: 0,
            button: 0,
            stacks: [START_STACK, START_STACK],
            cards: [Vec::new(), Vec::new()],
            up: [Vec::new(), Vec::new()],
            board: Vec::new(),
            deck: Vec::new(),
            pot: 0,
            committed: [0, 0],
            street: 0,
            to_act: 0,
            bet_level: SMALL_BET,
            num_raises: 0,
            acted: [false, false],
            phase: Phase::HandOver,
            message: String::new(),
            showdown_lines: Vec::new(),
            revealed: false,
            dirty: true,
            pending: Vec::new(),
        };
        t.start_hand();
        t
    }

    // -----------------------------------------------------------------
    // Hand setup
    // -----------------------------------------------------------------

    pub fn start_hand(&mut self) {
        // Rebuy a busted player so the session can keep going.
        for s in &mut self.stacks {
            if *s < BIG_BET {
                *s = START_STACK;
            }
        }

        self.hand_num += 1;
        self.variant = ORDER[((self.hand_num - 1) % 5) as usize];
        self.button = ((self.hand_num - 1) % 2) as usize;
        self.deck = fresh_deck();
        self.cards = [Vec::new(), Vec::new()];
        self.up = [Vec::new(), Vec::new()];
        self.board.clear();
        self.pot = 0;
        self.committed = [0, 0];
        self.street = 0;
        self.num_raises = 0;
        self.acted = [false, false];
        self.bet_level = SMALL_BET;
        self.phase = Phase::Betting;
        self.revealed = false;
        self.showdown_lines.clear();

        if self.variant.is_flop() {
            self.deal_flop_holes();
            self.post_blinds();
        } else {
            self.deal_stud_third();
            self.post_antes_bringin();
        }
        self.dirty = true;
        self.advance_ai();
    }

    fn deal_flop_holes(&mut self) {
        let n = self.variant.hole_count();
        for _ in 0..n {
            for p in 0..2 {
                let c = self.deck.pop().unwrap();
                self.cards[p].push(c);
                self.up[p].push(false); // private hole cards
            }
        }
        self.pending.push(Sfx::Deal);
        self.message = "Pre-flop. Your move.".into();
    }

    fn post_blinds(&mut self) {
        let sb = self.button; // heads-up: button posts the small blind
        let bb = 1 - sb;
        self.commit(sb, SMALL_BET / 2);
        self.commit(bb, SMALL_BET);
        self.to_act = sb; // small blind acts first pre-flop
    }

    fn deal_stud_third(&mut self) {
        // two down, one up for each player
        for (idx, face_up) in [false, false, true].into_iter().enumerate() {
            for p in 0..2 {
                let c = self.deck.pop().unwrap();
                self.cards[p].push(c);
                self.up[p].push(face_up);
            }
            let _ = idx;
        }
        self.pending.push(Sfx::Deal);
        self.message = format!("{} — third street.", self.variant.name());
    }

    fn post_antes_bringin(&mut self) {
        let ante = (SMALL_BET / 4).max(1);
        self.commit(YOU, ante);
        self.commit(AI, ante);
        // Bring-in: lowest up-card brings in (highest for Razz).
        let up0 = self.cards[YOU][2];
        let up1 = self.cards[AI][2];
        let bring = if self.variant.is_low_only() {
            if up_key(up0) >= up_key(up1) { YOU } else { AI }
        } else if up_key(up0) <= up_key(up1) {
            YOU
        } else {
            AI
        };
        self.commit(bring, SMALL_BET / 2);
        self.to_act = 1 - bring;
    }

    fn commit(&mut self, player: usize, amount: i64) {
        let pay = amount.min(self.stacks[player]);
        self.stacks[player] -= pay;
        self.committed[player] += pay;
    }

    // -----------------------------------------------------------------
    // Betting-round queries (for the UI)
    // -----------------------------------------------------------------

    pub fn to_call(&self, player: usize) -> i64 {
        (self.committed[1 - player] - self.committed[player]).max(0)
    }
    pub fn can_raise(&self) -> bool {
        self.num_raises < MAX_RAISES && self.stacks[self.to_act] > self.to_call(self.to_act)
    }
    pub fn current_pot(&self) -> i64 {
        self.pot + self.committed[0] + self.committed[1]
    }
    /// Human-facing label for the check/call button.
    pub fn call_label(&self) -> String {
        let tc = self.to_call(YOU);
        if tc == 0 {
            "CHECK (C)".into()
        } else {
            format!("CALL {} (C)", tc)
        }
    }
    /// Human-facing label for the bet/raise button.
    pub fn raise_label(&self) -> String {
        if self.committed[0] == self.committed[1] {
            format!("BET {} (B)", self.bet_level)
        } else {
            format!("RAISE {} (B)", self.bet_level)
        }
    }

    // -----------------------------------------------------------------
    // Applying an action
    // -----------------------------------------------------------------

    pub fn human_action(&mut self, action: Action) {
        if self.phase != Phase::Betting || self.to_act != YOU {
            return;
        }
        self.apply(action);
        self.advance_ai();
    }

    fn apply(&mut self, action: Action) {
        let p = self.to_act;
        match action {
            Action::Fold => {
                self.pending.push(Sfx::Fold);
                self.end_by_fold(p);
                return;
            }
            Action::CheckCall => {
                let tc = self.to_call(p);
                if tc == 0 {
                    self.pending.push(Sfx::Check);
                } else {
                    self.commit(p, tc);
                    self.pending.push(Sfx::Chip);
                }
                self.acted[p] = true;
            }
            Action::BetRaise => {
                if !self.can_raise() {
                    // fall back to a call if a raise isn't legal
                    return self.apply(Action::CheckCall);
                }
                let tc = self.to_call(p);
                self.commit(p, tc + self.bet_level);
                self.num_raises += 1;
                self.acted = [false, false];
                self.acted[p] = true;
                self.pending.push(Sfx::Chip);
            }
        }

        self.to_act = 1 - p;
        // Round closes once both have acted and the bets are level.
        if self.acted[0] && self.acted[1] && self.committed[0] == self.committed[1] {
            self.close_street();
        } else if self.stacks[p] == 0 && self.committed[0] == self.committed[1] {
            // caller is all-in and matched — run it out
            self.run_out();
        }
        self.dirty = true;
    }

    fn end_by_fold(&mut self, folder: usize) {
        let winner = 1 - folder;
        let total = self.current_pot();
        self.stacks[winner] += total;
        self.committed = [0, 0];
        self.pot = 0;
        self.revealed = false;
        let who = if winner == YOU { "You win" } else { "Riley wins" };
        self.message = format!("{} folds. {} the {} pot.", name(folder), who, total);
        self.pending
            .push(if winner == YOU { Sfx::Win } else { Sfx::Lose });
        self.phase = Phase::HandOver;
        self.dirty = true;
    }

    /// Collect the street's bets and move to the next street (or showdown).
    fn close_street(&mut self) {
        self.pot += self.committed[0] + self.committed[1];
        self.committed = [0, 0];
        self.acted = [false, false];
        self.num_raises = 0;

        if self.street + 1 >= self.variant.streets() {
            self.showdown();
            return;
        }
        self.street += 1;
        self.bet_level = if self.big_bet_street() { BIG_BET } else { SMALL_BET };
        self.deal_street();
        self.to_act = self.first_to_act();
    }

    fn big_bet_street(&self) -> bool {
        if self.variant.is_flop() {
            self.street >= 2 // turn & river
        } else {
            self.street >= 2 // fifth street onward
        }
    }

    fn deal_street(&mut self) {
        if self.variant.is_flop() {
            match self.street {
                1 => {
                    for _ in 0..3 {
                        let c = self.deck.pop().unwrap();
                        self.board.push(c);
                    }
                    self.message = "Flop.".into();
                }
                2 => {
                    let c = self.deck.pop().unwrap();
                    self.board.push(c);
                    self.message = "Turn.".into();
                }
                3 => {
                    let c = self.deck.pop().unwrap();
                    self.board.push(c);
                    self.message = "River.".into();
                }
                _ => {}
            }
        } else {
            // streets 1,2,3 deal an up-card; street 4 (seventh) deals down
            let face_up = self.street != 4;
            for p in 0..2 {
                let c = self.deck.pop().unwrap();
                self.cards[p].push(c);
                self.up[p].push(face_up);
            }
            let names = ["", "fourth", "fifth", "sixth", "seventh"];
            self.message = format!("{} street.", names[self.street as usize]);
        }
        self.pending.push(Sfx::Deal);
    }

    fn first_to_act(&self) -> usize {
        if self.variant.is_flop() {
            1 - self.button // non-button acts first after the flop
        } else {
            // Strongest board showing acts first (lowest for Razz).
            let s0 = self.show_strength(YOU);
            let s1 = self.show_strength(AI);
            if self.variant.is_low_only() {
                if s0 <= s1 { YOU } else { AI }
            } else if s0 >= s1 {
                YOU
            } else {
                AI
            }
        }
    }

    fn up_cards(&self, p: usize) -> Vec<Card> {
        self.cards[p]
            .iter()
            .zip(&self.up[p])
            .filter(|&(_, &u)| u)
            .map(|(c, _)| *c)
            .collect()
    }

    /// A rough comparable strength of a player's showing cards, used only to
    /// decide stud action order. For low games a *smaller* value is "stronger".
    fn show_strength(&self, p: usize) -> u32 {
        let up = self.up_cards(p);
        if up.len() < 5 {
            // compare by the highest (or lowest) up-card
            let mut ranks: Vec<u8> = up.iter().map(|c| c.rank).collect();
            ranks.sort_unstable();
            return ranks.iter().rev().fold(0u32, |a, &r| a * 100 + r as u32);
        }
        if self.variant.is_low_only() {
            best_low(&up).0.iter().fold(0u32, |a, &v| a * 16 + v as u32)
        } else {
            best_high(&up).0.iter().fold(0u32, |a, &v| a * 16 + v as u32)
        }
    }

    // -----------------------------------------------------------------
    // All-in run-out
    // -----------------------------------------------------------------

    fn run_out(&mut self) {
        self.pot += self.committed[0] + self.committed[1];
        self.committed = [0, 0];
        while self.street + 1 < self.variant.streets() {
            self.street += 1;
            self.deal_street();
        }
        self.showdown();
    }

    // -----------------------------------------------------------------
    // Showdown
    // -----------------------------------------------------------------

    fn showdown(&mut self) {
        self.revealed = true;
        let total = self.current_pot();
        self.committed = [0, 0];
        self.pot = 0;

        let (hi_you, hi_ai) = (self.high_hand(YOU), self.high_hand(AI));
        let lo_you = self.low_hand(YOU);
        let lo_ai = self.low_hand(AI);

        let mut lines = Vec::new();
        let mut win_you: i64 = 0;

        if self.variant.is_low_only() {
            // Razz: lowest hand wins the whole pot, no qualifier.
            let (ly, la) = (lo_you.unwrap(), lo_ai.unwrap());
            lines.push(format!("You: {} low", eval::describe_low(ly)));
            lines.push(format!("Riley: {} low", eval::describe_low(la)));
            win_you += self.award(total, ly < la, ly == la);
        } else if self.variant.is_split() {
            // Hi/Lo split (eight-or-better low qualifier).
            lines.push(format!(
                "High — You: {}, Riley: {}",
                eval::describe_high(hi_you),
                eval::describe_high(hi_ai)
            ));
            let low_exists = lo_you.is_some() || lo_ai.is_some();
            // With no qualifying low the whole pot plays for high.
            let hi_pot = if low_exists { total / 2 } else { total };
            let lo_pot = total - hi_pot;
            win_you += self.award(hi_pot, hi_you > hi_ai, hi_you == hi_ai);

            if low_exists {
                let ly = lo_you.map(eval::describe_low).unwrap_or_else(|| "none".into());
                let la = lo_ai.map(eval::describe_low).unwrap_or_else(|| "none".into());
                lines.push(format!("Low — You: {}, Riley: {}", ly, la));
                win_you += self.award_low(lo_pot, lo_you, lo_ai);
            } else {
                lines.push("Low — no qualifier".into());
            }
        } else {
            // Hold'em / Stud: high only.
            lines.push(format!("You: {}", eval::describe_high(hi_you)));
            lines.push(format!("Riley: {}", eval::describe_high(hi_ai)));
            win_you += self.award(total, hi_you > hi_ai, hi_you == hi_ai);
        }

        let summary = if win_you * 2 > total {
            "You win the pot!"
        } else if win_you == 0 {
            "Riley takes the pot."
        } else {
            "Split pot."
        };
        lines.push(summary.into());
        self.showdown_lines = lines;
        self.message = format!("Showdown — {}", summary);
        self.pending
            .push(if win_you * 2 >= total && win_you > 0 { Sfx::Win } else { Sfx::Lose });
        self.phase = Phase::HandOver;
        self.dirty = true;
    }

    /// Award `amount` for a high (or razz-low) contest. Returns chips given to YOU.
    fn award(&mut self, amount: i64, you_win: bool, tie: bool) -> i64 {
        if amount == 0 {
            return 0;
        }
        if tie {
            let half = amount / 2;
            self.stacks[YOU] += half;
            self.stacks[AI] += amount - half; // odd chip to AI
            half
        } else if you_win {
            self.stacks[YOU] += amount;
            amount
        } else {
            self.stacks[AI] += amount;
            0
        }
    }

    /// Award the low half, honoring the eight-or-better qualifier.
    fn award_low(&mut self, amount: i64, you: Option<LowRank>, ai: Option<LowRank>) -> i64 {
        match (you, ai) {
            (Some(y), Some(a)) => self.award(amount, y < a, y == a),
            (Some(_), None) => {
                self.stacks[YOU] += amount;
                amount
            }
            (None, Some(_)) => {
                self.stacks[AI] += amount;
                0
            }
            // Nobody qualifies: low half rolls to the high winner — handled by
            // the caller giving the whole pot to high, so this is unreachable.
            (None, None) => 0,
        }
    }

    fn high_hand(&self, p: usize) -> HighRank {
        if self.variant == Variant::Omaha {
            best_high_omaha(&self.cards[p], &self.board)
        } else if self.variant.is_flop() {
            let mut all = self.cards[p].clone();
            all.extend_from_slice(&self.board);
            best_high(&all)
        } else {
            best_high(&self.cards[p])
        }
    }

    fn low_hand(&self, p: usize) -> Option<LowRank> {
        match self.variant {
            Variant::Razz => Some(best_low(&self.cards[p])),
            Variant::Omaha => best_low_eight_omaha(&self.cards[p], &self.board),
            Variant::StudHiLo => best_low_eight(&self.cards[p]),
            _ => None,
        }
    }

    // -----------------------------------------------------------------
    // AI opponent
    // -----------------------------------------------------------------

    fn advance_ai(&mut self) {
        let mut guard = 0;
        while self.phase == Phase::Betting && self.to_act == AI {
            self.ai_act();
            guard += 1;
            if guard > 64 {
                break;
            }
        }
    }

    fn ai_act(&mut self) {
        let strength = self.ai_strength();
        let to_call = self.to_call(AI);
        let mut rng = rand::thread_rng();
        let noise: f32 = rng.gen_range(-0.08..0.08);
        let s = (strength + noise).clamp(0.0, 1.0);
        // Be less aggressive on the earliest streets.
        let early = if self.street == 0 { 0.1 } else { 0.0 };

        let action = if to_call == 0 {
            if self.can_raise() && (s > 0.70 + early || rng.gen_bool(0.10)) {
                Action::BetRaise
            } else {
                Action::CheckCall
            }
        } else if s > 0.80 + early && self.can_raise() && rng.gen_bool(0.8) {
            Action::BetRaise
        } else if s > 0.42 + early {
            Action::CheckCall
        } else if rng.gen_bool(0.08) {
            Action::CheckCall // occasional loose call
        } else {
            Action::Fold
        };
        self.apply(action);
    }

    /// Estimate the AI's hand strength in [0, 1] from the cards it can see.
    fn ai_strength(&self) -> f32 {
        let mut known = self.cards[AI].clone();
        if self.variant.is_flop() {
            known.extend_from_slice(&self.board);
        }
        if known.len() < 5 {
            return self.partial_strength(&known);
        }
        let high = high_strength(best_high(&known));
        if self.variant.is_low_only() {
            low_strength(best_low(&known))
        } else if self.variant.is_split() {
            high.max(0.85 * low_strength(best_low(&known)))
        } else {
            high
        }
    }

    /// Strength before five cards are out: judge by the raw card ranks.
    fn partial_strength(&self, cards: &[Card]) -> f32 {
        if self.variant.is_low_only() {
            // low games want small, unpaired cards
            let mut vals: Vec<u8> = cards.iter().map(|c| if c.rank == 14 { 1 } else { c.rank }).collect();
            vals.sort_unstable();
            let lowness = vals.iter().take(3).map(|&v| (9i32 - v as i32).max(0)).sum::<i32>() as f32;
            (lowness / 24.0).clamp(0.05, 0.95)
        } else {
            let mut ranks: Vec<u8> = cards.iter().map(|c| c.rank).collect();
            ranks.sort_unstable();
            let pair = cards.len() >= 2
                && (1..cards.len()).any(|i| {
                    (0..i).any(|j| cards[i].rank == cards[j].rank)
                });
            let high = *ranks.last().unwrap_or(&2) as f32 / 14.0;
            if pair { (0.55 + high * 0.3).min(0.95) } else { 0.2 + high * 0.35 }
        }
    }
}

fn name(p: usize) -> &'static str {
    if p == YOU { "You" } else { "Riley" }
}

/// Sort key for a single up-card (rank dominates, suit breaks ties).
fn up_key(c: Card) -> u32 {
    c.rank as u32 * 4 + c.suit.index() as u32
}

/// Map a made high hand to [0, 1].
fn high_strength(r: HighRank) -> f32 {
    let base = match r.0[0] {
        8 => 0.99,
        7 => 0.97,
        6 => 0.92,
        5 => 0.86,
        4 => 0.80,
        3 => 0.72,
        2 => 0.60,
        1 => 0.44,
        _ => 0.20,
    };
    // nudge by the top tie-break rank for the weak categories
    if r.0[0] <= 1 {
        (base + r.0[1] as f32 / 14.0 * 0.18).min(0.6)
    } else {
        base
    }
}

/// Map a low hand to [0, 1] (lower hands are stronger).
fn low_strength(r: LowRank) -> f32 {
    if r.0[0] != 0 {
        // paired: weak for a low hand
        return 0.25;
    }
    let high = r.0[1] as f32; // highest of the five low cards (1..13)
    ((10.0 - high) / 9.0).clamp(0.1, 0.99)
}
