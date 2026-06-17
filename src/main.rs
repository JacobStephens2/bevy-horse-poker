//! A tiny 2D Blackjack card game built with Bevy 0.18.
//!
//! Controls:
//!   - Click the on-screen HIT / STAND / NEW GAME buttons, or
//!   - Keyboard:  H = hit,  S = stand,  R / Space = new game
//!
//! Cards are drawn as sprites with rank + suit text (no external art needed).

use bevy::prelude::*;
use rand::seq::SliceRandom;

// ---------------------------------------------------------------------------
// Card model
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Suit {
    Spades,
    Hearts,
    Diamonds,
    Clubs,
}

impl Suit {
    fn symbol(self) -> &'static str {
        match self {
            Suit::Spades => "\u{2660}",   // ♠
            Suit::Hearts => "\u{2665}",   // ♥
            Suit::Diamonds => "\u{2666}", // ♦
            Suit::Clubs => "\u{2663}",    // ♣
        }
    }

    fn is_red(self) -> bool {
        matches!(self, Suit::Hearts | Suit::Diamonds)
    }
}

#[derive(Clone, Copy)]
struct Card {
    rank: u8, // 1 (Ace) ..= 13 (King)
    suit: Suit,
}

impl Card {
    fn rank_label(self) -> String {
        match self.rank {
            1 => "A".to_string(),
            11 => "J".to_string(),
            12 => "Q".to_string(),
            13 => "K".to_string(),
            n => n.to_string(),
        }
    }

    /// Blackjack base value (aces counted as 11 here; adjusted later).
    fn value(self) -> u8 {
        match self.rank {
            1 => 11,
            11..=13 => 10,
            n => n,
        }
    }
}

fn fresh_deck() -> Vec<Card> {
    let suits = [Suit::Spades, Suit::Hearts, Suit::Diamonds, Suit::Clubs];
    let mut deck = Vec::with_capacity(52);
    for suit in suits {
        for rank in 1..=13u8 {
            deck.push(Card { rank, suit });
        }
    }
    deck.shuffle(&mut rand::thread_rng());
    deck
}

/// Best blackjack total for a hand, demoting aces from 11 to 1 to avoid busting.
fn hand_total(hand: &[Card]) -> u8 {
    let mut total: u32 = hand.iter().map(|c| c.value() as u32).sum();
    let mut aces = hand.iter().filter(|c| c.rank == 1).count();
    while total > 21 && aces > 0 {
        total -= 10;
        aces -= 1;
    }
    total as u8
}

// ---------------------------------------------------------------------------
// Game state
// ---------------------------------------------------------------------------

#[derive(PartialEq, Eq, Clone, Copy)]
enum Phase {
    PlayerTurn,
    GameOver,
}

#[derive(Resource)]
struct Game {
    deck: Vec<Card>,
    player: Vec<Card>,
    dealer: Vec<Card>,
    phase: Phase,
    dealer_revealed: bool,
    message: String,
    dirty: bool,
}

impl Game {
    fn new_round() -> Self {
        let mut deck = fresh_deck();
        let player = vec![deck.pop().unwrap(), deck.pop().unwrap()];
        let dealer = vec![deck.pop().unwrap(), deck.pop().unwrap()];

        let mut game = Game {
            deck,
            player,
            dealer,
            phase: Phase::PlayerTurn,
            dealer_revealed: false,
            message: "Your move: HIT or STAND".to_string(),
            dirty: true,
        };

        // Natural blackjack check.
        if hand_total(&game.player) == 21 {
            game.stand();
            if game.phase == Phase::GameOver && hand_total(&game.dealer) != 21 {
                game.message = "Blackjack! You win!".to_string();
            }
        }
        game
    }

    fn hit(&mut self) {
        if self.phase != Phase::PlayerTurn {
            return;
        }
        if let Some(card) = self.deck.pop() {
            self.player.push(card);
        }
        if hand_total(&self.player) > 21 {
            self.dealer_revealed = true;
            self.phase = Phase::GameOver;
            self.message = format!("Bust at {}! Dealer wins.", hand_total(&self.player));
        }
        self.dirty = true;
    }

    fn stand(&mut self) {
        if self.phase != Phase::PlayerTurn {
            return;
        }
        self.dealer_revealed = true;
        // Dealer draws until reaching at least 17.
        while hand_total(&self.dealer) < 17 {
            if let Some(card) = self.deck.pop() {
                self.dealer.push(card);
            } else {
                break;
            }
        }

        let player = hand_total(&self.player);
        let dealer = hand_total(&self.dealer);
        self.message = if dealer > 21 {
            format!("Dealer busts at {}. You win!", dealer)
        } else if dealer > player {
            format!("Dealer {} beats {}. You lose.", dealer, player)
        } else if dealer < player {
            format!("You {} beat {}. You win!", player, dealer)
        } else {
            format!("Push at {}. Tie.", player)
        };

        self.phase = Phase::GameOver;
        self.dirty = true;
    }
}

// ---------------------------------------------------------------------------
// Layout constants
// ---------------------------------------------------------------------------

const CARD_W: f32 = 90.0;
const CARD_H: f32 = 130.0;
const CARD_GAP: f32 = 24.0;
const DEALER_Y: f32 = 150.0;
const PLAYER_Y: f32 = -120.0;

// ---------------------------------------------------------------------------
// Markers
// ---------------------------------------------------------------------------

#[derive(Component)]
struct CardVisual;

#[derive(Component)]
struct StatusText;

#[derive(Component)]
struct DealerScoreText;

#[derive(Component)]
struct PlayerScoreText;

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum Button {
    Hit,
    Stand,
    NewGame,
}

// ---------------------------------------------------------------------------
// App
// ---------------------------------------------------------------------------

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Bevy Blackjack".to_string(),
                resolution: (960u32, 720u32).into(),
                ..default()
            }),
            ..default()
        }))
        .insert_resource(ClearColor(Color::srgb(0.05, 0.30, 0.12))) // felt green
        .insert_resource(Game::new_round())
        .add_systems(Startup, setup)
        .add_systems(Update, (keyboard_input, mouse_input, redraw).chain())
        .run();
}

fn setup(mut commands: Commands) {
    commands.spawn(Camera2d);

    // Title.
    commands.spawn((
        Text2d::new("BLACKJACK"),
        TextFont {
            font_size: 40.0,
            ..default()
        },
        TextColor(Color::srgb(0.95, 0.85, 0.4)),
        Transform::from_xyz(0.0, 310.0, 1.0),
    ));

    // Dealer / player labels + score readouts.
    commands.spawn((
        Text2d::new("Dealer"),
        TextFont {
            font_size: 22.0,
            ..default()
        },
        TextColor(Color::WHITE),
        Transform::from_xyz(-320.0, DEALER_Y + 90.0, 1.0),
    ));
    commands.spawn((
        Text2d::new(""),
        DealerScoreText,
        TextFont {
            font_size: 22.0,
            ..default()
        },
        TextColor(Color::WHITE),
        Transform::from_xyz(-230.0, DEALER_Y + 90.0, 1.0),
    ));

    commands.spawn((
        Text2d::new("You"),
        TextFont {
            font_size: 22.0,
            ..default()
        },
        TextColor(Color::WHITE),
        Transform::from_xyz(-320.0, PLAYER_Y + 95.0, 1.0),
    ));
    commands.spawn((
        Text2d::new(""),
        PlayerScoreText,
        TextFont {
            font_size: 22.0,
            ..default()
        },
        TextColor(Color::WHITE),
        Transform::from_xyz(-250.0, PLAYER_Y + 95.0, 1.0),
    ));

    // Status line.
    commands.spawn((
        Text2d::new(""),
        StatusText,
        TextFont {
            font_size: 26.0,
            ..default()
        },
        TextColor(Color::srgb(1.0, 0.95, 0.7)),
        Transform::from_xyz(0.0, 20.0, 1.0),
    ));

    // Buttons.
    spawn_button(&mut commands, Button::Hit, "HIT", -150.0, Color::srgb(0.20, 0.55, 0.85));
    spawn_button(&mut commands, Button::Stand, "STAND", 0.0, Color::srgb(0.85, 0.55, 0.20));
    spawn_button(
        &mut commands,
        Button::NewGame,
        "NEW GAME",
        165.0,
        Color::srgb(0.45, 0.45, 0.50),
    );

    // Help line.
    commands.spawn((
        Text2d::new("Keys:  H = Hit    S = Stand    R / Space = New Game"),
        TextFont {
            font_size: 16.0,
            ..default()
        },
        TextColor(Color::srgb(0.8, 0.85, 0.8)),
        Transform::from_xyz(0.0, -340.0, 1.0),
    ));
}

const BTN_W: f32 = 130.0;
const BTN_H: f32 = 48.0;
const BTN_Y: f32 = -260.0;

fn spawn_button(commands: &mut Commands, kind: Button, label: &str, x: f32, color: Color) {
    commands
        .spawn((
            Sprite {
                color,
                custom_size: Some(Vec2::new(BTN_W, BTN_H)),
                ..default()
            },
            Transform::from_xyz(x, BTN_Y, 0.5),
            kind,
        ))
        .with_children(|p| {
            p.spawn((
                Text2d::new(label),
                TextFont {
                    font_size: 22.0,
                    ..default()
                },
                TextColor(Color::WHITE),
                Transform::from_xyz(0.0, 0.0, 1.0),
            ));
        });
}

// ---------------------------------------------------------------------------
// Input
// ---------------------------------------------------------------------------

fn keyboard_input(keys: Res<ButtonInput<KeyCode>>, mut game: ResMut<Game>) {
    if keys.just_pressed(KeyCode::KeyH) {
        game.hit();
    }
    if keys.just_pressed(KeyCode::KeyS) {
        game.stand();
    }
    if keys.just_pressed(KeyCode::KeyR) || keys.just_pressed(KeyCode::Space) {
        *game = Game::new_round();
    }
}

fn mouse_input(
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window>,
    cameras: Query<(&Camera, &GlobalTransform)>,
    buttons: Query<(&Button, &Transform)>,
    mut game: ResMut<Game>,
) {
    if !mouse.just_pressed(MouseButton::Left) {
        return;
    }
    let Ok(window) = windows.single() else {
        return;
    };
    let Some(cursor) = window.cursor_position() else {
        return;
    };
    let Ok((camera, cam_transform)) = cameras.single() else {
        return;
    };
    let Ok(world) = camera.viewport_to_world_2d(cam_transform, cursor) else {
        return;
    };

    for (button, transform) in &buttons {
        let pos = transform.translation.truncate();
        let half = Vec2::new(BTN_W, BTN_H) * 0.5;
        if (world.x - pos.x).abs() <= half.x && (world.y - pos.y).abs() <= half.y {
            match button {
                Button::Hit => game.hit(),
                Button::Stand => game.stand(),
                Button::NewGame => *game = Game::new_round(),
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------

fn redraw(
    mut commands: Commands,
    mut game: ResMut<Game>,
    old_cards: Query<Entity, With<CardVisual>>,
    mut status: Query<&mut Text2d, (With<StatusText>, Without<DealerScoreText>, Without<PlayerScoreText>)>,
    mut dealer_score: Query<&mut Text2d, (With<DealerScoreText>, Without<PlayerScoreText>, Without<StatusText>)>,
    mut player_score: Query<&mut Text2d, (With<PlayerScoreText>, Without<DealerScoreText>, Without<StatusText>)>,
) {
    if !game.dirty {
        return;
    }

    // Clear previous card sprites.
    for entity in &old_cards {
        commands.entity(entity).despawn();
    }

    // Dealer hand (optionally hiding the hole card).
    draw_hand(&mut commands, &game.dealer, DEALER_Y, !game.dealer_revealed);
    // Player hand (always face up).
    draw_hand(&mut commands, &game.player, PLAYER_Y, false);

    // Text readouts.
    if let Ok(mut text) = status.single_mut() {
        text.0 = game.message.clone();
    }
    if let Ok(mut text) = dealer_score.single_mut() {
        text.0 = if game.dealer_revealed {
            format!("[{}]", hand_total(&game.dealer))
        } else {
            "[?]".to_string()
        };
    }
    if let Ok(mut text) = player_score.single_mut() {
        text.0 = format!("[{}]", hand_total(&game.player));
    }

    game.dirty = false;
}

/// Lay out a hand centered horizontally at the given y. If `hide_second`,
/// the dealer's hole card (index 1) is drawn face down.
fn draw_hand(commands: &mut Commands, hand: &[Card], y: f32, hide_second: bool) {
    let n = hand.len() as f32;
    let span = n * CARD_W + (n - 1.0).max(0.0) * CARD_GAP;
    let start = -span / 2.0 + CARD_W / 2.0;

    for (i, card) in hand.iter().enumerate() {
        let x = start + i as f32 * (CARD_W + CARD_GAP);
        let face_down = hide_second && i == 1;
        spawn_card(commands, *card, x, y, face_down);
    }
}

fn spawn_card(commands: &mut Commands, card: Card, x: f32, y: f32, face_down: bool) {
    if face_down {
        commands
            .spawn((
                Sprite {
                    color: Color::srgb(0.15, 0.20, 0.55),
                    custom_size: Some(Vec2::new(CARD_W, CARD_H)),
                    ..default()
                },
                Transform::from_xyz(x, y, 0.0),
                CardVisual,
            ))
            .with_children(|p| {
                p.spawn((
                    Text2d::new("?"),
                    TextFont {
                        font_size: 44.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.7, 0.75, 0.95)),
                    Transform::from_xyz(0.0, 0.0, 1.0),
                ));
            });
        return;
    }

    let ink = if card.suit.is_red() {
        Color::srgb(0.80, 0.10, 0.10)
    } else {
        Color::srgb(0.05, 0.05, 0.05)
    };
    let label = format!("{}{}", card.rank_label(), card.suit.symbol());
    let corner = label.clone();

    commands
        .spawn((
            Sprite {
                color: Color::srgb(0.96, 0.96, 0.92),
                custom_size: Some(Vec2::new(CARD_W, CARD_H)),
                ..default()
            },
            Transform::from_xyz(x, y, 0.0),
            CardVisual,
        ))
        .with_children(|p| {
            // Big center label.
            p.spawn((
                Text2d::new(label),
                TextFont {
                    font_size: 34.0,
                    ..default()
                },
                TextColor(ink),
                Transform::from_xyz(0.0, 0.0, 1.0),
            ));
            // Top-left corner pip.
            p.spawn((
                Text2d::new(corner),
                TextFont {
                    font_size: 18.0,
                    ..default()
                },
                TextColor(ink),
                Transform::from_xyz(-CARD_W / 2.0 + 20.0, CARD_H / 2.0 - 16.0, 1.0),
            ));
        });
}
