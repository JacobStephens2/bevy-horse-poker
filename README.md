# Bevy HORSE Poker

A heads-up **HORSE poker** game built with [Bevy](https://bevyengine.org/) 0.18
(Rust). You play against an AI named **Riley**. Cards are drawn entirely in code
and every sound is synthesized at startup — no art or audio assets required.

HORSE rotates one hand at a time through five variants:

| Letter | Game | Type |
|--------|------|------|
| **H** | Texas Hold'em | high |
| **O** | Omaha Eight-or-Better | hi/lo split (2-of-4 hole rule) |
| **R** | Razz | lowball (no qualifier) |
| **S** | Seven-Card Stud | high |
| **E** | Stud Eight-or-Better | hi/lo split |

## Run (desktop)

```sh
cargo run            # debug
cargo run --release  # optimized
```

## Android

```sh
./build_apk.sh                       # builds target/horse-poker.apk
adb install -r target/horse-poker.apk
```

See `build_apk.sh` for the toolchain (Rust `aarch64-linux-android` target +
`cargo-apk`). Touch the on-screen buttons to play.

## Controls

- **Mouse / touch:** the on-screen buttons (`FOLD`, `CHECK/CALL`, `BET/RAISE`,
  `NEXT HAND`). Inactive buttons are dimmed.
- **Keyboard:** `F` = fold, `C` = check/call, `B` = bet/raise,
  `Space` / `N` = deal the next hand.

## Rules & betting

Fixed-limit betting (small bet 20 / big bet 40), heads-up. Flop games use
blinds; stud games use an ante + bring-in. Hi/lo games split the pot with the
standard "eight or better" low qualifier; Razz is low-only with no qualifier.
A busted stack is automatically rebought so the session keeps rolling.

**Simplifications** vs. a casino: heads-up only, no side pots (an all-in just
runs the remaining streets out), and stud first-to-act is decided by the
strength of the showing cards rather than the full tie-break rules.

## How it works

- `cards.rs` — card model and shuffled deck.
- `eval.rs` — two independent rankings: standard high poker, and ace-to-five
  lowball for the Razz / eight-or-better low halves. Unit-tested.
- `horse.rs` — the `Table` resource: variant rotation, the fixed-limit betting
  state machine, a heuristic AI opponent, and split-pot showdowns.
- `audio.rs` — procedurally synthesized WAV clips (deal/chip/check/fold/win/lose)
  plus a looping music bed, generated into Bevy `AudioSource` assets at startup.
- `main.rs` — Bevy ECS app: input, a dirty-flag `redraw` system that re-lays the
  card sprites, and audio playback.
