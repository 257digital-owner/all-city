//! Auto play: the game plays your writer for you and writes a test log.
//! P (or the AUTO button on a phone) switches it on and off.
//! `all_city_graffiti bot 600` plays for 600 seconds, then quits.

use crate::net::Session;
use crate::types::*;
use bevy::prelude::*;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

#[derive(Resource, Default)]
pub struct AutoPlay {
    pub on: bool,
    /// quit after this many seconds (command line test runs)
    pub limit: Option<f32>,
    ran: f32,
    status_in: f32,
    frames: u32,
    worst_frame: f32,
    since_status: f32,
}

static RECORDING: AtomicBool = AtomicBool::new(false);
static CLOCK: AtomicU32 = AtomicU32::new(0);
pub const FILE: &str = "bot-test.log";

/// One line of the test log. Does nothing unless auto play is running.
pub fn record(line: impl AsRef<str>) {
    if !RECORDING.load(Ordering::Relaxed) {
        return;
    }
    let t = CLOCK.load(Ordering::Relaxed) as f32 / 10.0;
    let text = format!("[{t:8.1}s] {}", line.as_ref().replace('\n', " "));
    // the web page collects these from the browser console
    info!("BOTLOG {text}");
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(FILE) {
            let _ = writeln!(f, "{text}");
        }
    }
}

fn status(player: &Player, at: Vec3, works: usize, auto: &AutoPlay) {
    let fps = if auto.since_status > 0.0 { auto.frames as f32 / auto.since_status } else { 0.0 };
    record(format!(
        "STATUS pos=({:.0},{:.1},{:.0}) fame={} money={} cans={} posters={} stickers={} heat={:.0} works_up={works} fps={fps:.0} worst_frame={:.0}ms",
        at.x, at.y, at.z, player.fame, player.money, player.cans, player.posters,
        player.stickers, player.heat, auto.worst_frame * 1000.0
    ));
}

pub fn run(
    mut commands: Commands,
    time: Res<Time<Real>>,
    keys: Res<ButtonInput<KeyCode>>,
    session: Res<Session>,
    mut auto: ResMut<AutoPlay>,
    mut log: ResMut<Log>,
    mut rig: ResMut<CameraRig>,
    mut me: Query<(Entity, &Transform, &Player, &mut Motor, Has<Bot>), With<LocalPlayer>>,
    works: Query<&Graffiti>,
    mut exit: EventWriter<AppExit>,
) {
    let Ok((entity, at, player, mut motor, driven)) = me.single_mut() else { return };
    let up = || works.iter().filter(|g| g.active).count();

    if keys.just_pressed(KeyCode::KeyP) {
        if auto.on {
            status(player, at.translation, up(), &auto);
            record("AUTO PLAY OFF");
            RECORDING.store(false, Ordering::Relaxed);
            auto.on = false;
            commands.entity(entity).remove::<Bot>();
            log.push("Auto play off.");
            return;
        }
        if !session.authority() {
            log.push("Auto play only works solo or as the host.");
            return;
        }
        auto.on = true;
    }
    if !auto.on {
        return;
    }

    if !driven {
        // switching on: start a fresh log and hand the writer to the bot
        auto.ran = 0.0;
        auto.status_in = 0.0;
        auto.frames = 0;
        auto.since_status = 0.0;
        auto.worst_frame = 0.0;
        CLOCK.store(0, Ordering::Relaxed);
        RECORDING.store(true, Ordering::Relaxed);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = std::fs::remove_file(FILE);
        record(format!("AUTO PLAY ON writer={} platform={}/{} (street and alley walls only)",
            crate::writers::writer_of(player.id) + 1, std::env::consts::OS, std::env::consts::ARCH));
        motor.climbing = false;
        motor.climb_id = None;
        motor.vy = 0.0;
        commands.entity(entity).insert(Bot {
            target_wall: None,
            kind: GraffitiKind::Tag,
            paint_timer: 0.0,
            wait_timer: 0.5,
            path: Vec::new(),
            stuck_timer: 0.0,
            last_pos: at.translation,
        });
        log.push("Auto play on. P or AUTO to take back control.");
        return;
    }

    let dt = time.delta_secs();
    auto.ran += dt;
    auto.since_status += dt;
    auto.frames += 1;
    auto.worst_frame = auto.worst_frame.max(dt);
    CLOCK.store((auto.ran * 10.0) as u32, Ordering::Relaxed);

    // keep the camera behind the writer
    let heading = at.rotation.to_euler(EulerRot::YXZ).0;
    let turn = (heading - rig.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
        - std::f32::consts::PI;
    rig.yaw += turn * (dt * 2.0).min(1.0);

    auto.status_in -= dt;
    if auto.status_in <= 0.0 {
        status(player, at.translation, up(), &auto);
        if at.translation.y < -0.5 {
            record("WARNING writer is below the ground");
        }
        auto.status_in = 30.0;
        auto.frames = 0;
        auto.since_status = 0.0;
        auto.worst_frame = 0.0;
    }

    if auto.limit.is_some_and(|l| auto.ran >= l) {
        status(player, at.translation, up(), &auto);
        record("TEST RUN FINISHED");
        auto.limit = None;
        exit.write(AppExit::Success);
    }
}
