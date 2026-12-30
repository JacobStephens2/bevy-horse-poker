//! Background music, synthesized at startup: a looping swing groove of eight
//! bars in D minor, with a walking bass, brushes and a few electric-piano stabs.
//! A second loop of the same length adds a kick, busier stabs and a lead line,
//! and fades in as the pot grows. The Unity version plays the same tune.

use crate::audio::SAMPLE_RATE;
use crate::horse::Table;
use bevy::audio::Volume;
use bevy::prelude::*;
use std::f32::consts::TAU;

const BPM: f32 = 116.0;
const BARS: usize = 8;
const SWING: f32 = 2.0 / 3.0; // where the off-beat falls within a beat
const GROOVE_VOLUME: f32 = 0.34;
const TENSION_VOLUME: f32 = 0.36;
const FADE_PER_SECOND: f32 = 0.6;

#[rustfmt::skip]
const BASS: [i32; BARS * 4] = [
    50, 53, 57, 53,  50, 48, 46, 45, // Dm9
    43, 46, 50, 53,  55, 53, 50, 46, // Gm9
    52, 55, 58, 55,                  // Em7b5
    45, 49, 52, 55,                  // A7b9
    50, 52, 53, 50,                  // Dm9
    45, 46, 47, 49,                  // A7b9, climbing back to D
];

const DM9: [i32; 4] = [53, 57, 60, 64];
const GM9: [i32; 4] = [53, 57, 58, 62];
const EM7B5: [i32; 4] = [55, 58, 62, 64];
const A7B9: [i32; 4] = [55, 58, 61, 64];
const CHORDS: [[i32; 4]; BARS] = [DM9, DM9, GM9, GM9, EM7B5, A7B9, DM9, A7B9];

/// Lead line: bar, beat, on the swung off-beat?, note, length in beats.
#[rustfmt::skip]
const LEAD: [(usize, usize, bool, i32, f32); 16] = [
    (1, 1, true, 69, 0.5), (1, 2, false, 72, 0.5), (1, 2, true, 74, 1.2),
    (3, 0, true, 77, 0.5), (3, 1, false, 74, 0.5), (3, 1, true, 72, 0.5), (3, 2, false, 70, 1.2),
    (5, 0, true, 73, 0.5), (5, 1, false, 76, 0.5), (5, 1, true, 79, 0.5), (5, 2, false, 82, 0.6), (5, 3, false, 79, 0.6),
    (7, 0, false, 76, 0.5), (7, 0, true, 73, 0.5), (7, 1, false, 70, 0.5), (7, 1, true, 69, 1.2),
];

/// The second layer's current level: 0 in a quiet hand, 1 in a big pot.
#[derive(Component, Default)]
pub struct Tension(f32);

/// Start both loops together. They stay in step because they are equally long.
pub fn start(commands: &mut Commands, groove: Handle<AudioSource>, tension: Handle<AudioSource>) {
    let looped = |volume| PlaybackSettings::LOOP.with_volume(Volume::Linear(volume));
    commands.spawn((AudioPlayer::new(groove), looped(GROOVE_VOLUME)));
    commands.spawn((AudioPlayer::new(tension), looped(0.0), Tension::default()));
}

/// Fade the second layer toward the size of the pot.
pub fn follow_pot(time: Res<Time>, table: Res<Table>, mut layer: Query<(&mut Tension, &mut AudioSink)>) {
    for (mut level, mut sink) in &mut layer {
        let target = target_level(table.current_pot());
        if level.0 != target {
            let step = FADE_PER_SECOND * time.delta_secs();
            level.0 += (target - level.0).clamp(-step, step);
            sink.set_volume(Volume::Linear(TENSION_VOLUME * level.0));
        }
    }
}

/// A quiet hand reaches about 60 before the first bet; a raised one passes 200.
fn target_level(pot: i64) -> f32 {
    ((pot - 60) as f32 / 140.0).clamp(0.0, 1.0)
}

// ---------------------------------------------------------------------------
// Composition
// ---------------------------------------------------------------------------

pub fn groove() -> Vec<f32> {
    let mut d = Loop::new(7);
    for (i, &note) in BASS.iter().enumerate() {
        let (beat, backbeat) = (i as f32, i % 2 == 1);
        d.pluck(beat, note, 0.95, 0.30);
        d.hiss(beat, 0.09, 34.0, if backbeat { 0.17 } else { 0.24 }, 0.0); // ride
        if backbeat {
            d.hiss(beat + SWING, 0.05, 50.0, 0.15, 0.0);
            d.hiss(beat, 0.16, 17.0, 0.24, 0.55); // brush
        }
    }
    for (bar, chord) in CHORDS.iter().enumerate() {
        let start = (bar * 4) as f32;
        d.stab(start, chord, 0.16);
        if bar % 2 == 0 {
            d.stab(start + 1.0 + SWING, chord, 0.19);
        }
    }
    d.finish()
}

pub fn tension() -> Vec<f32> {
    let mut d = Loop::new(11);
    for i in 0..BARS * 4 {
        let beat = i as f32;
        d.kick(beat, if i % 4 == 0 { 0.46 } else { 0.34 });
        d.hiss(beat + SWING, 0.04, 60.0, 0.18, 0.0);
        if i % 4 == 3 {
            d.hiss(beat + SWING, 0.12, 22.0, 0.28, 0.5);
        }
    }
    for (bar, chord) in CHORDS.iter().enumerate() {
        let start = (bar * 4) as f32;
        d.stab(start + 2.0 + SWING, chord, 0.17);
        d.stab(start + 3.0 + SWING, chord, 0.14);
    }
    for (bar, beat, swung, note, beats) in LEAD {
        let off = if swung { SWING } else { 0.0 };
        d.bell((bar * 4 + beat) as f32 + off, note, beats, 0.26);
    }
    d.finish()
}

// ---------------------------------------------------------------------------
// Instruments
// ---------------------------------------------------------------------------

struct Loop {
    samples: Vec<f32>,
    seed: u32,
}

impl Loop {
    fn new(seed: u32) -> Self {
        let len = SAMPLE_RATE as f32 * 60.0 / BPM * (4 * BARS) as f32;
        Self { samples: vec![0.0; len as usize], seed }
    }

    /// Add a sound at a beat. Tails wrap to the start, so the loop has no seam.
    fn add(&mut self, beat: f32, secs: f32, mut wave: impl FnMut(f32) -> f32) {
        let start = (beat * 60.0 / BPM * SAMPLE_RATE as f32) as usize;
        let len = self.samples.len();
        for i in 0..(secs * SAMPLE_RATE as f32) as usize {
            let t = i as f32 / SAMPLE_RATE as f32;
            let edge = (t / 0.003).min((secs - t) / 0.01).min(1.0); // no clicks
            self.samples[(start + i) % len] += wave(t) * edge;
        }
    }

    fn pluck(&mut self, beat: f32, note: i32, beats: f32, amp: f32) {
        let w = TAU * hz(note);
        self.add(beat, beats * 60.0 / BPM, |t| {
            amp * (-3.2 * t).exp()
                * ((w * t).sin()
                    + 0.90 * (-2.0 * t).exp() * (2.0 * w * t).sin()
                    + 0.50 * (-6.0 * t).exp() * (3.0 * w * t).sin())
        });
    }

    fn stab(&mut self, beat: f32, chord: &[i32], amp: f32) {
        for &note in chord {
            let w = TAU * hz(note);
            self.add(beat, 0.42, |t| {
                amp * (-8.0 * t).exp() * (w * t + 1.4 * (-14.0 * t).exp() * (2.0 * w * t).sin()).sin()
            });
        }
    }

    fn bell(&mut self, beat: f32, note: i32, beats: f32, amp: f32) {
        let w = TAU * hz(note);
        self.add(beat, beats * 60.0 / BPM + 0.25, |t| {
            amp * (-4.5 * t).exp() * ((w * t).sin() + 0.35 * (-10.0 * t).exp() * (4.0 * w * t).sin())
        });
    }

    fn kick(&mut self, beat: f32, amp: f32) {
        self.add(beat, 0.22, |t| {
            amp * (-16.0 * t).exp() * (TAU * (52.0 * t + 2.6 * (1.0 - (-30.0 * t).exp()))).sin()
        });
    }

    /// Filtered noise: `smooth` 0 is a bright cymbal, higher is a duller brush.
    fn hiss(&mut self, beat: f32, secs: f32, decay: f32, amp: f32, smooth: f32) {
        let (mut seed, mut last, mut held) = (self.seed, 0.0, 0.0);
        self.add(beat, secs, |t| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let white = (seed >> 8) as f32 / (1u32 << 23) as f32 - 1.0;
            let bright = white - last; // drops the low end
            last = white;
            held = bright + (held - bright) * smooth;
            amp * (-decay * t).exp() * held
        });
        self.seed = seed;
    }

    /// Round off peaks so the loop can sit loud without clipping.
    fn finish(mut self) -> Vec<f32> {
        for s in &mut self.samples {
            *s = 0.9 * (1.1 * *s).tanh();
        }
        self.samples
    }
}

fn hz(midi: i32) -> f32 {
    440.0 * 2f32.powf((midi - 69) as f32 / 12.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layers_loop_together_without_clipping() {
        let (groove, tension) = (groove(), tension());
        assert_eq!(groove.len(), tension.len());
        let peak = groove
            .iter()
            .zip(&tension)
            .map(|(g, t)| (g * GROOVE_VOLUME + t * TENSION_VOLUME).abs())
            .fold(0.0, f32::max);
        assert!((0.2..0.8).contains(&peak), "peak {peak}");
        assert!((groove[0] - groove[groove.len() - 1]).abs() < 0.02);
        if let Ok(dir) = std::env::var("MUSIC_DUMP") {
            for (name, samples) in [("groove", &groove), ("tension", &tension)] {
                let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
                std::fs::write(format!("{dir}/{name}.f32"), bytes).unwrap();
            }
        }
    }

    #[test]
    fn second_layer_follows_the_pot() {
        assert_eq!(target_level(0), 0.0);
        assert_eq!(target_level(60), 0.0);
        assert!(target_level(130) > 0.4 && target_level(130) < 0.6);
        assert_eq!(target_level(500), 1.0);
    }
}
