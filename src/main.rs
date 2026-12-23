//! ALL CITY - an 8-player open-world graffiti game in Rust + Bevy.
//!
//! Run:  cargo run
//!
//! You + 7 rivals (bots filling the lobby) in a climbable city.
//! Tags, throw-ups, pieces, posters, stickers. Anyone can go over
//! anyone; bigger work over smaller work is legit, a tag over a
//! piece is a cross-out and starts beef. Story mode + side missions.
//! Ground walls, scaffold walls, heaven spots, rooftops, billboards.

mod art;
mod bots;
mod city;
mod graffiti;
mod missions;
mod nav;
mod net;
mod player;
mod types;
mod ui;

use bevy::prelude::*;
use types::*;

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut walls: ResMut<Walls>,
    mut buildings: ResMut<Buildings>,
    mut climbables: ResMut<Climbables>,
    mut platforms: ResMut<Platforms>,
    mut nav: ResMut<nav::NavGrid>,
    mut log: ResMut<Log>,
    session: Res<net::Session>,
) {
    commands.insert_resource(ClearColor(Color::srgb(0.55, 0.75, 0.92)));

    commands.spawn((
        DirectionalLight {
            illuminance: 12_000.0,
            shadows_enabled: true,
            ..default()
        },
        Transform::from_rotation(Quat::from_euler(EulerRot::XYZ, -0.95, 0.55, 0.0)),
    ));

    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(0.0, 8.0, 28.0).looking_at(Vec3::new(0.0, 2.0, 0.0), Vec3::Y),
        MainCamera,
    ));

    city::spawn_city(
        &mut commands, &mut meshes, &mut materials,
        &mut walls, &mut buildings, &mut climbables, &mut platforms,
    );
    *nav = nav::NavGrid::build(&buildings.0, &platforms.0);
    player::spawn_players(&mut commands, &mut meshes, &mut materials,
        session.local_id, &session.local_tag);
    ui::spawn_hud(&mut commands);

    log.push("ALL CITY. 8 writers, one city. First to run it wins.".to_string());
    log.push("Paint the plaza containers, then climb. Billboards pay triple.".to_string());
    log.push(format!("City built: {} paintable walls, {} ladders.",
        walls.0.len(), climbables.0.len()));
}

fn main() {
    // solo, host or join: see net.rs. A join connects before the window opens.
    let args: Vec<String> = std::env::args().skip(1).collect();
    let session = match net::Session::from_args(&args) {
        Ok(s) => s,
        Err(why) => {
            eprintln!("{why}");
            std::process::exit(1);
        }
    };

    App::new()
        .insert_resource(session)
        .init_resource::<PaintQueue>()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "ALL CITY - Graffiti Wars (8 players)".into(),
                resolution: (1280.0, 720.0).into(),
                ..default()
            }),
            ..default()
        }))
        .init_resource::<Walls>()
        .init_resource::<Buildings>()
        .init_resource::<Climbables>()
        .init_resource::<Platforms>()
        .init_resource::<nav::NavGrid>()
        .init_resource::<art::ArtCache>()
        .init_resource::<PaintState>()
        .init_resource::<CameraRig>()
        .init_resource::<EventQueue>()
        .init_resource::<Log>()
        .init_resource::<missions::StoryState>()
        .insert_resource(Rng(0x9E37_79B9_7F4A_7C15))
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            (
                net::receive,
                player::player_movement,
                player::camera_follow,
                graffiti::graffiti_input,
                bots::bot_ai,
                graffiti::commit_paints,
                missions::missions_system,
                player::upkeep,
                net::send,
                ui::hud_update,
                art::deliver_art,
            )
                .chain(),
        )
        .run();
}
