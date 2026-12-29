//! How the city looks and sounds: generated textures, sky and light, the
//! outline showing where paint will land, and the spray sounds.

use crate::graffiti::find_target_wall;
use crate::types::*;
use bevy::asset::RenderAssetUsages;
use bevy::audio::{AudioSink, AudioSinkPlayback};
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use std::collections::HashMap;

pub const SKY: Color = Color::srgb(0.50, 0.68, 0.90);

/// A box of the city, waiting for its mesh and material.
#[derive(Component)]
pub struct Surface {
    pub center: Vec3,
    pub size: Vec3,
    pub color: Color,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Finish {
    Plain,
    Facade,
    Road,
    Pavement,
    Steel,
    Wood,
}

fn finish_of(size: Vec3) -> Finish {
    if size.x > 300.0 && size.z > 300.0 {
        Finish::Road
    } else if size.y < 0.25 && size.x > 40.0 && size.z > 40.0 {
        Finish::Pavement
    } else if size.x > 15.0 && size.z > 15.0 && size.y > 5.0 {
        Finish::Facade
    } else if size.x == 12.0 && size.y == 3.0 {
        Finish::Steel
    } else if size.x == 1.3 && size.z == 1.3 {
        Finish::Wood
    } else {
        Finish::Plain
    }
}

/// metres covered by one copy of the texture
fn tile(f: Finish) -> Vec2 {
    match f {
        Finish::Facade => Vec2::new(4.0, 3.2),
        Finish::Road => Vec2::new(8.0, 8.0),
        Finish::Pavement => Vec2::new(2.6, 2.6),
        Finish::Steel => Vec2::new(1.0, 3.0),
        Finish::Wood => Vec2::new(1.4, 1.4),
        Finish::Plain => Vec2::new(4.0, 4.0),
    }
}

fn noise(x: u32, y: u32) -> f32 {
    let mut n = x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263);
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    ((n ^ (n >> 16)) & 255) as f32 / 255.0
}

const S: u32 = 128;

/// light grey patterns; the building's own colour tints them
fn texel(f: Finish, x: u32, y: u32) -> [f32; 3] {
    let grain = noise(x, y) - 0.5;
    let g = |v: f32| [v, v, v];
    match f {
        Finish::Facade => {
            // one window per tile, with a sill under it
            if (38..90).contains(&x) && (30..96).contains(&y) {
                if x < 42 || x >= 86 || y < 34 || y >= 92 || (62..66).contains(&x) || (60..63).contains(&y) {
                    g(0.95)
                } else {
                    let shine = if (x + y) % 80 < 18 { 0.14 } else { 0.0 };
                    [0.16 + shine, 0.22 + shine, 0.34 + shine]
                }
            } else if (34..94).contains(&x) && (96..102).contains(&y) {
                g(0.98)
            } else if (34..94).contains(&x) && (102..106).contains(&y) {
                g(0.45)
            } else {
                let row = y / 8;
                let mortar = y % 8 == 0 || (x + (row % 2) * 8) % 16 == 0;
                let brick = 0.82 + (noise((x + (row % 2) * 8) / 16, row) - 0.5) * 0.18;
                g(if mortar { 0.92 } else { brick + grain * 0.07 })
            }
        }
        Finish::Road => g(0.85 + grain * 0.30 + (noise(x / 9, y / 9) - 0.5) * 0.10),
        Finish::Pavement => g(if x % 64 < 2 || y % 64 < 2 { 0.55 } else { 0.88 + grain * 0.14 }),
        Finish::Steel => {
            let rib = ((x as f32 / S as f32) * std::f32::consts::TAU * 3.0).sin();
            g(0.80 + rib * 0.17 + grain * 0.06 - if y < 4 || y > S - 5 { 0.3 } else { 0.0 })
        }
        Finish::Wood => {
            let edge = x < 12 || y < 12 || x >= S - 12 || y >= S - 12;
            g(if edge { 0.70 } else if y % 26 < 3 { 0.55 } else { 0.90 + grain * 0.15 })
        }
        Finish::Plain => g(0.93 + grain * 0.10),
    }
}

/// texture with its smaller copies, so far walls do not shimmer
fn texture(f: Finish) -> Image {
    let mut level: Vec<u8> = Vec::with_capacity((S * S * 4) as usize);
    for y in 0..S {
        for x in 0..S {
            for c in texel(f, x, y) {
                level.push((c.clamp(0.0, 1.0) * 255.0) as u8);
            }
            level.push(255);
        }
    }
    let mut image = Image::new(
        Extent3d { width: S, height: S, depth_or_array_layers: 1 },
        TextureDimension::D2,
        level.clone(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    let (mut all, mut size, mut levels) = (level.clone(), S as usize, 1);
    while size > 1 {
        let half = size / 2;
        let mut next = Vec::with_capacity(half * half * 4);
        for y in 0..half {
            for x in 0..half {
                for c in 0..4 {
                    let at = |dx: usize, dy: usize| level[((y * 2 + dy) * size + x * 2 + dx) * 4 + c] as u32;
                    next.push(((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1)) / 4) as u8);
                }
            }
        }
        all.extend_from_slice(&next);
        level = next;
        size = half;
        levels += 1;
    }
    image.data = Some(all);
    image.texture_descriptor.mip_level_count = levels;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        ..ImageSamplerDescriptor::linear()
    });
    image
}

/// A box whose texture repeats every few metres, lined up with the ground.
fn block(size: Vec3, height: f32, tile: Vec2) -> Mesh {
    let mut mesh = Mesh::from(Cuboid::new(size.x, size.y, size.z));
    let read = |a| mesh.attribute(a).and_then(|v| v.as_float3()).map(<[[f32; 3]]>::to_vec);
    let (Some(pos), Some(normal)) = (read(Mesh::ATTRIBUTE_POSITION), read(Mesh::ATTRIBUTE_NORMAL)) else {
        return mesh;
    };
    let uv: Vec<[f32; 2]> = pos.iter().zip(&normal).map(|(p, n)| {
        if n[1].abs() > 0.5 {
            [p[0] / tile.x, p[2] / tile.y]
        } else {
            let along = if n[0].abs() > 0.5 { p[2] } else { p[0] };
            [(along + 2.0) / tile.x, -(p[1] + height) / tile.y]
        }
    }).collect();
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    mesh
}

/// Shared meshes and materials: fewer of each draws much faster on a phone.
#[derive(Default)]
pub struct Shared {
    textures: HashMap<Finish, Handle<Image>>,
    materials: HashMap<(Finish, [u8; 4]), Handle<StandardMaterial>>,
    meshes: HashMap<(Finish, [u32; 4]), Handle<Mesh>>,
}

pub fn skin(
    mut commands: Commands,
    mut shared: Local<Shared>,
    boxes: Query<(Entity, &Surface), Added<Surface>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    for (entity, s) in &boxes {
        let finish = finish_of(s.size);
        // the roof slab keeps its flat look; walls and floors get texture
        let picture = shared.textures.entry(finish).or_insert_with(|| images.add(texture(finish))).clone();
        let colour = s.color.to_srgba().to_u8_array();
        let material = shared.materials.entry((finish, colour)).or_insert_with(|| {
            materials.add(StandardMaterial {
                base_color: s.color,
                base_color_texture: Some(picture),
                perceptual_roughness: 0.95,
                reflectance: 0.2,
                ..default()
            })
        }).clone();
        let height = if finish == Finish::Facade { s.center.y } else { 0.0 };
        let key = (finish, [s.size.x.to_bits(), s.size.y.to_bits(), s.size.z.to_bits(), height.to_bits()]);
        let mesh = shared.meshes.entry(key)
            .or_insert_with(|| meshes.add(block(s.size, height, tile(finish))))
            .clone();
        commands.entity(entity).insert((Mesh3d(mesh), MeshMaterial3d(material)));
    }
}

/// Sky colour, haze in the distance and soft light in the shadows.
pub fn atmosphere(mut commands: Commands, camera: Query<Entity, Added<MainCamera>>) {
    for entity in &camera {
        commands.insert_resource(ClearColor(SKY));
        commands.insert_resource(AmbientLight { color: Color::srgb(0.75, 0.82, 1.0), brightness: 260.0, ..default() });
        commands.entity(entity).insert(DistanceFog {
            color: SKY,
            falloff: FogFalloff::Linear { start: 70.0, end: 260.0 },
            ..default()
        });
    }
}

/// Someone standing right at the lens would fill the screen: hide them.
pub fn clear_the_lens(
    camera: Query<&Transform, With<MainCamera>>,
    mut others: Query<(&Transform, &mut Visibility), (With<crate::writers::Walker>, Without<LocalPlayer>)>,
) {
    let Ok(cam) = camera.single() else { return };
    for (at, mut shown) in &mut others {
        let close = (at.translation + Vec3::Y).distance(cam.translation) < 2.2;
        *shown = if close { Visibility::Hidden } else { Visibility::Inherited };
    }
}

/// A frame on the wall showing exactly where your work will go.
pub fn outline(
    mut gizmos: Gizmos,
    paint: Res<PaintState>,
    walls: Res<Walls>,
    me: Query<(&Transform, &Player), With<LocalPlayer>>,
) {
    let Ok((at, player)) = me.single() else { return };
    let Some((wall, uv)) = find_target_wall(at.translation, &walls.0, paint.selected) else { return };
    let size = Vec2::new(
        paint.selected.size().x.min(wall.width * 0.95),
        paint.selected.size().y.min(wall.height * 0.95),
    );
    let middle = wall.center + wall.right * uv.x + Vec3::Y * uv.y + wall.normal * 0.15;
    let (w, h) = (wall.right * size.x / 2.0, Vec3::Y * size.y / 2.0);
    let colour = if player.has_supplies(paint.selected) { player.color } else { Color::srgb(0.9, 0.1, 0.1) };
    // corners only, so it never hides the art
    for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        let corner = middle + w * sx + h * sy;
        gizmos.line(corner, corner - w * sx * 0.3, colour);
        gizmos.line(corner, corner - h * sy * 0.3, colour);
    }
}

fn wav(samples: &[f32]) -> AudioSource {
    const RATE: u32 = 22_050;
    let bytes = samples.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + bytes).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    for part in [16u32.to_le_bytes().to_vec(), 1u16.to_le_bytes().to_vec(), 1u16.to_le_bytes().to_vec(),
        RATE.to_le_bytes().to_vec(), (RATE * 2).to_le_bytes().to_vec(), 2u16.to_le_bytes().to_vec(),
        16u16.to_le_bytes().to_vec()] {
        out.extend_from_slice(&part);
    }
    out.extend_from_slice(b"data");
    out.extend_from_slice(&bytes.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&((s.clamp(-1.0, 1.0) * 30_000.0) as i16).to_le_bytes());
    }
    AudioSource { bytes: out.into() }
}

#[derive(Component)]
pub struct Hiss;

#[derive(Resource)]
pub struct Chime(Handle<AudioSource>);

pub fn load_sounds(mut commands: Commands, mut sounds: ResMut<Assets<AudioSource>>) {
    // spray: filtered noise, one second, looped
    let mut last = 0.0;
    let hiss: Vec<f32> = (0..22_050u32).map(|i| {
        let n = noise(i, 7) - 0.5;
        let high = n - last;
        last = n;
        high * 0.22 * (0.9 + 0.1 * (i as f32 / 22_050.0 * std::f32::consts::TAU * 9.0).sin())
    }).collect();
    // finished: two rising notes
    let done: Vec<f32> = (0..7_000u32).map(|i| {
        let t = i as f32 / 22_050.0;
        let note = if t < 0.11 { 660.0 } else { 990.0 };
        (t * note * std::f32::consts::TAU).sin() * 0.25 * (1.0 - i as f32 / 7_000.0)
    }).collect();
    commands.spawn((
        AudioPlayer::new(sounds.add(wav(&hiss))),
        PlaybackSettings { paused: true, ..PlaybackSettings::LOOP },
        Hiss,
    ));
    commands.insert_resource(Chime(sounds.add(wav(&done))));
}

pub fn play_sounds(
    mut commands: Commands,
    paint: Res<PaintState>,
    keys: Res<ButtonInput<KeyCode>>,
    chime: Option<Res<Chime>>,
    hiss: Query<&AudioSink, With<Hiss>>,
    me: Query<(&Player, Option<&Bot>), With<LocalPlayer>>,
    new_works: Query<&Graffiti, Added<Graffiti>>,
) {
    let Ok((player, bot)) = me.single() else { return };
    let spraying = (keys.pressed(KeyCode::KeyF) && paint.progress > 0.0)
        || bot.is_some_and(|b| b.target_wall.is_some() && b.path.is_empty() && b.wait_timer <= 0.0);
    for sink in &hiss {
        if spraying { sink.play() } else { sink.pause() }
    }
    if let Some(chime) = chime {
        if new_works.iter().any(|g| g.owner == player.id) {
            commands.spawn((AudioPlayer::new(chime.0.clone()), PlaybackSettings::DESPAWN));
        }
    }
}
