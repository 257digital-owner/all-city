use crate::missions::{objective_text, side_text, StoryState};
use crate::net::Session;
use crate::types::*;
use bevy::prelude::*;

pub fn spawn_hud(commands: &mut Commands) {
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(10.0),
            top: Val::Px(10.0),
            padding: UiRect::all(Val::Px(10.0)),
            max_width: Val::Px(620.0),
            ..default()
        },
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.55)),
        Text::new("ALL CITY"),
        TextFont { font_size: 16.0, ..default() },
        TextColor(Color::WHITE),
        HudText,
    ));
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Percent(49.6),
            top: Val::Percent(48.5),
            ..default()
        },
        Text::new("+"),
        TextFont { font_size: 22.0, ..default() },
        TextColor(Color::WHITE),
    ));
}

pub fn hud_update(
    paint: Res<PaintState>,
    story: Res<StoryState>,
    log: Res<Log>,
    session: Res<Session>,
    players: Query<&Player>,
    graffiti: Query<&Graffiti>,
    mut hud: Query<&mut Text, With<HudText>>,
) {
    let Some(me) = players.iter().find(|p| p.is_local) else { return };

    let mut board: Vec<(String, i32, usize)> = players
        .iter()
        .map(|p| {
            let active = graffiti.iter().filter(|g| g.owner == p.id && g.active).count();
            (format!("{} [{}]", p.name, p.tag), p.fame, active)
        })
        .collect();
    board.sort_by(|a, b| b.1.cmp(&a.1));
    let board_text: Vec<String> = board
        .iter()
        .enumerate()
        .map(|(i, (name, fame, active))| format!("{}. {} - {} fame, {} up", i + 1, name, fame, active))
        .collect();

    let progress_bar = if paint.progress > 0.0 {
        let filled = (paint.progress * 20.0) as usize;
        format!("\n[{}>{}] painting {}...",
            "=".repeat(filled), " ".repeat(20usize.saturating_sub(filled)), paint.selected.label())
    } else {
        String::new()
    };

    let recent: Vec<&str> = log.0.iter().rev().take(5).map(|s| s.as_str()).collect();

    for mut text in &mut hud {
        **text = format!(
            "ALL CITY - {} [{}]  fame {}  respect {}  ${}  heat {:.0}\n\
             cans {}  posters {}  stickers {}  tool: {} (1 tag 2 throw 3 piece 4 poster 5 sticker)\n\
             {}\n{}\n{}{}\n\
             WASD move  Shift sprint  Space jump  E climb  F paint  B buy cans  V buy paste  mouse camera\n\
             --- 8 PLAYER BOARD - {} ---\n{}\n--- FEED ---\n{}",
            me.name, me.tag, me.fame, me.respect, me.money, me.heat,
            me.cans, me.posters, me.stickers, paint.selected.label(),
            objective_text(&story),
            side_text(&story),
            paint.prompt,
            progress_bar,
            session.status(),
            board_text.join("\n"),
            recent.join("\n"),
        );
    }
}
