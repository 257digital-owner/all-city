//! The 8 writers: 3D bodies built from their reference photos
//! (tools/make_writers.py), walking legs, a contact shadow and spray.
//! Everything is compiled into the game, so nothing can fail to download.

use crate::types::*;
use bevy::asset::RenderAssetUsages;
use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use std::sync::atomic::{AtomicU8, Ordering};

macro_rules! files {
    ($($n:literal),*) => {
        const BODIES: [&[u8]; 8] = [$(include_bytes!(concat!("writers/w", $n, ".bin"))),*];
        const SKINS: [&[u8]; 8] = [$(include_bytes!(concat!("writers/w", $n, ".png"))),*];
        const PORTRAITS: [&[u8]; 8] = [$(include_bytes!(concat!("writers/p", $n, ".png"))),*];
    };
}
files!("1", "2", "3", "4", "5", "6", "7", "8");

/// Outfit colour of each writer: paint, fame board and fallback.
const COLOURS: [(f32, f32, f32); 8] = [
    (0.60, 0.60, 0.68), // black hoodie (lifted so it reads on screen)
    (1.00, 0.80, 0.05), // yellow puffer
    (0.25, 0.48, 0.80), // denim
    (0.45, 0.58, 0.18), // olive
    (1.00, 0.45, 0.03), // orange hoodie
    (0.88, 0.90, 0.94), // white tracksuit
    (0.00, 0.66, 0.68), // teal
    (0.66, 0.52, 0.30), // camo
];

pub fn colour_of_writer(writer: usize) -> Color {
    let (r, g, b) = COLOURS[writer % 8];
    Color::srgb(r, g, b)
}

/// The writer picked on the title screen. Online games keep slot order, so
/// every machine agrees on who is who.
static CHOICE: AtomicU8 = AtomicU8::new(0);

pub fn choose(writer: usize) {
    CHOICE.store(writer as u8 % 8, Ordering::Relaxed);
}

pub fn chosen() -> usize {
    CHOICE.load(Ordering::Relaxed) as usize
}

/// Slot 0 gets the pick; whoever owned that writer takes writer 1.
pub fn writer_of(slot: u8) -> usize {
    let pick = chosen();
    match slot as usize % 8 {
        0 => pick,
        s if s == pick => 0,
        s => s,
    }
}

pub fn picture(bytes: &[u8]) -> Option<Image> {
    Image::from_buffer(
        bytes,
        ImageType::Extension("png"),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::linear(),
        RenderAssetUsages::default(),
    )
    .ok()
}

pub fn portrait(writer: usize) -> Option<Image> {
    picture(PORTRAITS[writer % 8])
}

/// hip height, then torso and the two legs as (vertices, indices)
fn parts(blob: &[u8]) -> Option<(f32, Vec<(Vec<[f32; 8]>, Vec<u32>)>)> {
    let mut at = 0;
    let mut word = || {
        let w: [u8; 4] = blob.get(at..at + 4)?.try_into().ok()?;
        at += 4;
        Some(w)
    };
    let hip = f32::from_le_bytes(word()?);
    let mut out = Vec::new();
    for _ in 0..3 {
        let verts = u32::from_le_bytes(word()?);
        let count = u32::from_le_bytes(word()?);
        let mut v = Vec::with_capacity(verts as usize);
        for _ in 0..verts {
            let mut row = [0.0; 8];
            for value in &mut row {
                *value = f32::from_le_bytes(word()?);
            }
            v.push(row);
        }
        let mut i = Vec::with_capacity(count as usize);
        for _ in 0..count {
            i.push(u32::from_le_bytes(word()?));
        }
        out.push((v, i));
    }
    Some((hip, out))
}

fn mesh(verts: &[[f32; 8]], indices: Vec<u32>, lower: f32) -> Mesh {
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION,
            verts.iter().map(|v| [v[0], v[1] - lower, v[2]]).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL,
            verts.iter().map(|v| [v[3], v[4], v[5]]).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0,
            verts.iter().map(|v| [v[6], v[7]]).collect::<Vec<_>>())
        .with_inserted_indices(Indices::U32(indices))
}

/// Animation state on the player entity.
#[derive(Component)]
pub struct Walker {
    last: Vec3,
    phase: f32,
    stride: f32,
}

#[derive(Component)]
pub struct Torso;
#[derive(Component)]
pub struct Leg(f32);
#[derive(Component)]
pub struct Puff(u8);

pub fn dress(
    e: &mut EntityCommands,
    slot: u8,
    spawn: Vec3,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
) {
    let writer = writer_of(slot);
    let colour = colour_of_writer(writer);
    let skin = picture(SKINS[writer]).map(|i| images.add(i));
    let body = materials.add(match &skin {
        Some(texture) => StandardMaterial {
            base_color_texture: Some(texture.clone()),
            // a little self light, so black outfits keep their detail
            emissive_texture: Some(texture.clone()),
            emissive: LinearRgba::rgb(0.18, 0.18, 0.18),
            perceptual_roughness: 1.0,
            reflectance: 0.08,
            ..default()
        },
        None => StandardMaterial { base_color: colour, ..default() },
    });
    let shadow = materials.add(StandardMaterial {
        base_color: Color::srgba(0.0, 0.0, 0.0, 0.4),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    let paint = materials.add(StandardMaterial { base_color: colour, unlit: true, ..default() });
    let dot = meshes.add(Sphere::new(0.035));
    let disc = meshes.add(Circle::new(0.38));
    let figure = parts(BODIES[writer]);

    e.insert(Walker { last: spawn, phase: 0.0, stride: 0.0 });
    e.with_children(|p| {
        p.spawn((
            Mesh3d(disc),
            MeshMaterial3d(shadow),
            Transform::from_xyz(0.0, 0.02, 0.0)
                .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
        ));
        match figure {
            Some((hip, list)) => {
                for (n, (verts, indices)) in list.into_iter().enumerate() {
                    if n == 0 {
                        p.spawn((Mesh3d(meshes.add(mesh(&verts, indices, 0.0))),
                            MeshMaterial3d(body.clone()), Transform::default(), Torso));
                    } else {
                        let side = if n == 1 { 1.0 } else { -1.0 };
                        p.spawn((Mesh3d(meshes.add(mesh(&verts, indices, hip))),
                            MeshMaterial3d(body.clone()), Transform::from_xyz(0.0, hip, 0.0), Leg(side)));
                    }
                }
            }
            None => {
                p.spawn((Mesh3d(meshes.add(Capsule3d::new(0.3, 1.1))),
                    MeshMaterial3d(body.clone()), Transform::from_xyz(0.0, 0.88, 0.0)));
            }
        }
        for i in 0..14 {
            p.spawn((Mesh3d(dot.clone()), MeshMaterial3d(paint.clone()),
                Transform::default(), Visibility::Hidden, Puff(i)));
        }
    });
}

/// Legs swing with distance covered; painting turns you to the wall and sprays.
pub fn animate(
    time: Res<Time>,
    paint: Res<PaintState>,
    keys: Res<ButtonInput<KeyCode>>,
    walls: Res<Walls>,
    mut people: Query<(&mut Transform, &mut Walker, &Motor, Option<&Bot>, Has<LocalPlayer>, &Children)>,
    mut torsos: Query<&mut Transform, (With<Torso>, Without<Walker>, Without<Leg>, Without<Puff>)>,
    mut legs: Query<(&mut Transform, &Leg), (Without<Walker>, Without<Torso>, Without<Puff>)>,
    mut puffs: Query<(&mut Transform, &mut Visibility, &Puff), (Without<Walker>, Without<Torso>, Without<Leg>)>,
) {
    let dt = time.delta_secs().clamp(0.001, 0.05);
    let now = time.elapsed_secs();
    for (mut at, mut walker, motor, bot, local, children) in &mut people {
        let moved = at.translation - walker.last;
        walker.last = at.translation;
        let flat = Vec2::new(moved.x, moved.z).length();
        // a jump across the map is a respawn or a network correction
        let flat = if flat > 1.5 { 0.0 } else { flat };
        walker.phase += flat * 3.2;
        let target = if motor.climbing { 0.0 } else { (flat / dt / 6.8).min(1.0) };
        walker.stride += (target - walker.stride) * (dt * 10.0).min(1.0);

        let spraying = if local && bot.is_none() {
            keys.pressed(KeyCode::KeyF) && paint.progress > 0.0
        } else {
            bot.is_some_and(|b| b.path.is_empty() && b.target_wall.is_some() && b.paint_timer > 0.0)
        };
        if spraying {
            let wall = match bot { Some(b) => b.target_wall, None => paint.target_wall };
            if let Some(w) = walls.0.iter().find(|w| Some(w.id) == wall) {
                let turn = Quat::from_rotation_y(w.normal.x.atan2(w.normal.z));
                if w.normal.y.abs() < 0.5 {
                    at.rotation = at.rotation.slerp(turn, (dt * 12.0).min(1.0));
                }
            }
        }

        let swing = walker.phase.sin() * 0.55 * walker.stride;
        for child in children.iter() {
            if let Ok(mut torso) = torsos.get_mut(child) {
                torso.translation.y = walker.phase.cos().abs() * 0.035 * walker.stride;
                torso.rotation = Quat::from_rotation_z(walker.phase.sin() * 0.025 * walker.stride);
            }
            if let Ok((mut leg, side)) = legs.get_mut(child) {
                leg.rotation = Quat::from_rotation_x(swing * side.0);
            }
            if let Ok((mut dot, mut shown, puff)) = puffs.get_mut(child) {
                *shown = if spraying { Visibility::Inherited } else { Visibility::Hidden };
                let life = (now * 2.5 + puff.0 as f32 / 14.0).fract();
                let spin = puff.0 as f32 * 2.4;
                // from the can, on the right-hand side, toward the wall
                dot.translation = Vec3::new(0.34, 0.9, -0.15)
                    + Vec3::new(spin.cos() * life * 0.3, spin.sin() * life * 0.3 + life * 0.25, -life * 0.9);
                dot.scale = Vec3::splat(0.4 + life * 1.3);
            }
        }
    }
}
