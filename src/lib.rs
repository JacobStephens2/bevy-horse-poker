//! HORSE poker in Bevy 0.18 — a heads-up game against an AI named Riley that
//! rotates through the five HORSE variants one hand at a time.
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
use cards::Card;
use horse::{Action, Phase, Table, YOU};

// ---------------------------------------------------------------------------
// Layout
// ---------------------------------------------------------------------------

const CARD_W: f32 = 78.0;
const CARD_H: f32 = 112.0;
const CARD_GAP: f32 = 14.0;
const RILEY_Y: f32 = 175.0;
const BOARD_Y: f32 = 25.0;
const YOU_Y: f32 = -160.0;
const ROW_LEFT: f32 = -470.0;

const BTN_W: f32 = 150.0;
const BTN_H: f32 = 50.0;
const BTN_Y: f32 = -330.0;
const BTN_XS: [f32; 4] = [-360.0, -180.0, 0.0, 220.0];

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
#[derive(Component)]
struct YouInfo;
#[derive(Component)]
struct RileyInfo;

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
                title: "HORSE Poker".to_string(),
                resolution: (1100u32, 820u32).into(),
                // Mobile: take the whole screen and respect notches.
                resizable: true,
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
    let white = Color::WHITE;

    spawn_text(&mut commands, &font, "HORSE POKER", 36.0, gold, 0.0, 370.0, ());
    spawn_text(&mut commands, &font, "", 24.0, gold, 0.0, 325.0, GameLabel);

    spawn_text(&mut commands, &font, "", 22.0, white, ROW_LEFT, RILEY_Y, RileyInfo);
    spawn_text(&mut commands, &font, "", 22.0, white, ROW_LEFT, YOU_Y, YouInfo);

    spawn_text(&mut commands, &font, "", 24.0, Color::srgb(1.0, 0.92, 0.6), 0.0, 95.0, PotText);
    spawn_text(&mut commands, &font, "", 24.0, Color::srgb(1.0, 0.96, 0.78), 0.0, -255.0, StatusText);
    spawn_text(&mut commands, &font, "", 19.0, Color::srgb(0.85, 0.95, 0.85), 330.0, 70.0, ShowdownText);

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
        Query<&mut Text2d, With<YouInfo>>,
        Query<&mut Text2d, With<RileyInfo>>,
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

    // Riley's hand (hidden cards face down unless shown or at showdown).
    draw_hand(&mut commands, font, &table.cards[1], &table.up[1], RILEY_Y, 1, table.revealed);
    // Community board for the flop games.
    if !table.board.is_empty() {
        let ups = vec![true; table.board.len()];
        draw_hand(&mut commands, font, &table.board, &ups, BOARD_Y, 9, true);
    }
    // Your hand (always face up to you).
    draw_hand(&mut commands, font, &table.cards[0], &table.up[0], YOU_Y, 0, true);

    set_text(
        &mut texts.p0(),
        format!(
            "Hand {} — {} ({})",
            table.hand_num,
            table.variant.name(),
            table.variant.letter()
        ),
    );
    set_text(&mut texts.p1(), format!("Pot: {}", table.current_pot()));
    set_text(&mut texts.p2(), table.message.clone());
    set_text(&mut texts.p3(), table.showdown_lines.join("\n"));
    set_text(&mut texts.p4(), format!("You    ${}", table.stacks[0]));
    set_text(&mut texts.p5(), format!("Riley    ${}", table.stacks[1]));

    // Update button labels + colors.
    for (label, mut text) in &mut texts.p6() {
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
            Btn::Next => "NEXT HAND (Space)".into(),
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

/// Lay a hand out left-to-right starting near the row's left edge.
fn draw_hand(
    commands: &mut Commands,
    font: &Handle<Font>,
    hand: &[Card],
    up: &[bool],
    y: f32,
    owner: usize,
    reveal: bool,
) {
    for (i, card) in hand.iter().enumerate() {
        let x = ROW_LEFT + 95.0 + i as f32 * (CARD_W + CARD_GAP);
        // Your own cards (owner 0) and the board (owner 9) are always visible.
        let visible = owner == 0 || owner == 9 || reveal || up.get(i).copied().unwrap_or(false);
        spawn_card(commands, font, *card, x, y, !visible);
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
