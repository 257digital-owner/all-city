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
mod autoplay;
mod bots;
mod city;
mod graffiti;
mod looks;
mod menu;
mod missions;
mod nav;
mod net;
mod player;
mod touch;
mod types;
mod ui;
mod writers;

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
    mut images: ResMut<Assets<Image>>,
    session: Res<net::Session>,
) {
    commands.spawn((
        DirectionalLight {
            illuminance: 7_500.0,
            color: Color::srgb(1.0, 0.94, 0.82),
            // shadows cost too much in a phone browser
            shadows_enabled: !cfg!(target_arch = "wasm32"),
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
    player::spawn_players(&mut commands, &mut meshes, &mut materials, &mut images,
        session.local_id, &session.local_tag);
    ui::spawn_hud(&mut commands);

    log.push("ALL CITY. 8 writers, one city. First to run it wins.".to_string());
    log.push("Paint the plaza containers, then climb. Billboards pay triple.".to_string());
    log.push(format!("City built: {} paintable walls, {} ladders.",
        walls.0.len(), climbables.0.len()));
}

/// Title screen first, unless started with `-- host` or `-- join`.
#[derive(States, Default, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Screen {
    #[default]
    Menu,
    Playing,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // `bot [SECONDS]`: a solo game that plays itself and writes a test log
    let bot_run = (args.first().map(String::as_str) == Some("bot"))
        .then(|| args.get(1).and_then(|s| s.parse::<f32>().ok()).unwrap_or(600.0));
    let session = if bot_run.is_some() {
        Some(net::Session::solo())
    } else if args.is_empty() {
        None
    } else {
        match net::Session::from_args(&args) {
            Ok(s) => Some(s),
            Err(why) => {
                eprintln!("{why}");
                std::process::exit(1);
            }
        }
    };

    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "ALL CITY - Graffiti Wars".into(),
            resolution: (1280.0, 720.0).into(),
            fit_canvas_to_parent: true,
            ..default()
        }),
        ..default()
    }));
    match session {
        Some(s) => app.insert_resource(s).insert_state(Screen::Playing),
        None => app.init_state::<Screen>(),
    };
    let mut auto = autoplay::AutoPlay::default();
    auto.on = bot_run.is_some();
    auto.limit = bot_run;
    app.insert_resource(auto);
    app.init_resource::<PaintQueue>()
        .init_resource::<touch::Phone>()
        .add_systems(PreUpdate, touch::input.after(bevy::input::InputSystem))
        .add_systems(OnEnter(Screen::Playing), looks::load_sounds)
        .add_systems(
            Update,
            (looks::skin, looks::atmosphere, looks::outline, looks::play_sounds, looks::clear_the_lens)
                .run_if(in_state(Screen::Playing)),
        )
        .add_systems(Update, touch::draw.run_if(in_state(Screen::Playing)))
        .init_resource::<menu::Menu>()
        .init_resource::<art::ArtCache>()
        .init_resource::<nav::NavGrid>()
        .init_resource::<Walls>()
        .init_resource::<Buildings>()
        .init_resource::<Climbables>()
        .init_resource::<Platforms>()
        .init_resource::<PaintState>()
        .init_resource::<CameraRig>()
        .init_resource::<EventQueue>()
        .init_resource::<Log>()
        .init_resource::<missions::StoryState>()
        .insert_resource(Rng(0x9E37_79B9_7F4A_7C15))
        .add_systems(OnEnter(Screen::Menu), menu::open)
        .add_systems(OnExit(Screen::Menu), menu::close)
        .add_systems(Update, menu::update.run_if(in_state(Screen::Menu)))
        .add_systems(OnEnter(Screen::Playing), (setup, ui::lock_mouse))
        .add_systems(
            Update,
            (
                net::receive,
                ui::mouse_and_quit,
                player::player_movement,
                player::camera_follow,
                graffiti::graffiti_input,
                autoplay::run,
                bots::bot_ai,
                graffiti::commit_paints,
                missions::missions_system,
                player::upkeep,
                writers::animate,
                net::send,
                ui::hud_update,
                art::deliver_art,
            )
                .chain()
                .run_if(in_state(Screen::Playing)),
        )
        .run();
}
