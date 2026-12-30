//! Multi-player HORSE engine: variant rotation, fixed-limit betting, heuristic
//! AI opponents, and split-pot showdowns.
//!
//! HORSE rotates one hand at a time through:
//!   H  Texas Hold'em        (high)
//!   O  Omaha Eight-or-Better (hi/lo split, 2-of-4 hole rule)
//!   R  Razz                 (lowball, no qualifier)
//!   S  Seven-Card Stud      (high)
//!   E  Stud Eight-or-Better (hi/lo split)
//!
//! You (seat 0) play against two AI opponents (Riley, Morgan). Betting is
//! fixed-limit. Simplifications vs. a casino: no side pots (an all-in just runs
//! the board out and the best hand takes the whole pot), and stud "first to
//! act" is decided by the strength of the showing cards.

use crate::audio::Sfx;
use crate::cards::{Card, fresh_deck};
use crate::eval::{
    self, HighRank, LowRank, best_high, best_high_omaha, best_low, best_low_eight,
    best_low_eight_omaha,
};
use bevy::prelude::Resource;
use rand::Rng;

pub const YOU: usize = 0;
pub const PLAYERS: usize = 3;
pub const NAMES: [&str; PLAYERS] = ["You", "Riley", "Morgan"];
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
    pub stacks: Vec<i64>,
    pub cards: Vec<Vec<Card>>,
    pub up: Vec<Vec<bool>>,
    pub folded: Vec<bool>,
    pub board: Vec<Card>,
    deck: Vec<Card>,
    pub pot: i64,
    committed: Vec<i64>,
    acted: Vec<bool>,
    pub street: u32,
    pub to_act: usize,
    bet_level: i64,
    num_raises: u32,
    pub phase: Phase,
    pub message: String,
    pub showdown_lines: Vec<String>,
    pub revealed: bool,
    pub dirty: bool,
    pub pending: Vec<Sfx>,
    notes: Vec<String>,
}

impl Table {
    pub fn new() -> Self {
        let mut t = Table {
            variant: Variant::Holdem,
            hand_num: 0,
            button: 0,
            stacks: vec![START_STACK; PLAYERS],
            cards: vec![Vec::new(); PLAYERS],
            up: vec![Vec::new(); PLAYERS],
            folded: vec![false; PLAYERS],
            board: Vec::new(),
            deck: Vec::new(),
            pot: 0,
            committed: vec![0; PLAYERS],
            acted: vec![false; PLAYERS],
            street: 0,
            to_act: 0,
            bet_level: SMALL_BET,
            num_raises: 0,
            phase: Phase::HandOver,
            message: String::new(),
            showdown_lines: Vec::new(),
            revealed: false,
            dirty: true,
            pending: Vec::new(),
            notes: Vec::new(),
        };
        t.start_hand();
        t
    }

    fn n(&self) -> usize {
        self.stacks.len()
    }
    fn all_in(&self, p: usize) -> bool {
        self.stacks[p] == 0
    }
    fn non_folded(&self) -> Vec<usize> {
        (0..self.n()).filter(|&i| !self.folded[i]).collect()
    }
    fn active(&self) -> Vec<usize> {
        (0..self.n())
            .filter(|&i| !self.folded[i] && !self.all_in(i))
            .collect()
    }
    /// Next seat (cyclic) that is still in the hand and able to act.
    fn next_active(&self, from: usize) -> usize {
        let n = self.n();
        for step in 1..=n {
            let s = (from + step) % n;
            if !self.folded[s] && !self.all_in(s) {
                return s;
            }
        }
        from
    }
    /// First seat at-or-after `seat` (cyclic) able to act.
    fn first_active_from(&self, seat: usize) -> usize {
        let n = self.n();
        for step in 0..n {
            let s = (seat + step) % n;
            if !self.folded[s] && !self.all_in(s) {
                return s;
            }
        }
        seat
    }
    fn current_bet(&self) -> i64 {
        self.committed.iter().copied().max().unwrap_or(0)
    }

    // -----------------------------------------------------------------
    // Hand setup
    // -----------------------------------------------------------------

    pub fn start_hand(&mut self) {
        for s in &mut self.stacks {
            if *s < BIG_BET {
                *s = START_STACK; // rebuy a busted player
            }
        }

        self.hand_num += 1;
        self.variant = ORDER[((self.hand_num - 1) % 5) as usize];
        self.button = ((self.hand_num - 1) as usize) % self.n();
        self.deck = fresh_deck();
        self.cards = vec![Vec::new(); self.n()];
        self.up = vec![Vec::new(); self.n()];
        self.folded = vec![false; self.n()];
        self.board.clear();
        self.pot = 0;
        self.committed = vec![0; self.n()];
        self.acted = vec![false; self.n()];
        self.street = 0;
        self.num_raises = 0;
        self.bet_level = SMALL_BET;
        self.phase = Phase::Betting;
        self.revealed = false;
        self.showdown_lines.clear();
        self.notes.clear();

        if self.variant.is_flop() {
            self.note(format!("Hand {} — {}", self.hand_num, self.variant.name()));
            self.deal_flop_holes();
            self.post_blinds();
        } else {
            self.note(format!("Hand {} — {}", self.hand_num, self.variant.name()));
            self.deal_stud_third();
            self.post_antes_bringin();
        }
        self.dirty = true;
        self.advance_ai();
        self.refresh_message();
    }

    fn deal_flop_holes(&mut self) {
        let n = self.variant.hole_count();
        for _ in 0..n {
            for p in 0..self.n() {
                let c = self.deck.pop().unwrap();
                self.cards[p].push(c);
                self.up[p].push(false);
            }
        }
        self.pending.push(Sfx::Deal);
    }

    fn post_blinds(&mut self) {
        let sb = (self.button + 1) % self.n();
        let bb = (self.button + 2) % self.n();
        self.commit(sb, SMALL_BET / 2);
        self.commit(bb, SMALL_BET);
        self.to_act = self.first_active_from((bb + 1) % self.n());
    }

    fn deal_stud_third(&mut self) {
        for face_up in [false, false, true] {
            for p in 0..self.n() {
                let c = self.deck.pop().unwrap();
                self.cards[p].push(c);
                self.up[p].push(face_up);
            }
        }
        self.pending.push(Sfx::Deal);
    }

    fn post_antes_bringin(&mut self) {
        let ante = (SMALL_BET / 4).max(1);
        for p in 0..self.n() {
            self.commit(p, ante);
        }
        // Bring-in: lowest up-card (highest for Razz).
        let low = self.variant.is_low_only();
        let mut bring = 0usize;
        for p in 1..self.n() {
            let better = if low {
                up_key(self.cards[p][2]) > up_key(self.cards[bring][2])
            } else {
                up_key(self.cards[p][2]) < up_key(self.cards[bring][2])
            };
            if better {
                bring = p;
            }
        }
        self.commit(bring, SMALL_BET / 2);
        self.note(format!("{} bring{} in", NAMES[bring], verb_s(bring)));
        self.to_act = self.first_active_from((bring + 1) % self.n());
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
        (self.current_bet() - self.committed[player]).max(0)
    }
    pub fn can_raise(&self) -> bool {
        self.num_raises < MAX_RAISES && self.stacks[self.to_act] > self.to_call(self.to_act)
    }
    pub fn current_pot(&self) -> i64 {
        self.pot + self.committed.iter().sum::<i64>()
    }
    pub fn call_label(&self) -> String {
        let tc = self.to_call(YOU);
        if tc == 0 {
            "CHECK (C)".into()
        } else {
            format!("CALL {} (C)", tc)
        }
    }
    pub fn raise_label(&self) -> String {
        if self.to_call(self.to_act) == 0 && self.current_bet() == 0 {
            format!("BET {} (B)", self.bet_level)
        } else {
            format!("RAISE {} (B)", self.current_bet() + self.bet_level)
        }
    }

    // -----------------------------------------------------------------
    // Applying an action
    // -----------------------------------------------------------------

    pub fn human_action(&mut self, action: Action) {
        if self.phase != Phase::Betting || self.to_act != YOU {
            return;
        }
        self.notes.clear();
        self.apply(action);
        self.advance_ai();
        self.refresh_message();
        self.dirty = true;
    }

    fn apply(&mut self, action: Action) {
        let p = self.to_act;
        match action {
            Action::Fold => {
                self.folded[p] = true;
                self.acted[p] = true;
                self.note(format!("{} fold{}", NAMES[p], verb_s(p)));
                self.pending.push(Sfx::Fold);
                if self.non_folded().len() <= 1 {
                    self.end_by_fold();
                    return;
                }
            }
            Action::CheckCall => {
                let tc = self.to_call(p);
                if tc == 0 {
                    self.note(format!("{} check{}", NAMES[p], verb_s(p)));
                    self.pending.push(Sfx::Check);
                } else {
                    self.commit(p, tc);
                    self.note(format!("{} call{} {}", NAMES[p], verb_s(p), tc));
                    self.pending.push(Sfx::Chip);
                }
                self.acted[p] = true;
            }
            Action::BetRaise => {
                if !self.can_raise() {
                    return self.apply(Action::CheckCall);
                }
                let tc = self.to_call(p);
                let raising = self.current_bet() > 0;
                self.commit(p, tc + self.bet_level);
                let new_bet = self.committed[p];
                if raising {
                    self.note(format!("{} raise{} to {}", NAMES[p], verb_s(p), new_bet));
                } else {
                    self.note(format!("{} bet{} {}", NAMES[p], verb_s(p), new_bet));
                }
                self.num_raises += 1;
                // everyone else still in must respond
                for i in 0..self.n() {
                    if i != p && !self.folded[i] && !self.all_in(i) {
                        self.acted[i] = false;
                    }
                }
                self.acted[p] = true;
                self.pending.push(Sfx::Chip);
            }
        }

        if self.betting_complete() {
            self.close_street();
        } else {
            self.to_act = self.next_active(p);
        }
        self.dirty = true;
    }

    /// The current betting round is over once every player still able to act
    /// has acted and matched the current bet.
    fn betting_complete(&self) -> bool {
        self.active()
            .iter()
            .all(|&i| self.acted[i] && self.committed[i] == self.current_bet())
    }

    fn end_by_fold(&mut self) {
        let winner = self.non_folded()[0];
        let total = self.current_pot();
        self.stacks[winner] += total;
        self.committed = vec![0; self.n()];
        self.pot = 0;
        self.revealed = false;
        self.message = format!("{} win{} the {} pot (everyone folded).", NAMES[winner], verb_s(winner), total);
        self.end_sound(winner == YOU);
        self.phase = Phase::HandOver;
        self.dirty = true;
    }

    /// The hand's closing sound. After you fold, you only hear the pot being raked in.
    fn end_sound(&mut self, you_won: bool) {
        self.pending.push(if you_won {
            Sfx::Win
        } else if self.folded[YOU] {
            Sfx::Chip
        } else {
            Sfx::Lose
        });
    }

    /// Collect the street's bets and advance to the next street (or showdown),
    /// auto-running the remaining streets when too few players can still act.
    fn close_street(&mut self) {
        self.pot += self.committed.iter().sum::<i64>();
        self.committed = vec![0; self.n()];
        for a in &mut self.acted {
            *a = false;
        }
        self.num_raises = 0;

        loop {
            if self.street + 1 >= self.variant.streets() {
                self.showdown();
                return;
            }
            self.street += 1;
            self.bet_level = if self.big_bet_street() { BIG_BET } else { SMALL_BET };
            self.deal_street();
            if self.active().len() >= 2 {
                self.to_act = self.first_to_act_seat();
                return;
            }
            // Not enough players can act — keep dealing toward showdown.
        }
    }

    fn big_bet_street(&self) -> bool {
        self.street >= 2
    }

    fn deal_street(&mut self) {
        if self.variant.is_flop() {
            match self.street {
                1 => {
                    for _ in 0..3 {
                        let c = self.deck.pop().unwrap();
                        self.board.push(c);
                    }
                    self.note("— Flop —".into());
                }
                2 => {
                    let c = self.deck.pop().unwrap();
                    self.board.push(c);
                    self.note("— Turn —".into());
                }
                3 => {
                    let c = self.deck.pop().unwrap();
                    self.board.push(c);
                    self.note("— River —".into());
                }
                _ => {}
            }
        } else {
            let face_up = self.street != 4; // seventh street is dealt down
            for p in 0..self.n() {
                if self.folded[p] {
                    continue;
                }
                let c = self.deck.pop().unwrap();
                self.cards[p].push(c);
                self.up[p].push(face_up);
            }
            let names = ["", "Fourth", "Fifth", "Sixth", "Seventh"];
            self.note(format!("— {} street —", names[self.street as usize]));
        }
        self.pending.push(Sfx::Deal);
    }

    fn first_to_act_seat(&self) -> usize {
        if self.variant.is_flop() {
            self.first_active_from((self.button + 1) % self.n())
        } else {
            // Strongest board showing acts first (lowest for Razz).
            let low = self.variant.is_low_only();
            let nf = self.non_folded();
            let mut best = nf[0];
            for &p in &nf[1..] {
                let stronger = if low {
                    self.show_strength(p) < self.show_strength(best)
                } else {
                    self.show_strength(p) > self.show_strength(best)
                };
                if stronger {
                    best = p;
                }
            }
            self.first_active_from(best)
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

    /// Rough comparable strength of a player's showing cards (stud action order).
    fn show_strength(&self, p: usize) -> u32 {
        let up = self.up_cards(p);
        if up.len() < 5 {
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
    // Showdown
    // -----------------------------------------------------------------

    fn showdown(&mut self) {
        self.revealed = true;
        let total = self.current_pot();
        self.committed = vec![0; self.n()];
        self.pot = 0;
        let before = self.stacks[YOU];
        let contenders = self.non_folded();

        let mut lines = Vec::new();
        for &p in &contenders {
            lines.push(self.describe_hand(p));
        }

        if self.variant.is_low_only() {
            let winners = self.best_low_winners(&contenders, false);
            self.award_split(total, &winners);
            lines.push(win_line("Low", &winners, total));
        } else if self.variant.is_split() {
            let low_winners = self.best_low_winners(&contenders, true);
            let hi_pot = if low_winners.is_empty() { total } else { total / 2 };
            let lo_pot = total - hi_pot;
            let hi_winners = self.best_high_winners(&contenders);
            self.award_split(hi_pot, &hi_winners);
            lines.push(win_line("High", &hi_winners, hi_pot));
            if !low_winners.is_empty() {
                self.award_split(lo_pot, &low_winners);
                lines.push(win_line("Low", &low_winners, lo_pot));
            } else {
                lines.push("Low — no qualifier".into());
            }
        } else {
            let winners = self.best_high_winners(&contenders);
            self.award_split(total, &winners);
            lines.push(win_line("Pot", &winners, total));
        }

        let net = self.stacks[YOU] - before;
        self.showdown_lines = lines;
        self.message = if net > 0 {
            "Showdown — you win!".into()
        } else {
            "Showdown.".into()
        };
        self.end_sound(net > 0);
        self.phase = Phase::HandOver;
        self.dirty = true;
    }

    fn award_split(&mut self, amount: i64, winners: &[usize]) {
        if amount == 0 || winners.is_empty() {
            return;
        }
        let share = amount / winners.len() as i64;
        let mut remainder = amount - share * winners.len() as i64;
        for &w in winners {
            self.stacks[w] += share;
            if remainder > 0 {
                self.stacks[w] += 1; // distribute odd chips
                remainder -= 1;
            }
        }
    }

    fn best_high_winners(&self, seats: &[usize]) -> Vec<usize> {
        let mut best: Option<HighRank> = None;
        let mut winners = Vec::new();
        for &p in seats {
            let r = self.high_hand(p);
            match best {
                None => {
                    best = Some(r);
                    winners = vec![p];
                }
                Some(b) if r > b => {
                    best = Some(r);
                    winners = vec![p];
                }
                Some(b) if r == b => winners.push(p),
                _ => {}
            }
        }
        winners
    }

    fn best_low_winners(&self, seats: &[usize], qualifier: bool) -> Vec<usize> {
        let mut best: Option<LowRank> = None;
        let mut winners = Vec::new();
        for &p in seats {
            let lo = if qualifier {
                self.low_hand(p)
            } else {
                Some(best_low(&self.cards[p]))
            };
            let Some(r) = lo else { continue };
            match best {
                None => {
                    best = Some(r);
                    winners = vec![p];
                }
                Some(b) if r < b => {
                    best = Some(r);
                    winners = vec![p];
                }
                Some(b) if r == b => winners.push(p),
                _ => {}
            }
        }
        winners
    }

    fn describe_hand(&self, p: usize) -> String {
        if self.variant.is_low_only() {
            format!("{}: {} low", NAMES[p], eval::describe_low(best_low(&self.cards[p])))
        } else if self.variant.is_split() {
            let hi = eval::describe_high(self.high_hand(p));
            match self.low_hand(p) {
                Some(lo) => format!("{}: {} / {} low", NAMES[p], hi, eval::describe_low(lo)),
                None => format!("{}: {} (no low)", NAMES[p], hi),
            }
        } else {
            format!("{}: {}", NAMES[p], eval::describe_high(self.high_hand(p)))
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
    // Messaging
    // -----------------------------------------------------------------

    fn note(&mut self, s: String) {
        self.notes.push(s);
        while self.notes.len() > 6 {
            self.notes.remove(0);
        }
    }

    fn refresh_message(&mut self) {
        if self.phase != Phase::Betting {
            return;
        }
        // Non-breaking spaces: a long line wraps between notes, not inside one.
        let notes: Vec<String> = self.notes.iter().map(|n| n.replace(' ', "\u{a0}")).collect();
        let mut msg = notes.join("    ");
        if self.to_act == YOU {
            if !msg.is_empty() {
                msg.push_str("    ");
            }
            msg.push_str("◀\u{a0}Your\u{a0}move");
        }
        self.message = msg;
    }

    // -----------------------------------------------------------------
    // AI opponents
    // -----------------------------------------------------------------

    fn advance_ai(&mut self) {
        let mut guard = 0;
        while self.phase == Phase::Betting && self.to_act != YOU {
            self.ai_act();
            guard += 1;
            if guard > 256 {
                break;
            }
        }
    }

    fn ai_act(&mut self) {
        let p = self.to_act;
        let strength = self.ai_strength(p);
        let to_call = self.to_call(p);
        let mut rng = rand::thread_rng();
        let noise: f32 = rng.gen_range(-0.08..0.08);
        let s = (strength + noise).clamp(0.0, 1.0);
        let early = if self.street == 0 { 0.1 } else { 0.0 };

        let action = if to_call == 0 {
            if self.can_raise() && (s > 0.72 + early || rng.gen_bool(0.08)) {
                Action::BetRaise
            } else {
                Action::CheckCall
            }
        } else if s > 0.82 + early && self.can_raise() && rng.gen_bool(0.8) {
            Action::BetRaise
        } else if s > 0.46 + early {
            Action::CheckCall
        } else if rng.gen_bool(0.06) {
            Action::CheckCall
        } else {
            Action::Fold
        };
        self.apply(action);
    }

    fn ai_strength(&self, p: usize) -> f32 {
        let mut known = self.cards[p].clone();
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

    fn partial_strength(&self, cards: &[Card]) -> f32 {
        if self.variant.is_low_only() {
            let mut vals: Vec<u8> = cards
                .iter()
                .map(|c| if c.rank == 14 { 1 } else { c.rank })
                .collect();
            vals.sort_unstable();
            let lowness = vals
                .iter()
                .take(3)
                .map(|&v| (9i32 - v as i32).max(0))
                .sum::<i32>() as f32;
            (lowness / 24.0).clamp(0.05, 0.95)
        } else {
            let mut ranks: Vec<u8> = cards.iter().map(|c| c.rank).collect();
            ranks.sort_unstable();
            let pair = (1..cards.len()).any(|i| (0..i).any(|j| cards[i].rank == cards[j].rank));
            let high = *ranks.last().unwrap_or(&2) as f32 / 14.0;
            if pair {
                (0.55 + high * 0.3).min(0.95)
            } else {
                0.2 + high * 0.35
            }
        }
    }
}

/// Verb suffix so the action log reads "You call" but "Riley calls".
fn verb_s(p: usize) -> &'static str {
    if p == YOU { "" } else { "s" }
}

/// Sort key for a single up-card (rank dominates, suit breaks ties).
fn up_key(c: Card) -> u32 {
    c.rank as u32 * 4 + c.suit.index() as u32
}

fn win_line(label: &str, winners: &[usize], amount: i64) -> String {
    let who: Vec<&str> = winners.iter().map(|&w| NAMES[w]).collect();
    format!("{}: {} (+{})", label, who.join(" & "), amount / winners.len().max(1) as i64)
}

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
    if r.0[0] <= 1 {
        (base + r.0[1] as f32 / 14.0 * 0.18).min(0.6)
    } else {
        base
    }
}

fn low_strength(r: LowRank) -> f32 {
    if r.0[0] != 0 {
        return 0.25;
    }
    let high = r.0[1] as f32;
    ((10.0 - high) / 9.0).clamp(0.1, 0.99)
}
