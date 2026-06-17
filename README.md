# Bevy Blackjack

A tiny 2D Blackjack card game built with [Bevy](https://bevyengine.org/) 0.18 (Rust).
Cards are drawn entirely in code — no art assets required.

## Run

```sh
cargo run            # debug
cargo run --release  # optimized
```

## Controls

- **Mouse:** click the on-screen `HIT` / `STAND` / `NEW GAME` buttons.
- **Keyboard:** `H` = hit, `S` = stand, `R` / `Space` = new game.

## Rules

Standard single-deck Blackjack: get closer to 21 than the dealer without going
over. Aces count as 11 or 1, face cards as 10. The dealer hides one card until
you stand, then draws until reaching at least 17. Naturals (21 on the first two
cards) win immediately.

## How it works

Single-file (`src/main.rs`) Bevy ECS app:

- A `Game` resource holds the shuffled deck, both hands, and the round phase.
- Cards render as `Sprite` rectangles with `Text2d` rank + suit (red for ♥/♦,
  black for ♠/♣); the dealer's hole card shows face down until reveal.
- A dirty flag drives a `redraw` system that despawns and re-lays-out the card
  sprites whenever game state changes.
