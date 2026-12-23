//! Phone controls. They appear after the first touch, so a computer never
//! sees them. Left stick moves, dragging anywhere else looks around, and the
//! buttons press the same keys the keyboard does.

use crate::types::*;
use crate::Screen;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

#[derive(Resource, Default)]
pub struct Phone {
    pub active: bool,
    /// keys we are holding down, so we never release a real keyboard key
    held: Vec<KeyCode>,
    stick: Option<u64>,
    /// picked once per tap, so holding STYLE does not race through them all
    style: Option<KeyCode>,
}

#[derive(Component)]
pub struct Pad;
#[derive(Component)]
pub struct Knob;
#[derive(Component)]
pub struct Sideways;

// all sizes are in UI units; positions are from the bottom corners
const STICK: (f32, f32, f32) = (140.0, 140.0, 95.0);
const BUTTONS: [(&str, f32, f32, f32); 8] = [
    ("AUTO", 560.0, 55.0, 38.0),
    ("PAINT", 110.0, 120.0, 72.0),
    ("JUMP", 265.0, 80.0, 52.0),
    ("CLIMB", 262.0, 200.0, 52.0),
    ("STYLE", 120.0, 265.0, 52.0),
    ("CANS", 375.0, 55.0, 38.0),
    ("PASTE", 465.0, 55.0, 38.0),
    ("?", 372.0, 150.0, 32.0),
];

fn next_style(now: GraffitiKind) -> KeyCode {
    match now {
        GraffitiKind::Tag => KeyCode::Digit2,
        GraffitiKind::ThrowUp => KeyCode::Digit3,
        GraffitiKind::Piece => KeyCode::Digit4,
        GraffitiKind::Poster => KeyCode::Digit5,
        GraffitiKind::Sticker => KeyCode::Digit1,
    }
}

/// Runs right after Bevy has read the real input.
pub fn input(
    touches: Res<Touches>,
    screen: Res<State<Screen>>,
    paint: Res<PaintState>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut phone: ResMut<Phone>,
    mut scale: ResMut<UiScale>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut rig: ResMut<CameraRig>,
    mut knobs: Query<&mut Node, With<Knob>>,
) {
    let Ok(window) = windows.single() else { return };
    let (w, h) = (window.width(), window.height());
    if touches.iter_just_pressed().next().is_some() {
        phone.active = true;
    }
    // in a browser, size the screen before the first tap, so nothing moves under the finger
    let s = (h.min(w) / 600.0).clamp(0.55, 1.0);
    if phone.active || cfg!(target_arch = "wasm32") {
        scale.0 = s;
    }
    if !phone.active || *screen.get() != Screen::Playing {
        return;
    }

    let mut want = Vec::new();
    let stick_at = Vec2::new(STICK.0 * s, h - STICK.1 * s);
    let mut push = Vec2::ZERO;
    if phone.stick.is_some_and(|id| touches.get_pressed(id).is_none()) {
        phone.stick = None;
    }
    for t in touches.iter() {
        let from = t.start_position();
        if phone.stick.is_none() && from.distance(stick_at) < STICK.2 * s * 1.5 {
            phone.stick = Some(t.id());
        }
        if phone.stick == Some(t.id()) {
            push = ((t.position() - stick_at) / (STICK.2 * s)).clamp_length_max(1.0);
            continue;
        }
        let button = BUTTONS.iter().find(|(_, x, y, r)| {
            from.distance(Vec2::new(w - x * s, h - y * s)) < r * s * 1.15
        });
        match button {
            Some((name, ..)) => want.push(match *name {
                "PAINT" => KeyCode::KeyF,
                "JUMP" => KeyCode::Space,
                "CLIMB" => KeyCode::KeyE,
                "STYLE" => {
                    if touches.just_pressed(t.id()) {
                        phone.style = Some(next_style(paint.selected));
                    }
                    match phone.style {
                        Some(key) => key,
                        None => continue,
                    }
                }
                "CANS" => KeyCode::KeyB,
                "PASTE" => KeyCode::KeyV,
                "AUTO" => KeyCode::KeyP,
                _ => KeyCode::KeyH,
            }),
            None => {
                let d = t.delta();
                rig.yaw -= d.x * 0.008;
                rig.pitch = (rig.pitch + d.y * 0.006).clamp(-0.15, 1.05);
            }
        }
    }
    if push.y < -0.35 { want.push(KeyCode::KeyW); }
    if push.y > 0.35 { want.push(KeyCode::KeyS); }
    if push.x < -0.35 { want.push(KeyCode::KeyA); }
    if push.x > 0.35 { want.push(KeyCode::KeyD); }
    if push.length() > 0.97 { want.push(KeyCode::ShiftLeft); }

    for key in phone.held.clone() {
        if !want.contains(&key) {
            keys.release(key);
        }
    }
    for &key in &want {
        if !phone.held.contains(&key) {
            keys.press(key);
        }
    }
    phone.held = want;

    for mut node in &mut knobs {
        node.left = Val::Px(STICK.2 - 40.0 + push.x * STICK.2 * 0.7);
        node.top = Val::Px(STICK.2 - 40.0 + push.y * STICK.2 * 0.7);
    }
}

fn circle(r: f32) -> (Node, BorderRadius, BackgroundColor) {
    (
        Node {
            position_type: PositionType::Absolute,
            width: Val::Px(r * 2.0),
            height: Val::Px(r * 2.0),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BorderRadius::MAX,
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.45)),
    )
}

/// Draws the stick and buttons once a phone is in use.
pub fn draw(
    mut commands: Commands,
    phone: Res<Phone>,
    windows: Query<&Window, With<PrimaryWindow>>,
    pads: Query<(), With<Pad>>,
    mut sideways: Query<&mut Node, With<Sideways>>,
) {
    if !phone.active {
        return;
    }
    let upright = windows.iter().any(|w| w.height() > w.width());
    for mut node in &mut sideways {
        node.display = if upright { Display::Flex } else { Display::None };
    }
    if !pads.is_empty() {
        return;
    }
    let (mut node, round, colour) = circle(STICK.2);
    node.left = Val::Px(STICK.0 - STICK.2);
    node.bottom = Val::Px(STICK.1 - STICK.2);
    commands.spawn((node, round, colour, Pad)).with_children(|p| {
        let (mut knob, round, _) = circle(40.0);
        knob.left = Val::Px(STICK.2 - 40.0);
        knob.top = Val::Px(STICK.2 - 40.0);
        p.spawn((knob, round, BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.6)), Knob));
    });
    for (name, x, y, r) in BUTTONS {
        let (mut node, round, colour) = circle(r);
        node.right = Val::Px(x - r);
        node.bottom = Val::Px(y - r);
        commands.spawn((node, round, colour, Pad)).with_children(|p| {
            p.spawn((Text::new(name), TextFont { font_size: (r * 0.42).max(16.0), ..default() }, TextColor(Color::WHITE)));
        });
    }
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                display: Display::None,
                ..default()
            },
            BackgroundColor(Color::srgb(0.08, 0.07, 0.10)),
            GlobalZIndex(10),
            Sideways,
        ))
        .with_children(|p| {
            p.spawn((Text::new("Turn your phone sideways"), TextFont { font_size: 34.0, ..default() }, TextColor(Color::WHITE)));
        });
}
