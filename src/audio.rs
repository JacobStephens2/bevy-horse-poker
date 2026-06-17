//! Procedurally synthesized sound effects and background music.
//!
//! Everything here is generated as 16-bit PCM WAV bytes at startup and handed
//! to Bevy as `AudioSource` assets, so the game ships with zero audio files.

use bevy::audio::{AudioSource, Volume};
use bevy::prelude::*;
use std::f32::consts::TAU;

const SAMPLE_RATE: u32 = 44_100;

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

/// Handles to every pre-rendered clip.
#[derive(Resource)]
pub struct AudioAssets {
    deal: Handle<AudioSource>,
    chip: Handle<AudioSource>,
    check: Handle<AudioSource>,
    fold: Handle<AudioSource>,
    win: Handle<AudioSource>,
    lose: Handle<AudioSource>,
    pub music: Handle<AudioSource>,
}

impl AudioAssets {
    fn get(&self, sfx: Sfx) -> Handle<AudioSource> {
        match sfx {
            Sfx::Deal => self.deal.clone(),
            Sfx::Chip => self.chip.clone(),
            Sfx::Check => self.check.clone(),
            Sfx::Fold => self.fold.clone(),
            Sfx::Win => self.win.clone(),
            Sfx::Lose => self.lose.clone(),
        }
    }
}

pub fn build_audio_assets(sources: &mut Assets<AudioSource>) -> AudioAssets {
    let mut mk = |samples: Vec<f32>| -> Handle<AudioSource> {
        sources.add(AudioSource {
            bytes: wav_bytes(&samples).into(),
        })
    };
    AudioAssets {
        deal: mk(deal()),
        chip: mk(chip()),
        check: mk(check()),
        fold: mk(fold()),
        win: mk(win()),
        lose: mk(lose()),
        music: mk(music()),
    }
}

/// Spawn a one-shot clip that despawns when it finishes.
pub fn play_sfx(commands: &mut Commands, assets: &AudioAssets, sfx: Sfx) {
    commands.spawn((
        AudioPlayer::new(assets.get(sfx)),
        PlaybackSettings::DESPAWN.with_volume(Volume::Linear(0.6)),
    ));
}

// ---------------------------------------------------------------------------
// Synthesis primitives
// ---------------------------------------------------------------------------

fn dur_samples(secs: f32) -> usize {
    (secs * SAMPLE_RATE as f32) as usize
}

/// Add a sine partial with an exponential decay envelope into `buf` at `start`.
fn add_tone(buf: &mut [f32], start: usize, freq: f32, secs: f32, amp: f32, decay: f32) {
    let n = dur_samples(secs);
    for i in 0..n {
        let idx = start + i;
        if idx >= buf.len() {
            break;
        }
        let t = i as f32 / SAMPLE_RATE as f32;
        let env = (-decay * t).exp();
        buf[idx] += amp * env * (TAU * freq * t).sin();
    }
}

/// Add a short attack/decay note (smoother than a raw exponential) for melody.
fn add_note(buf: &mut [f32], start: usize, freq: f32, secs: f32, amp: f32) {
    let n = dur_samples(secs);
    for i in 0..n {
        let idx = start + i;
        if idx >= buf.len() {
            break;
        }
        let t = i as f32 / n as f32;
        // quick attack, gentle release
        let env = if t < 0.05 { t / 0.05 } else { (1.0 - t).powf(1.5) };
        let ph = TAU * freq * (i as f32 / SAMPLE_RATE as f32);
        // a couple of partials for a softer, organ-ish timbre
        let s = ph.sin() + 0.4 * (2.0 * ph).sin() + 0.2 * (3.0 * ph).sin();
        buf[idx] += amp * env * s / 1.6;
    }
}

// ---------------------------------------------------------------------------
// Individual sound effects
// ---------------------------------------------------------------------------

fn deal() -> Vec<f32> {
    // A short filtered-noise "flick".
    let n = dur_samples(0.09);
    let mut buf = vec![0.0; n];
    let mut seed: u32 = 0x9e3779b9;
    let mut last = 0.0f32;
    for i in 0..n {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let white = (seed >> 9) as f32 / (1u32 << 23) as f32 - 1.0;
        // one-pole low-pass for a papery rather than hissy texture
        last = last * 0.6 + white * 0.4;
        let t = i as f32 / n as f32;
        let env = (1.0 - t).powf(2.0);
        buf[i] = last * env * 0.7;
    }
    buf
}

fn chip() -> Vec<f32> {
    // Two quick clicks, like a chip landing on a stack.
    let mut buf = vec![0.0; dur_samples(0.18)];
    add_tone(&mut buf, 0, 1100.0, 0.05, 0.5, 60.0);
    add_tone(&mut buf, dur_samples(0.08), 1300.0, 0.05, 0.5, 60.0);
    buf
}

fn check() -> Vec<f32> {
    // A low knuckle-rap on the felt.
    let mut buf = vec![0.0; dur_samples(0.16)];
    add_tone(&mut buf, 0, 180.0, 0.16, 0.7, 22.0);
    add_tone(&mut buf, 0, 95.0, 0.16, 0.4, 22.0);
    buf
}

fn fold() -> Vec<f32> {
    // A descending whoosh.
    let n = dur_samples(0.26);
    let mut buf = vec![0.0; n];
    for i in 0..n {
        let t = i as f32 / n as f32;
        let freq = 620.0 - 420.0 * t;
        let env = (1.0 - t).powf(1.3);
        buf[i] = 0.4 * env * (TAU * freq * (i as f32 / SAMPLE_RATE as f32)).sin();
    }
    buf
}

fn win() -> Vec<f32> {
    // Rising major arpeggio C-E-G-C.
    let mut buf = vec![0.0; dur_samples(0.62)];
    let notes = [523.25, 659.25, 783.99, 1046.50];
    for (i, &f) in notes.iter().enumerate() {
        add_note(&mut buf, dur_samples(0.13 * i as f32), f, 0.22, 0.5);
    }
    buf
}

fn lose() -> Vec<f32> {
    // Falling minor figure.
    let mut buf = vec![0.0; dur_samples(0.6)];
    let notes = [440.0, 349.23, 293.66];
    for (i, &f) in notes.iter().enumerate() {
        add_note(&mut buf, dur_samples(0.17 * i as f32), f, 0.26, 0.45);
    }
    buf
}

// ---------------------------------------------------------------------------
// Background music — a calm looping lounge progression (Am - F - C - G)
// ---------------------------------------------------------------------------

fn music() -> Vec<f32> {
    let chord_secs = 2.4;
    let chords: [[f32; 3]; 4] = [
        [220.00, 261.63, 329.63], // A minor
        [174.61, 220.00, 261.63], // F major
        [261.63, 329.63, 392.00], // C major
        [196.00, 246.94, 293.66], // G major
    ];
    // simple melody notes per chord (root octave up)
    let melody: [f32; 4] = [440.0, 349.23, 523.25, 392.00];

    let total = dur_samples(chord_secs * chords.len() as f32);
    let mut buf = vec![0.0; total];

    for (ci, chord) in chords.iter().enumerate() {
        let start = dur_samples(chord_secs * ci as f32);
        // sustained pad (low amplitude so it sits under the SFX)
        for &f in chord {
            add_pad(&mut buf, start, f, chord_secs, 0.10);
        }
        // a couple of gentle melody plucks over the chord
        add_note(&mut buf, start + dur_samples(0.1), melody[ci], 0.7, 0.16);
        add_note(
            &mut buf,
            start + dur_samples(1.2),
            melody[(ci + 1) % 4] * 1.5,
            0.6,
            0.13,
        );
    }
    // light normalize to avoid clipping
    let peak = buf.iter().fold(0.0f32, |m, &s| m.max(s.abs())).max(1e-3);
    if peak > 0.9 {
        let g = 0.9 / peak;
        for s in &mut buf {
            *s *= g;
        }
    }
    buf
}

/// A sustained, softly-pulsing chord voice that holds for the whole chord.
fn add_pad(buf: &mut [f32], start: usize, freq: f32, secs: f32, amp: f32) {
    let n = dur_samples(secs);
    for i in 0..n {
        let idx = start + i;
        if idx >= buf.len() {
            break;
        }
        let t = i as f32 / n as f32;
        // gentle fade in/out at the chord edges to avoid clicks
        let env = (t * std::f32::consts::PI).sin().powf(0.5);
        let lfo = 1.0 + 0.05 * (TAU * 4.0 * (i as f32 / SAMPLE_RATE as f32)).sin();
        let ph = TAU * freq * (i as f32 / SAMPLE_RATE as f32);
        buf[idx] += amp * env * lfo * (ph.sin() + 0.3 * (2.0 * ph).sin()) / 1.3;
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
