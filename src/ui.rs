//! In-game display: your stats and goals, the board, the feed, and what you
//! can do right now. H shows the controls; Esc frees the mouse.

use crate::missions::{objective_text, side_text, StoryState};
use crate::net::Session;
use crate::touch::Phone;
use crate::types::*;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, PrimaryWindow};

#[derive(Component, Clone, Copy, PartialEq)]
pub enum Hud {
    Stats,
    Board,
    Feed,
    Action,
    Help,
}

/// one coloured line of the fame board
#[derive(Component)]
pub struct BoardRow(usize);

pub fn spawn_hud(commands: &mut Commands) {
    let px = Val::Px;
    let panels = [
        (Hud::Stats, Node { left: px(10.0), top: px(10.0), max_width: px(560.0), ..default() }, 16.0),
        (Hud::Board, Node { right: px(10.0), top: px(10.0), ..default() }, 15.0),
        (Hud::Feed, Node { left: px(10.0), bottom: px(10.0), max_width: px(430.0), ..default() }, 14.0),
        (Hud::Action, Node { left: Val::Percent(36.0), bottom: px(110.0), max_width: px(420.0), ..default() }, 17.0),
        (Hud::Help, Node { left: Val::Percent(30.0), top: Val::Percent(30.0), display: Display::None, ..default() }, 18.0),
    ];
    for (part, mut node, size) in panels {
        node.position_type = PositionType::Absolute;
        node.padding = UiRect::all(px(8.0));
        let mut panel = commands.spawn((
            node,
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
            Text::new(""),
            TextFont { font_size: size, ..default() },
            TextColor(Color::WHITE),
            part,
        ));
        if part == Hud::Board {
            panel.with_children(|p| {
                for i in 0..MAX_PLAYERS {
                    p.spawn((TextSpan::default(), TextFont { font_size: size, ..default() },
                        TextColor(Color::WHITE), BoardRow(i)));
                }
            });
        }
    }
    commands.spawn((
        Node { position_type: PositionType::Absolute, left: Val::Percent(49.6), top: Val::Percent(48.5), ..default() },
        Text::new("+"),
        TextFont { font_size: 22.0, ..default() },
        TextColor(Color::WHITE),
    ));
}

fn grab(window: &mut Window, on: bool) {
    window.cursor_options.grab_mode = if on { CursorGrabMode::Locked } else { CursorGrabMode::None };
    window.cursor_options.visible = !on;
}

pub fn lock_mouse(phone: Res<Phone>, mut windows: Query<&mut Window, With<PrimaryWindow>>) {
    if phone.active {
        return;
    }
    for mut w in &mut windows {
        grab(&mut w, true);
    }
}

/// Esc frees the mouse, a click takes it back, Q quits while it is free.
pub fn mouse_and_quit(
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    mut exit: EventWriter<AppExit>,
) {
    for mut w in &mut windows {
        let free = w.cursor_options.grab_mode == CursorGrabMode::None;
        if keys.just_pressed(KeyCode::Escape) {
            grab(&mut w, free);
        } else if free && buttons.just_pressed(MouseButton::Left) {
            grab(&mut w, true);
        } else if free && keys.just_pressed(KeyCode::KeyQ) {
            exit.write(AppExit::Success);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn hud_update(
    keys: Res<ButtonInput<KeyCode>>,
    paint: Res<PaintState>,
    story: Res<StoryState>,
    log: Res<Log>,
    session: Res<Session>,
    players: Query<&Player>,
    graffiti: Query<&Graffiti>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut panels: Query<(&Hud, &mut Text, &mut Node)>,
    mut lines: Query<(&BoardRow, &mut TextSpan, &mut TextColor)>,
    mut help: Local<bool>,
    phone: Res<Phone>,
    auto: Res<crate::autoplay::AutoPlay>,
    time: Res<Time>,
    mut news: Local<(String, f32)>,
) {
    let Some(me) = players.iter().find(|p| p.is_local) else { return };
    if keys.just_pressed(KeyCode::KeyH) {
        *help = !*help;
    }
    let phone = phone.active;
    // the feed shows news for a few seconds, then gets out of the way
    let latest = log.0.last().cloned().unwrap_or_default();
    if news.0 != latest {
        *news = (latest, time.elapsed_secs());
    }
    let fresh = time.elapsed_secs() - news.1 < 7.0;
    let free = !phone && windows.iter().any(|w| w.cursor_options.grab_mode == CursorGrabMode::None);

    let mut board: Vec<(&str, i32, usize, Color)> = players
        .iter()
        .map(|p| (p.tag.as_str(), p.fame, graffiti.iter().filter(|g| g.owner == p.id && g.active).count(), p.color))
        .collect();
    board.sort_by(|a, b| b.1.cmp(&a.1));

    for (row, mut span, mut colour) in &mut lines {
        if let Some((tag, fame, up, outfit)) = board.get(row.0) {
            **span = format!("\n{}. {tag}  {fame} fame  {up} up", row.0 + 1);
            colour.0 = *outfit;
        }
    }

    for (part, mut text, mut node) in &mut panels {
        **text = match part {
            Hud::Stats => format!(
                "{}   fame {}   respect {}\n${}   heat {:.0}   cans {}   posters {}   stickers {}\n{}\n{}",
                me.tag, me.fame, me.respect, me.money, me.heat, me.cans, me.posters, me.stickers,
                objective_text(&story), side_text(&story),
            ),
            Hud::Board => {
                // on a phone it sits under the feed
                if phone {
                    node.top = Val::Px(95.0);
                }
                session.status()
            }
            Hud::Feed => {
                if phone {
                    node.left = Val::Auto;
                    node.bottom = Val::Auto;
                    node.right = Val::Px(10.0);
                    node.top = Val::Px(10.0);
                    node.max_width = Val::Px(360.0);
                }
                node.display = if fresh { Display::Flex } else { Display::None };
                let lines = if phone { 1 } else { 3 };
                let recent: Vec<&str> = log.0.iter().rev().take(lines).map(String::as_str).collect();
                recent.join("\n")
            }
            Hud::Action => {
                let bar = if paint.progress > 0.0 {
                    let filled = ((paint.progress * 20.0) as usize).min(20);
                    format!("\n[{}{}]", "=".repeat(filled), "-".repeat(20 - filled))
                } else {
                    String::new()
                };
                if phone {
                    // bottom middle, between the stick and the buttons
                    node.bottom = Val::Px(10.0);
                    node.left = Val::Percent(21.0);
                }
                let hint = if phone { "" } else { "   (H: controls)" };
                if auto.on {
                    format!("AUTO PLAY - recording a test log. {} to stop.", if phone { "Tap AUTO" } else { "Press P" })
                } else {
                    format!("[{}]  {}{bar}{hint}", paint.selected.label(), paint.prompt)
                }
            }
            Hud::Help => {
                node.display = if *help || free { Display::Flex } else { Display::None };
                let mouse = if free { "\n\nMouse is free. Click or Esc to resume, Q to quit." } else { "" };
                if phone {
                    node.left = Val::Percent(22.0);
                    "Left stick moves (push far to sprint). Drag to look.\n\
                     PAINT: hold at a wall.  STYLE: tag, throw-up, piece, poster, sticker.\n\
                     CLIMB: ladders.  CANS / PASTE: buy supplies.  AUTO: bot plays.  ?: close this."
                        .to_string()
                } else { format!(
                    "WASD move    Shift sprint    Space jump\nE climb ladder    Hold F paint\n\
                     1 tag  2 throw-up  3 piece  4 poster  5 sticker\nB buy cans    V buy posters and stickers\nP auto play (writes bot-test.log){mouse}"
                ) }
            }
        };
        if phone {
            // name the buttons, not the keys
            **text = text
                .replace("hold F", "hold PAINT")
                .replace("Hold F", "Hold PAINT")
                .replace("(E)", "(CLIMB)")
                .replace("B cans / V posters+stickers", "CANS / PASTE");
        }
    }
}
