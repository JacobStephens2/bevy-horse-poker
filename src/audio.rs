//! Procedurally synthesized sound effects, and the container for the music in
//! `music.rs`.
//!
//! Everything here is generated as 16-bit PCM WAV bytes at startup and handed
//! to Bevy as `AudioSource` assets, so the game ships with zero audio files.

use bevy::audio::{AudioSource, Volume};
use bevy::prelude::*;
use std::collections::VecDeque;
use std::f32::consts::{PI, TAU};

pub const SAMPLE_RATE: u32 = 44_100;

/// One-shot sound effects the game can request.
#[derive(Clone, Copy)]
pub enum Sfx {
    Deal,
    Chip,
    Check,
    Fold,
    Win,
    Lose,
}

/// How many versions of the most frequent sounds to render, so they don't repeat exactly.
const TAKES: u32 = 3;
const SFX_VOLUME: f32 = 0.42;
/// Seconds between sounds that happen on the same turn, so they play in order.
const SFX_GAP: f32 = 0.13;

/// Handles to every pre-rendered clip.
#[derive(Resource)]
pub struct AudioAssets {
    deal: Vec<Handle<AudioSource>>,
    chip: Vec<Handle<AudioSource>>,
    check: Vec<Handle<AudioSource>>,
    fold: Vec<Handle<AudioSource>>,
    win: Vec<Handle<AudioSource>>,
    lose: Vec<Handle<AudioSource>>,
    pub groove: Handle<AudioSource>,
    pub tension: Handle<AudioSource>,
}

impl AudioAssets {
    fn get(&self, sfx: Sfx) -> Handle<AudioSource> {
        let takes = match sfx {
            Sfx::Deal => &self.deal,
            Sfx::Chip => &self.chip,
            Sfx::Check => &self.check,
            Sfx::Fold => &self.fold,
            Sfx::Win => &self.win,
            Sfx::Lose => &self.lose,
        };
        takes[rand::random::<u32>() as usize % takes.len()].clone()
    }
}

pub fn build_audio_assets(sources: &mut Assets<AudioSource>) -> AudioAssets {
    let mut add = |samples: Vec<f32>| {
        sources.add(AudioSource {
            bytes: wav_bytes(&samples).into(),
        })
    };
    let mut takes = |clip: fn(u32) -> Vec<f32>| (1..=TAKES).map(|take| add(clip(take))).collect();
    AudioAssets {
        deal: takes(deal),
        chip: takes(chip),
        check: takes(check),
        fold: takes(fold),
        win: takes(win),
        lose: takes(lose),
        groove: add(crate::music::groove()),
        tension: add(crate::music::tension()),
    }
}

/// Sounds waiting their turn, and the time until the next may start.
#[derive(Resource, Default)]
pub struct SfxQueue {
    waiting: VecDeque<Sfx>,
    gap: f32,
}

impl SfxQueue {
    pub fn push(&mut self, sfx: Sfx) {
        self.waiting.push_back(sfx);
        if self.waiting.len() > 5 {
            self.waiting.pop_front(); // a fast player should not hear old turns
        }
    }
}

/// Play the next waiting sound. Each clip despawns when it finishes.
pub fn play_sfx(mut commands: Commands, assets: Res<AudioAssets>, time: Res<Time>, mut queue: ResMut<SfxQueue>) {
    queue.gap -= time.delta_secs();
    if queue.gap > 0.0 {
        return;
    }
    if let Some(sfx) = queue.waiting.pop_front() {
        commands.spawn((
            AudioPlayer::new(assets.get(sfx)),
            PlaybackSettings::DESPAWN.with_volume(Volume::Linear(SFX_VOLUME)),
        ));
        queue.gap = SFX_GAP;
    }
}

// ---------------------------------------------------------------------------
// Sound effects: chips, cards and felt, with a chime in the music's key
// ---------------------------------------------------------------------------

/// Two or three cards flicked across the felt.
fn deal(take: u32) -> Vec<f32> {
    let mut c = Clip::new(0.36, take);
    for i in 0..3 {
        let at = i as f32 * 0.095 + c.vary(0.008);
        c.swish(at, 0.06, 0.30, 0.25);
        c.noise(at + 0.052, 0.05, 110.0, 0.65, 0.45); // the card lands
        let thump = 185.0 + c.vary(12.0);
        c.tone(at + 0.052, 0.06, thump, 62.0, 0.28);
    }
    c.finish()
}

/// A few clay chips dropped on the pile.
fn chip(take: u32) -> Vec<f32> {
    let mut c = Clip::new(0.34, take);
    for (at, amp) in [(0.0, 0.8), (0.048, 1.0), (0.088, 0.6), (0.142, 0.45)] {
        let at = at + c.vary(0.007).abs();
        c.clink(at, amp);
    }
    c.finish()
}

/// Two knuckle raps on the table.
fn check(take: u32) -> Vec<f32> {
    let mut c = Clip::new(0.32, take);
    for (at, amp) in [(0.0, 1.0), (0.125, 0.8)] {
        let pitch = 1.0 + c.vary(0.05);
        c.tone(at, 0.14, 158.0 * pitch, 34.0, 0.75 * amp);
        c.tone(at, 0.10, 243.0 * pitch, 48.0, 0.40 * amp);
        c.tone(at, 0.06, 415.0 * pitch, 75.0, 0.25 * amp);
        c.noise(at, 0.02, 260.0, 0.5 * amp, 0.6);
    }
    c.finish()
}

/// Cards pushed away across the felt.
fn fold(take: u32) -> Vec<f32> {
    let mut c = Clip::new(0.36, take);
    c.swish(0.0, 0.25, 0.42, 0.72);
    c.noise(0.215, 0.09, 55.0, 0.55, 0.8);
    let pat = 128.0 + c.vary(8.0);
    c.tone(0.215, 0.09, pat, 42.0, 0.25);
    c.finish()
}

/// Raking in the pot, under a rising D minor 9 chime.
fn win(take: u32) -> Vec<f32> {
    let mut c = Clip::new(1.5, take);
    for i in 0..11 {
        let at = i as f32 * 0.052 + c.vary(0.018).abs();
        c.clink(at, 0.42 - 0.022 * i as f32);
    }
    for (i, note) in [74, 77, 81, 84, 88].into_iter().enumerate() {
        c.chime(0.05 + i as f32 * 0.085, note, 4.2, 0.30, 0.4);
    }
    c.finish()
}

/// A soft fall down the same chord.
fn lose(take: u32) -> Vec<f32> {
    let mut c = Clip::new(1.2, take);
    for (i, note) in [69, 65, 62].into_iter().enumerate() {
        c.chime(i as f32 * 0.17, note, 4.6, 0.42, 0.12);
    }
    c.finish()
}

struct Clip {
    samples: Vec<f32>,
    seed: u32,
}

impl Clip {
    fn new(secs: f32, take: u32) -> Self {
        let samples = vec![0.0; (secs * SAMPLE_RATE as f32) as usize];
        Self { samples, seed: take.wrapping_mul(0x9e37_79b9) }
    }

    /// The next random number, from -1 to 1.
    fn random(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.seed >> 8) as f32 / (1u32 << 23) as f32 - 1.0
    }

    fn vary(&mut self, by: f32) -> f32 {
        self.random() * by
    }

    fn add(&mut self, at: f32, secs: f32, mut wave: impl FnMut(f32) -> f32) {
        let start = (at.max(0.0) * SAMPLE_RATE as f32) as usize;
        let n = (secs * SAMPLE_RATE as f32) as usize;
        for (i, s) in self.samples.iter_mut().skip(start).take(n).enumerate() {
            let t = i as f32 / SAMPLE_RATE as f32;
            *s += wave(t) * (t / 0.0008).min((secs - t) / 0.004).clamp(0.0, 1.0);
        }
    }

    fn tone(&mut self, at: f32, secs: f32, hz: f32, decay: f32, amp: f32) {
        self.add(at, secs, |t| amp * (-decay * t).exp() * (TAU * hz * t).sin());
    }

    /// Decaying noise. `smooth` runs from 0 (bright) to 1 (dull).
    fn noise(&mut self, at: f32, secs: f32, decay: f32, amp: f32, smooth: f32) {
        self.hiss(at, secs, smooth, |t| amp * (-decay * t).exp());
    }

    /// Noise that swells and dies away, like a card moving through the air.
    fn swish(&mut self, at: f32, secs: f32, amp: f32, smooth: f32) {
        self.hiss(at, secs, smooth, |t| amp * (PI * (t / secs).powf(0.7)).sin().max(0.0));
    }

    fn hiss(&mut self, at: f32, secs: f32, smooth: f32, level: impl Fn(f32) -> f32) {
        let white: Vec<f32> = (0..(secs * SAMPLE_RATE as f32) as usize + 1).map(|_| self.random()).collect();
        let (mut i, mut held) = (0, 0.0);
        self.add(at, secs, |t| {
            held += (white[i] - held) * (1.0 - smooth);
            i += 1;
            level(t) * held
        });
    }

    /// One clay chip: short, bright and slightly out of tune with itself.
    fn clink(&mut self, at: f32, amp: f32) {
        let hz = 2750.0 * (1.0 + self.vary(0.14));
        for (ratio, decay, level) in [(1.0, 62.0, 0.34), (1.47, 80.0, 0.26), (2.09, 105.0, 0.18), (2.83, 140.0, 0.10)] {
            self.tone(at, 0.09, hz * ratio, decay, level * amp);
        }
        let body = 480.0 + self.vary(60.0);
        self.tone(at, 0.04, body, 95.0, 0.24 * amp);
        self.noise(at, 0.008, 500.0, 0.35 * amp, 0.1);
    }

    fn chime(&mut self, at: f32, midi: i32, decay: f32, amp: f32, bright: f32) {
        let hz = 440.0 * 2f32.powf((midi - 69) as f32 / 12.0);
        self.tone(at, 1.1, hz, decay, amp);
        self.tone(at, 0.5, hz * 2.0, decay * 2.2, amp * bright);
        self.tone(at, 0.25, hz * 4.0, decay * 4.0, amp * bright * 0.5);
    }

    /// Bring every clip to the same peak.
    fn finish(mut self) -> Vec<f32> {
        let peak = self.samples.iter().fold(1e-3f32, |m, s| m.max(s.abs()));
        for s in &mut self.samples {
            *s *= 0.8 / peak;
        }
        self.samples
    }
}

// ---------------------------------------------------------------------------
// WAV container
// ---------------------------------------------------------------------------

/// Wrap mono f32 samples (range ~[-1, 1]) in a 16-bit PCM WAV byte buffer.
fn wav_bytes(samples: &[f32]) -> Vec<u8> {
    let channels: u16 = 1;
    let bits: u16 = 16;
    let byte_rate = SAMPLE_RATE * channels as u32 * (bits as u32 / 8);
    let block_align = channels * (bits / 8);
    let data_len = (samples.len() * 2) as u32;

    let mut v = Vec::with_capacity(44 + data_len as usize);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data_len).to_le_bytes());
    v.extend_from_slice(b"WAVE");
    v.extend_from_slice(b"fmt ");
    v.extend_from_slice(&16u32.to_le_bytes()); // PCM fmt chunk size
    v.extend_from_slice(&1u16.to_le_bytes()); // PCM
    v.extend_from_slice(&channels.to_le_bytes());
    v.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    v.extend_from_slice(&byte_rate.to_le_bytes());
    v.extend_from_slice(&block_align.to_le_bytes());
    v.extend_from_slice(&bits.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data_len.to_le_bytes());
    for &s in samples {
        let clamped = s.clamp(-1.0, 1.0);
        let i = (clamped * i16::MAX as f32) as i16;
        v.extend_from_slice(&i.to_le_bytes());
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clips_are_level_and_end_quietly() {
        let clips: [(&str, fn(u32) -> Vec<f32>); 6] =
            [("deal", deal), ("chip", chip), ("check", check), ("fold", fold), ("win", win), ("lose", lose)];
        for (name, clip) in clips {
            for take in 1..=TAKES {
                let samples = clip(take);
                let peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
                assert!((peak - 0.8).abs() < 0.001, "{name} peak {peak}");
                let tail = &samples[samples.len() - 200..];
                assert!(tail.iter().all(|s| s.abs() < 0.03), "{name} is cut off");
                if let Ok(dir) = std::env::var("MUSIC_DUMP") {
                    std::fs::write(format!("{dir}/sfx-{name}{take}.wav"), wav_bytes(&samples)).unwrap();
                }
            }
        }
        assert_ne!(chip(1), chip(2));
    }
}
