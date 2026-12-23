//! Title screen: your name, solo / host / join. Mouse or keyboard.

use crate::net::{Session, DEFAULT_PORT};
use crate::types::LOCAL_TAG;
use crate::writers;
use crate::Screen;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;

const NAME: usize = 0;
const SOLO: usize = 1;
const HOST: usize = 2;
const ADDRESS: usize = 3;
const JOIN: usize = 4;
const QUIT: usize = 5;
/// a browser cannot open network sockets, so it only gets the first two rows
const ROWS: usize = if cfg!(target_arch = "wasm32") { 2 } else { 6 };

#[derive(Resource)]
pub struct Menu {
    name: String,
    address: String,
    row: usize,
    message: String,
    /// frames left before a join starts, so "Connecting" gets drawn first
    connecting: u8,
}

impl Default for Menu {
    fn default() -> Self {
        Self { name: LOCAL_TAG.into(), address: String::new(), row: SOLO, message: String::new(), connecting: 0 }
    }
}

#[derive(Component)]
pub struct MenuThing;
#[derive(Component)]
pub struct Row(usize);
#[derive(Component)]
pub struct Label(usize);
#[derive(Component)]
pub struct Message;
#[derive(Component)]
pub struct Pick(usize);

fn line(text: &str, size: f32, colour: Color) -> (Text, TextFont, TextColor) {
    (Text::new(text), TextFont { font_size: size, ..default() }, TextColor(colour))
}

pub fn open(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    commands.spawn((Camera2d, MenuThing));
    commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: Val::Px(10.0),
                ..default()
            },
            BackgroundColor(Color::srgb(0.08, 0.07, 0.10)),
            MenuThing,
        ))
        .with_children(|root| {
            root.spawn(line("ALL CITY", 64.0, Color::srgb(0.95, 0.15, 0.20)));
            root.spawn(line("GRAFFITI WARS", 28.0, Color::srgb(1.0, 0.80, 0.05)));
            for i in 0..ROWS {
                if i == SOLO {
                    spawn_picks(root, &mut images);
                }
                root.spawn((
                    Button,
                    Row(i),
                    Node {
                        width: Val::Px(460.0),
                        padding: UiRect::all(Val::Px(10.0)),
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    BackgroundColor(Color::BLACK),
                ))
                .with_children(|b| {
                    b.spawn((line("", 24.0, Color::WHITE), Label(i)));
                });
            }
            root.spawn((line("", 18.0, Color::srgb(0.75, 0.75, 0.8)), Message));
        });
}

/// character select: the eight front views
fn spawn_picks(root: &mut ChildSpawnerCommands, images: &mut Assets<Image>) {
    root.spawn(Node { column_gap: Val::Px(6.0), ..default() }).with_children(|row| {
        for i in 0..8 {
            row.spawn((
                Button,
                Pick(i),
                Node { padding: UiRect::all(Val::Px(4.0)), ..default() },
                BackgroundColor(Color::BLACK),
            ))
            .with_children(|b| {
                let size = Node { width: Val::Px(64.0), height: Val::Px(128.0), ..default() };
                match writers::portrait(i) {
                    Some(img) => b.spawn((ImageNode::new(images.add(img)), size)),
                    None => b.spawn((size, BackgroundColor(writers::colour_of_writer(i)))),
                };
            });
        }
    });
}

pub fn close(mut commands: Commands, things: Query<Entity, With<MenuThing>>) {
    for e in &things {
        commands.entity(e).despawn();
    }
}

#[allow(clippy::too_many_arguments)]
pub fn update(
    mut menu: ResMut<Menu>,
    mut typed: EventReader<KeyboardInput>,
    mut commands: Commands,
    mut next: ResMut<NextState<Screen>>,
    mut exit: EventWriter<AppExit>,
    clicked: Query<(&Interaction, &Row), Changed<Interaction>>,
    mut rows: Query<(&Row, &mut BackgroundColor), Without<Pick>>,
    mut labels: Query<(&Label, &mut Text), Without<Message>>,
    mut message: Query<&mut Text, With<Message>>,
    picked: Query<(&Interaction, &Pick), Changed<Interaction>>,
    mut picks: Query<(&Pick, &mut BackgroundColor), Without<Row>>,
) {
    for (interaction, pick) in &picked {
        if *interaction == Interaction::Pressed {
            writers::choose(pick.0);
        }
    }
    let mut go = None;
    for ev in typed.read() {
        if !ev.state.is_pressed() || menu.connecting > 0 {
            continue;
        }
        let row = menu.row;
        match &ev.logical_key {
            Key::ArrowUp => menu.row = (row + ROWS - 1) % ROWS,
            Key::ArrowDown | Key::Tab => menu.row = (row + 1) % ROWS,
            Key::Enter => go = Some(row),
            Key::ArrowLeft => writers::choose(writers::chosen() + 7),
            Key::ArrowRight => writers::choose(writers::chosen() + 1),
            Key::Backspace => {
                if row == NAME { menu.name.pop(); }
                if row == ADDRESS { menu.address.pop(); }
            }
            Key::Character(s) => {
                for c in s.chars() {
                    if row == NAME && c.is_ascii_alphanumeric() && menu.name.len() < 8 {
                        menu.name.push(c.to_ascii_uppercase());
                    }
                    if row == ADDRESS && (c.is_ascii_alphanumeric() || ".:-".contains(c)) && menu.address.len() < 60 {
                        menu.address.push(c);
                    }
                }
            }
            _ => {}
        }
    }
    // a click acts once; clicking a text box only selects it
    for (interaction, row) in &clicked {
        if *interaction == Interaction::Pressed && menu.connecting == 0 {
            menu.row = row.0;
            if row.0 != NAME && row.0 != ADDRESS {
                go = Some(row.0);
            }
        }
    }

    let mut start = None;
    match go {
        Some(SOLO) => {
            let mut s = Session::solo();
            s.local_tag = crate::net::clean_tag(&menu.name);
            start = Some(s);
        }
        Some(HOST) => match Session::host(&menu.name, DEFAULT_PORT) {
            Ok(s) => start = Some(s),
            Err(e) => menu.message = format!("Cannot host: {e}"),
        },
        Some(JOIN) if menu.address.is_empty() => {
            menu.row = ADDRESS;
            menu.message = "Type the host's address first.".into();
        }
        Some(JOIN) => {
            menu.message = format!("Connecting to {}...", menu.address);
            menu.connecting = 3;
        }
        Some(QUIT) => {
            exit.write(AppExit::Success);
        }
        Some(row) => menu.row = row + 1,
        None => {}
    }
    if menu.connecting > 0 {
        menu.connecting -= 1;
        if menu.connecting == 0 {
            match Session::join(&menu.address, &menu.name) {
                Ok(s) => start = Some(s),
                Err(e) => menu.message = format!("Cannot join: {e}"),
            }
        }
    }
    if let Some(session) = start {
        // online games keep the writers in slot order on every machine
        if go != Some(SOLO) {
            writers::choose(0);
        }
        commands.insert_resource(session);
        next.set(Screen::Playing);
    }

    for (row, mut bg) in &mut rows {
        bg.0 = if row.0 == menu.row { Color::srgb(0.75, 0.10, 0.16) } else { Color::srgb(0.17, 0.16, 0.20) };
    }
    for (pick, mut bg) in &mut picks {
        bg.0 = if pick.0 == writers::chosen() { Color::srgb(0.95, 0.15, 0.20) } else { Color::srgb(0.30, 0.29, 0.34) };
    }
    for (label, mut text) in &mut labels {
        let cursor = if label.0 == menu.row { "_" } else { "" };
        **text = match label.0 {
            NAME => format!("Your name: {}{cursor}", menu.name),
            SOLO => "Play solo".into(),
            HOST => "Host a game".into(),
            ADDRESS => format!("Host address: {}{cursor}", menu.address),
            JOIN => "Join a game".into(),
            _ => "Quit".into(),
        };
    }
    for mut text in &mut message {
        **text = if menu.message.is_empty() {
            if cfg!(target_arch = "wasm32") {
                "Pick a writer, then Play. Online play is in the computer download.".into()
            } else {
                "Pick a writer. Arrows and Enter, or click. To join, type the host's address.".into()
            }
        } else {
            menu.message.clone()
        };
    }
}
