//! HORSE poker in Bevy 0.18 — a three-handed game against two AI opponents
//! (Riley, Morgan) that rotates through the five HORSE variants one hand at a
//! time.
//!
//! Controls:
//!   F = fold        C = check / call        B = bet / raise
//!   Space / N = deal the next hand
//! or click the on-screen buttons. Cards are drawn as sprites (no art assets)
//! and all sound is synthesized at startup (no audio files).

mod audio;
mod cards;
mod eval;
mod horse;

use audio::{AudioAssets, Sfx, build_audio_assets, play_sfx};
use bevy::audio::{AudioSource, Volume};
use bevy::prelude::*;
use bevy::text::TextBounds;
use cards::Card;
use horse::{Action, NAMES, Phase, Table, YOU};

// ---------------------------------------------------------------------------
// Layout
// ---------------------------------------------------------------------------

const CARD_W: f32 = 66.0;
const CARD_H: f32 = 94.0;
const CARD_GAP: f32 = 10.0;
const ROW_LEFT: f32 = -470.0; // x of each player's name label
const CARD_X0: f32 = -300.0; // x of each player's first card
const BOARD_Y: f32 = -30.0;

const BTN_W: f32 = 150.0;
const BTN_H: f32 = 50.0;
const BTN_Y: f32 = -340.0;
const BTN_XS: [f32; 4] = [-360.0, -180.0, 0.0, 220.0];

/// Vertical position of each seat's row. Seat 0 (You) sits at the bottom; the
/// two opponents stack along the top.
fn seat_row_y(seat: usize) -> f32 {
    match seat {
        0 => -185.0,
        1 => 250.0,
        _ => 110.0,
    }
}

// ---------------------------------------------------------------------------
// Markers
// ---------------------------------------------------------------------------

#[derive(Component)]
struct CardVisual;
#[derive(Component)]
struct GameLabel;
#[derive(Component)]
struct PotText;
#[derive(Component)]
struct StatusText;
#[derive(Component)]
struct ShowdownText;

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum Btn {
    Fold,
    Call,
    Raise,
    Next,
}

#[derive(Component)]
struct BtnLabel(Btn);

// ---------------------------------------------------------------------------
// App
// ---------------------------------------------------------------------------

#[bevy_main]
pub fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Bevy HORSE".to_string(),
                resolution: (1100u32, 820u32).into(),
                // Mobile: take the whole screen and respect notches.
                resizable: true,
                // Browser: draw into the page's canvas (see web/index.html).
                canvas: Some("#table".to_string()),
                fit_canvas_to_parent: true,
                ..default()
            }),
            ..default()
        }))
        .insert_resource(ClearColor(Color::srgb(0.05, 0.28, 0.13))) // felt green
        .insert_resource(Table::new())
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            (keyboard_input, pointer_input, redraw, play_pending_sounds).chain(),
        )
        .run();
}

/// DejaVu Sans, embedded so the card-suit glyphs (♠♥♦♣) and dashes render on
/// every platform. Bevy's tiny built-in font lacks them.
const FONT_BYTES: &[u8] = include_bytes!("../assets/fonts/DejaVuSans.ttf");

#[derive(Resource, Clone)]
struct UiFont(Handle<Font>);

fn setup(
    mut commands: Commands,
    mut sources: ResMut<Assets<AudioSource>>,
    mut fonts: ResMut<Assets<Font>>,
) {
    // Scale so the whole table is always visible, whatever the screen aspect.
    commands.spawn((
        Camera2d,
        Msaa::Off, // flat rectangles and text gain nothing from it, and it costs phones the most
        Projection::Orthographic(OrthographicProjection {
            scaling_mode: bevy::camera::ScalingMode::AutoMin {
                min_width: 1120.0,
                min_height: 840.0,
            },
            ..OrthographicProjection::default_2d()
        }),
    ));

    // Register the embedded font once and share its handle.
    let font = fonts.add(Font::try_from_bytes(FONT_BYTES.to_vec()).expect("valid font"));
    commands.insert_resource(UiFont(font.clone()));

    // Audio: build clips, store handles, start the looping music bed.
    let assets = build_audio_assets(&mut sources);
    commands.spawn((
        AudioPlayer::new(assets.music.clone()),
        PlaybackSettings::LOOP.with_volume(Volume::Linear(0.32)),
    ));
    commands.insert_resource(assets);

    let gold = Color::srgb(0.95, 0.85, 0.4);

    spawn_text(&mut commands, &font, "BEVY HORSE", 34.0, gold, 0.0, 388.0, ());
    spawn_text(&mut commands, &font, "", 23.0, gold, 0.0, 348.0, GameLabel);

    spawn_text(&mut commands, &font, "", 26.0, Color::srgb(1.0, 0.92, 0.6), 430.0, 250.0, PotText);
    spawn_text(&mut commands, &font, "", 22.0, Color::srgb(1.0, 0.96, 0.78), 0.0, -262.0,
        (StatusText, wrap(1080.0)));
    spawn_text(&mut commands, &font, "", 17.0, Color::srgb(0.85, 0.95, 0.85), 430.0, 30.0,
        (ShowdownText, TextBounds::new_horizontal(250.0)));

    spawn_button(&mut commands, &font, Btn::Fold, BTN_XS[0]);
    spawn_button(&mut commands, &font, Btn::Call, BTN_XS[1]);
    spawn_button(&mut commands, &font, Btn::Raise, BTN_XS[2]);
    spawn_button(&mut commands, &font, Btn::Next, BTN_XS[3]);

    spawn_text(
        &mut commands,
        &font,
        "F = Fold    C = Check/Call    B = Bet/Raise    Space = Next hand",
        16.0,
        Color::srgb(0.8, 0.85, 0.8),
        0.0,
        -390.0,
        (),
    );
}

fn text_font(font: &Handle<Font>, size: f32) -> TextFont {
    TextFont {
        font: font.clone(),
        font_size: size,
        ..default()
    }
}

/// Center text and wrap it, so long lines stay on a narrow (portrait) screen.
fn wrap(width: f32) -> impl Bundle {
    (
        TextBounds::new_horizontal(width),
        TextLayout::new_with_justify(Justify::Center),
    )
}

fn spawn_text(
    commands: &mut Commands,
    font: &Handle<Font>,
    text: &str,
    size: f32,
    color: Color,
    x: f32,
    y: f32,
    marker: impl Bundle,
) {
    commands.spawn((
        Text2d::new(text),
        text_font(font, size),
        TextColor(color),
        Transform::from_xyz(x, y, 1.0),
        marker,
    ));
}

fn spawn_button(commands: &mut Commands, font: &Handle<Font>, kind: Btn, x: f32) {
    let font = font.clone();
    commands
        .spawn((
            Sprite {
                color: Color::srgb(0.3, 0.3, 0.35),
                custom_size: Some(Vec2::new(BTN_W, BTN_H)),
                ..default()
            },
            Transform::from_xyz(x, BTN_Y, 0.5),
            kind,
        ))
        .with_children(|p| {
            p.spawn((
                Text2d::new(""),
                BtnLabel(kind),
                text_font(&font, 20.0),
                TextColor(Color::WHITE),
                Transform::from_xyz(0.0, 0.0, 1.0),
            ));
        });
}

// ---------------------------------------------------------------------------
// Input
// ---------------------------------------------------------------------------

fn keyboard_input(keys: Res<ButtonInput<KeyCode>>, mut table: ResMut<Table>) {
    if table.phase == Phase::HandOver {
        if keys.just_pressed(KeyCode::Space) || keys.just_pressed(KeyCode::KeyN) {
            table.start_hand();
        }
        return;
    }
    if table.to_act != YOU {
        return;
    }
    if keys.just_pressed(KeyCode::KeyF) {
        table.human_action(Action::Fold);
    } else if keys.just_pressed(KeyCode::KeyC) {
        table.human_action(Action::CheckCall);
    } else if keys.just_pressed(KeyCode::KeyB) && table.can_raise() {
        table.human_action(Action::BetRaise);
    }
}

/// Unified pointer handler for both mouse clicks (desktop) and touches (mobile).
fn pointer_input(
    mouse: Res<ButtonInput<MouseButton>>,
    touches: Res<Touches>,
    windows: Query<&Window>,
    cameras: Query<(&Camera, &GlobalTransform)>,
    buttons: Query<(&Btn, &Transform)>,
    mut table: ResMut<Table>,
) {
    let Ok(window) = windows.single() else { return };
    let Ok((camera, cam_transform)) = cameras.single() else { return };

    // Collect this frame's press positions (window/logical coordinates).
    let mut presses: Vec<Vec2> = Vec::new();
    if mouse.just_pressed(MouseButton::Left) {
        if let Some(cursor) = window.cursor_position() {
            presses.push(cursor);
        }
    }
    for touch in touches.iter_just_pressed() {
        presses.push(touch.position());
    }

    for screen in presses {
        let Ok(world) = camera.viewport_to_world_2d(cam_transform, screen) else {
            continue;
        };
        for (btn, transform) in &buttons {
            let pos = transform.translation.truncate();
            let half = Vec2::new(BTN_W, BTN_H) * 0.5;
            if (world.x - pos.x).abs() > half.x || (world.y - pos.y).abs() > half.y {
                continue;
            }
            match btn {
                Btn::Next if table.phase == Phase::HandOver => table.start_hand(),
                Btn::Fold if active(&table, Btn::Fold) => table.human_action(Action::Fold),
                Btn::Call if active(&table, Btn::Call) => table.human_action(Action::CheckCall),
                Btn::Raise if active(&table, Btn::Raise) => table.human_action(Action::BetRaise),
                _ => {}
            }
        }
    }
}

/// Whether a betting button is currently usable.
fn active(table: &Table, kind: Btn) -> bool {
    if table.phase != Phase::Betting || table.to_act != YOU {
        return false;
    }
    match kind {
        Btn::Raise => table.can_raise(),
        Btn::Fold | Btn::Call => true,
        Btn::Next => false,
    }
}

// ---------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------

fn redraw(
    mut commands: Commands,
    mut table: ResMut<Table>,
    old_cards: Query<Entity, With<CardVisual>>,
    mut texts: ParamSet<(
        Query<&mut Text2d, With<GameLabel>>,
        Query<&mut Text2d, With<PotText>>,
        Query<&mut Text2d, With<StatusText>>,
        Query<&mut Text2d, With<ShowdownText>>,
        Query<(&BtnLabel, &mut Text2d)>,
    )>,
    mut btn_sprites: Query<(&Btn, &mut Sprite)>,
    ui_font: Res<UiFont>,
) {
    if !table.dirty {
        return;
    }
    let font = &ui_font.0;

    for e in &old_cards {
        commands.entity(e).despawn();
    }

    // Each player's row (name + stack + cards).
    for seat in 0..table.stacks.len() {
        draw_player(&mut commands, font, &table, seat);
    }
    // Community board for the flop games.
    if !table.board.is_empty() {
        draw_board(&mut commands, font, &table.board);
    }

    set_text(
        &mut texts.p0(),
        format!(
            "Hand {} — {} ({})",
            table.hand_num,
            table.variant.name(),
            table.variant.letter()
        ),
    );
    set_text(&mut texts.p1(), format!("Pot\n{}", table.current_pot()));
    set_text(&mut texts.p2(), table.message.clone());
    set_text(&mut texts.p3(), table.showdown_lines.join("\n"));

    // Update button labels + colors.
    for (label, mut text) in &mut texts.p4() {
        text.0 = match label.0 {
            Btn::Fold => "FOLD (F)".into(),
            Btn::Call => table.call_label(),
            Btn::Raise => {
                if table.phase == Phase::Betting {
                    table.raise_label()
                } else {
                    "BET / RAISE".into()
                }
            }
            Btn::Next => "NEXT HAND".into(),
        };
    }
    for (kind, mut sprite) in &mut btn_sprites {
        let on = if *kind == Btn::Next {
            table.phase == Phase::HandOver
        } else {
            active(&table, *kind)
        };
        sprite.color = button_color(*kind, on);
    }

    table.dirty = false;
}

fn set_text<F>(q: &mut Query<&mut Text2d, F>, s: String)
where
    F: bevy::ecs::query::QueryFilter,
{
    if let Ok(mut t) = q.single_mut() {
        t.0 = s;
    }
}

fn button_color(kind: Btn, on: bool) -> Color {
    if !on {
        return Color::srgb(0.22, 0.22, 0.26);
    }
    match kind {
        Btn::Fold => Color::srgb(0.72, 0.28, 0.24),
        Btn::Call => Color::srgb(0.22, 0.55, 0.82),
        Btn::Raise => Color::srgb(0.85, 0.6, 0.2),
        Btn::Next => Color::srgb(0.35, 0.62, 0.4),
    }
}

/// Draw one player's row: a two-line name/stack label plus their cards. An
/// opponent's cards stay face down until they're publicly up or it's showdown;
/// a folded player's whole row is dimmed and shown face down.
fn draw_player(commands: &mut Commands, font: &Handle<Font>, table: &Table, seat: usize) {
    let y = seat_row_y(seat);
    let folded = table.folded[seat];
    let your_turn = table.phase == Phase::Betting && table.to_act == seat;

    let dealer = if seat == table.button { " (D)" } else { "" };
    let tail = if folded { "folded" } else { "" };
    let label = format!("{}{}\n${}  {}", NAMES[seat], dealer, table.stacks[seat], tail);
    let color = if folded {
        Color::srgb(0.5, 0.5, 0.5)
    } else if your_turn {
        Color::srgb(1.0, 0.85, 0.3)
    } else {
        Color::WHITE
    };
    spawn_text(commands, font, &label, 19.0, color, ROW_LEFT, y, CardVisual);

    for (i, card) in table.cards[seat].iter().enumerate() {
        let x = CARD_X0 + i as f32 * (CARD_W + CARD_GAP);
        let visible = !folded
            && (seat == YOU || table.revealed || table.up[seat].get(i).copied().unwrap_or(false));
        spawn_card(commands, font, *card, x, y, !visible);
    }
}

/// Lay the community board out centered (slightly right of screen center).
fn draw_board(commands: &mut Commands, font: &Handle<Font>, board: &[Card]) {
    let n = board.len() as f32;
    let span = n * CARD_W + (n - 1.0).max(0.0) * CARD_GAP;
    let start = 70.0 - span / 2.0 + CARD_W / 2.0;
    for (i, card) in board.iter().enumerate() {
        let x = start + i as f32 * (CARD_W + CARD_GAP);
        spawn_card(commands, font, *card, x, BOARD_Y, false);
    }
}

fn spawn_card(commands: &mut Commands, font: &Handle<Font>, card: Card, x: f32, y: f32, face_down: bool) {
    if face_down {
        commands
            .spawn((
                Sprite {
                    color: Color::srgb(0.15, 0.2, 0.55),
                    custom_size: Some(Vec2::new(CARD_W, CARD_H)),
                    ..default()
                },
                Transform::from_xyz(x, y, 0.0),
                CardVisual,
            ))
            .with_children(|p| {
                p.spawn((
                    Text2d::new("\u{2660}"),
                    text_font(font, 40.0),
                    TextColor(Color::srgb(0.4, 0.46, 0.8)),
                    Transform::from_xyz(0.0, 0.0, 1.0),
                ));
            });
        return;
    }

    let ink = if card.suit.is_red() {
        Color::srgb(0.8, 0.1, 0.1)
    } else {
        Color::srgb(0.05, 0.05, 0.05)
    };
    let label = card.label();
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
            p.spawn((
                Text2d::new(label),
                text_font(font, 28.0),
                TextColor(ink),
                Transform::from_xyz(0.0, 0.0, 1.0),
            ));
            p.spawn((
                Text2d::new(corner),
                text_font(font, 15.0),
                TextColor(ink),
                Transform::from_xyz(-CARD_W / 2.0 + 17.0, CARD_H / 2.0 - 14.0, 1.0),
            ));
        });
}

// ---------------------------------------------------------------------------
// Audio
// ---------------------------------------------------------------------------

fn play_pending_sounds(mut commands: Commands, assets: Res<AudioAssets>, mut table: ResMut<Table>) {
    if table.pending.is_empty() {
        return;
    }
    let sounds: Vec<Sfx> = table.pending.drain(..).collect();
    for sfx in sounds {
        play_sfx(&mut commands, &assets, sfx);
    }
}
