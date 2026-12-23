//! Spawning (8 slots), third-person movement, jumping, ladder climbing
//! with rooftop mantle, and the follow camera.

use crate::net::Session;
use crate::types::*;
use bevy::input::mouse::MouseMotion;
use bevy::prelude::*;

pub fn spawn_point(id: u8) -> Vec3 {
    if id == 0 {
        return Vec3::new(0.0, 0.0, 16.0);
    }
    // ring inside the plaza containers (at 18 m two rivals spawned in one)
    let angle = id as f32 / MAX_PLAYERS as f32 * std::f32::consts::TAU;
    Vec3::new(angle.cos() * 7.0, 0.0, angle.sin() * 7.0)
}

pub fn spawn_players(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    local_id: u8,
    local_tag: &str,
) {
    for id in 0..MAX_PLAYERS as u8 {
        let (name, tag) = if id == local_id {
            ("You".to_string(), local_tag.to_string())
        } else if id == 0 {
            ("Host".to_string(), LOCAL_TAG.to_string())
        } else {
            let (n, t) = BOT_IDENTITIES[(id - 1) as usize];
            (n.to_string(), t.to_string())
        };
        let spawn = spawn_point(id);
        let color = player_color(id);

        let mut e = commands.spawn((
            Transform::from_translation(spawn),
            Visibility::default(),
            Player {
                id,
                name,
                tag,
                color,
                is_local: id == local_id,
                human: id == local_id || id == 0,
                fame: 0,
                respect: 50,
                money: 100,
                cans: 12,
                posters: 6,
                stickers: 20,
                heat: 0.0,
            },
            Motor::default(),
        ));
        if id == local_id {
            e.insert(LocalPlayer);
        }
        if id != 0 {
            e.insert(Bot {
                target_wall: None,
                kind: GraffitiKind::ThrowUp,
                paint_timer: 0.0,
                wait_timer: id as f32 * 1.7,
                path: Vec::new(),
                stuck_timer: 0.0,
                last_pos: spawn,
            });
        }
        // body parts as children; transform origin = feet.
        // Front is -Z: cap brim forward, backpack behind.
        e.with_children(|parent| {
            parent.spawn((
                Mesh3d(meshes.add(Capsule3d::new(0.34, 0.95))),
                MeshMaterial3d(materials.add(StandardMaterial {
                    base_color: color,
                    perceptual_roughness: 0.8,
                    ..default()
                })),
                Transform::from_xyz(0.0, 0.95, 0.0),
            ));
            parent.spawn((
                Mesh3d(meshes.add(Sphere::new(0.27))),
                MeshMaterial3d(materials.add(StandardMaterial {
                    base_color: Color::srgb(0.82, 0.62, 0.48),
                    perceptual_roughness: 0.7,
                    ..default()
                })),
                Transform::from_xyz(0.0, 1.92, 0.0),
            ));
            parent.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.5, 0.10, 0.55))),
                MeshMaterial3d(materials.add(StandardMaterial {
                    base_color: Color::BLACK,
                    ..default()
                })),
                Transform::from_xyz(0.0, 2.12, -0.10),
            ));
            parent.spawn((
                Mesh3d(meshes.add(Cuboid::new(0.55, 0.75, 0.30))),
                MeshMaterial3d(materials.add(StandardMaterial {
                    base_color: Color::srgb(0.12, 0.12, 0.14),
                    ..default()
                })),
                Transform::from_xyz(0.0, 1.15, 0.42),
            ));
        });
    }
}

pub fn player_movement(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut mouse: EventReader<MouseMotion>,
    mut rig: ResMut<CameraRig>,
    buildings: Res<Buildings>,
    platforms: Res<Platforms>,
    climbables: Res<Climbables>,
    mut log: ResMut<Log>,
    mut query: Query<(&mut Transform, &mut Motor), With<LocalPlayer>>,
) {
    let dt = time.delta_secs().min(0.05);

    for ev in mouse.read() {
        rig.yaw -= ev.delta.x * 0.0032;
        rig.pitch = (rig.pitch + ev.delta.y * 0.0032).clamp(-0.15, 1.05);
    }
    if keys.pressed(KeyCode::ArrowLeft) { rig.yaw += 1.8 * dt; }
    if keys.pressed(KeyCode::ArrowRight) { rig.yaw -= 1.8 * dt; }

    for (mut transform, mut motor) in &mut query {
        // ---- climbing toggle ----
        if keys.just_pressed(KeyCode::KeyE) {
            if motor.climbing {
                motor.climbing = false;
                motor.climb_id = None;
                // next to a scaffold plank: step onto it instead of dropping
                if let Some(spot) = plank_beside(transform.translation, &platforms.0) {
                    transform.translation = spot;
                    motor.vy = 0.0;
                    motor.grounded = true;
                    log.push("On the scaffold. E at the end of the plank to climb on.".to_string());
                    continue;
                }
            } else if let Some(c) = nearest_climbable(transform.translation, &climbables.0) {
                motor.climbing = true;
                motor.climb_id = Some(c.id);
                motor.vy = 0.0;
                // snap onto the ladder, whether starting from ground or roof
                transform.translation.x = c.base.x;
                transform.translation.z = c.base.z;
                if transform.translation.y > c.top.y - 1.0 {
                    transform.translation.y = c.top.y - 0.6;
                }
                log.push("Climbing. W/S move, E let go (or step onto a plank), Space jump off. You can paint from here.".to_string());
            }
        }

        if motor.climbing {
            let Some(c) = climbables.0.iter().find(|c| Some(c.id) == motor.climb_id).cloned() else {
                motor.climbing = false;
                continue;
            };
            let mut dy = 0.0;
            if keys.pressed(KeyCode::KeyW) { dy += 3.4 * dt; }
            if keys.pressed(KeyCode::KeyS) { dy -= 3.4 * dt; }
            transform.translation.y = (transform.translation.y + dy).clamp(0.0, c.top.y);
            transform.rotation = Quat::from_rotation_y((-c.outward.x).atan2(-c.outward.z));
            if keys.just_pressed(KeyCode::Space) {
                motor.climbing = false;
                motor.climb_id = None;
                motor.vy = 5.0;
                transform.translation += c.outward * 1.2;
            } else if transform.translation.y >= c.top.y - 0.05 && keys.pressed(KeyCode::KeyW) {
                // mantle onto the roof
                motor.climbing = false;
                motor.climb_id = None;
                transform.translation = c.top - c.outward * 1.4 + Vec3::new(0.0, 0.05, 0.0);
                motor.grounded = true;
                log.push("Rooftop. Bulkhead and billboard are paintable.".to_string());
            } else if transform.translation.y <= 0.01 && keys.pressed(KeyCode::KeyS) {
                motor.climbing = false;
                motor.climb_id = None;
            }
            continue;
        }

        // ---- ground / air movement, camera-relative ----
        let forward = Vec3::new(-rig.yaw.sin(), 0.0, -rig.yaw.cos());
        let right = Vec3::new(rig.yaw.cos(), 0.0, -rig.yaw.sin());
        let mut dir = Vec3::ZERO;
        if keys.pressed(KeyCode::KeyW) { dir += forward; }
        if keys.pressed(KeyCode::KeyS) { dir -= forward; }
        if keys.pressed(KeyCode::KeyD) { dir += right; }
        if keys.pressed(KeyCode::KeyA) { dir -= right; }
        let sprint = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
        let speed = if sprint { 11.0 } else { 6.8 };
        if dir.length_squared() > 0.0 {
            dir = dir.normalize();
            transform.translation += dir * speed * dt;
            let target_yaw = (-dir.x).atan2(-dir.z);
            transform.rotation = transform.rotation.slerp(Quat::from_rotation_y(target_yaw), 0.25);
        }

        if keys.just_pressed(KeyCode::Space) && motor.grounded {
            motor.vy = 8.6;
            motor.grounded = false;
        }
        motor.vy -= 22.0 * dt;
        transform.translation.y += motor.vy * dt;

        resolve_buildings(&mut transform.translation, &buildings.0);
        transform.translation.x = transform.translation.x.clamp(-CITY_HALF, CITY_HALF);
        transform.translation.z = transform.translation.z.clamp(-CITY_HALF, CITY_HALF);

        let max_step = if motor.grounded { 1.6 } else { 0.7 };
        let support = support_height(transform.translation, &buildings.0, &platforms.0, max_step);
        if motor.vy <= 0.0 && transform.translation.y <= support + 0.05 {
            transform.translation.y = support;
            motor.vy = 0.0;
            motor.grounded = true;
        } else {
            motor.grounded = false;
        }
    }
}

/// Scaffold plank you can step onto from a ladder: about level with your
/// feet and within arm's reach.
fn plank_beside(pos: Vec3, platforms: &[Platform]) -> Option<Vec3> {
    platforms
        .iter()
        .filter(|p| p.min.y > 1.0 && (p.max.y - pos.y).abs() < 1.4)
        .map(|p| {
            Vec3::new(
                pos.x.clamp(p.min.x + 0.4, p.max.x - 0.4),
                p.max.y,
                pos.z.clamp(p.min.z + 0.4, p.max.z - 0.4),
            )
        })
        .find(|s| Vec2::new(s.x - pos.x, s.z - pos.z).length() < 1.8)
}

/// Heat and odd jobs for everyone played by a person. Host or solo only.
/// Only missions pay, so an empty wallet with no supplies used to end the
/// run; while short of a pack of cans you pick up small cash jobs.
pub fn upkeep(
    time: Res<Time>,
    mut session: ResMut<Session>,
    mut log: ResMut<Log>,
    mut timers: Local<[f32; MAX_PLAYERS]>,
    mut query: Query<&mut Player>,
) {
    if !session.authority() {
        return;
    }
    let dt = time.delta_secs().min(0.05);
    for mut player in &mut query {
        if !player.human {
            continue;
        }
        let mut message = None;
        // heat cools off; getting fully hot = busted, lose your cans
        player.heat = (player.heat - dt * 2.0).max(0.0);
        if player.heat >= 100.0 {
            player.heat = 40.0;
            player.cans = 0;
            player.money = (player.money - 40).max(0);
            message = Some("BUSTED. Cans confiscated, $40 fine. Lay low on a roof.".to_string());
        }

        let timer = &mut timers[player.id as usize];
        if player.money >= CAN_PACK_PRICE {
            *timer = 0.0;
        } else {
            if *timer == 0.0 {
                message = Some(format!("Short on cash. Odd jobs pay $5 every 10s until you have ${CAN_PACK_PRICE}."));
            }
            *timer += dt;
            if *timer >= 10.0 {
                // stay just above zero so the message only shows once
                *timer = 0.001;
                player.money = (player.money + 5).min(CAN_PACK_PRICE);
            }
        }

        if let Some(text) = message {
            if player.id == session.local_id {
                log.push(text);
            } else {
                session.notify(player.id, &text);
            }
        }
    }
}

fn nearest_climbable(pos: Vec3, climbables: &[Climbable]) -> Option<Climbable> {
    climbables
        .iter()
        .filter(|c| {
            let dxz = Vec2::new(pos.x - c.base.x, pos.z - c.base.z).length();
            let roof_dxz = Vec2::new(pos.x - c.top.x, pos.z - c.top.z).length();
            (dxz < 2.0 && pos.y < c.top.y) || (roof_dxz < 2.2 && (pos.y - c.top.y).abs() < 1.5)
        })
        .min_by(|a, b| {
            let da = (pos - a.base).length_squared();
            let db = (pos - b.base).length_squared();
            da.partial_cmp(&db).unwrap()
        })
        .cloned()
}

pub fn camera_follow(
    rig: Res<CameraRig>,
    buildings: Res<Buildings>,
    player_q: Query<&Transform, (With<LocalPlayer>, Without<MainCamera>)>,
    mut camera_q: Query<&mut Transform, (With<MainCamera>, Without<LocalPlayer>)>,
) {
    let Ok(player) = player_q.single() else { return };
    for mut cam in &mut camera_q {
        let dist = 10.0;
        let offset = Vec3::new(
            rig.yaw.sin() * rig.pitch.cos(),
            rig.pitch.sin(),
            rig.yaw.cos() * rig.pitch.cos(),
        ) * dist;
        let mut pos = player.translation + Vec3::new(0.0, 2.0, 0.0) + offset;
        // keep the camera out of buildings: lift it above the roofline
        for b in &buildings.0 {
            if pos.x > b.min.x && pos.x < b.max.x && pos.z > b.min.z && pos.z < b.max.z
                && pos.y < b.max.y + 0.6 && player.translation.y < b.max.y
            {
                pos.y = b.max.y + 0.6;
            }
        }
        // look over the right shoulder, so you can see what you are painting
        let shoulder = Vec3::new(rig.yaw.cos(), 0.0, -rig.yaw.sin()) * 1.8;
        cam.translation = pos + shoulder;
        cam.look_at(player.translation + shoulder + Vec3::new(0.0, 1.7, 0.0), Vec3::Y);
    }
}
