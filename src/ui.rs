//! In-game display: your stats and goals, the board, the feed, and what you
//! can do right now. H shows the controls; Esc frees the mouse.

use crate::missions::{objective_text, side_text, StoryState};
use crate::net::Session;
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
        commands.spawn((
            node,
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
            Text::new(""),
            TextFont { font_size: size, ..default() },
            TextColor(Color::WHITE),
            part,
        ));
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

pub fn lock_mouse(mut windows: Query<&mut Window, With<PrimaryWindow>>) {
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
    mut help: Local<bool>,
) {
    let Some(me) = players.iter().find(|p| p.is_local) else { return };
    if keys.just_pressed(KeyCode::KeyH) {
        *help = !*help;
    }
    let free = windows.iter().any(|w| w.cursor_options.grab_mode == CursorGrabMode::None);

    let mut board: Vec<(&str, i32, usize)> = players
        .iter()
        .map(|p| (p.tag.as_str(), p.fame, graffiti.iter().filter(|g| g.owner == p.id && g.active).count()))
        .collect();
    board.sort_by(|a, b| b.1.cmp(&a.1));

    for (part, mut text, mut node) in &mut panels {
        **text = match part {
            Hud::Stats => format!(
                "{}   fame {}   respect {}\n${}   heat {:.0}   cans {}   posters {}   stickers {}\n{}\n{}",
                me.tag, me.fame, me.respect, me.money, me.heat, me.cans, me.posters, me.stickers,
                objective_text(&story), side_text(&story),
            ),
            Hud::Board => {
                let rows: Vec<String> = board
                    .iter()
                    .enumerate()
                    .map(|(i, (tag, fame, up))| format!("{}. {tag}  {fame} fame  {up} up", i + 1))
                    .collect();
                format!("{}\n{}", session.status(), rows.join("\n"))
            }
            Hud::Feed => {
                let recent: Vec<&str> = log.0.iter().rev().take(4).map(String::as_str).collect();
                recent.join("\n")
            }
            Hud::Action => {
                let bar = if paint.progress > 0.0 {
                    let filled = ((paint.progress * 20.0) as usize).min(20);
                    format!("\n[{}{}]", "=".repeat(filled), "-".repeat(20 - filled))
                } else {
                    String::new()
                };
                format!("[{}]  {}{bar}\nH controls   Esc menu", paint.selected.label(), paint.prompt)
            }
            Hud::Help => {
                node.display = if *help || free { Display::Flex } else { Display::None };
                let mouse = if free { "\n\nMouse is free. Click or Esc to resume, Q to quit." } else { "" };
                format!(
                    "WASD move    Shift sprint    Space jump\nE climb ladder    Hold F paint\n\
                     1 tag  2 throw-up  3 piece  4 poster  5 sticker\nB buy cans    V buy posters and stickers{mouse}"
                )
            }
        };
    }
}
