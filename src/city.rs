//! Procedural open-world city.
//!
//! Layout: 5x5 blocks, streets between them, plaza in the centre.
//! Every building registers:
//!   - an AABB collider (roof walkable, walls solid)
//!   - paintable WallSurfaces in bands up each side:
//!       street band -> scaffold band(s) -> heaven band at the top
//!   - a rooftop bulkhead with paintable sides, AC unit platform
//!   - often a ladder (ground -> roof), sometimes a scaffold with
//!     walkable planks alongside the wall, sometimes a billboard
//! So a player can paint at ground level, climb and paint alongside
//! the building, then mantle onto the roof and hit the bulkhead/billboard.

use crate::types::*;
use bevy::prelude::*;

fn mat(materials: &mut Assets<StandardMaterial>, color: Color) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color: color,
        perceptual_roughness: 0.95,
        ..default()
    })
}

fn spawn_box(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    center: Vec3,
    size: Vec3,
    color: Color,
) -> Entity {
    // looks::skin gives it a shared textured mesh and material
    let _ = (meshes, materials);
    commands
        .spawn((
            crate::looks::Surface { center, size, color },
            Transform::from_translation(center),
            Visibility::default(),
        ))
        .id()
}

/// Ladder on a wall face, ground to roof. `foot` is on the ground, 0.7 m
/// out from the wall; `outward` points away from the building.
fn spawn_ladder(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    climbables: &mut Climbables,
    foot: Vec3,
    outward: Vec3,
    h: f32,
) {
    let steel = Color::srgb(0.75, 0.75, 0.78);
    let across = Vec3::Y.cross(outward);
    for rail in [-0.35f32, 0.35] {
        spawn_box(commands, meshes, materials,
            foot + across * rail + Vec3::new(0.0, h / 2.0, 0.0),
            Vec3::new(0.08, h, 0.08), steel);
    }
    let rung = Vec3::new(
        0.06 + across.x.abs() * 0.64,
        0.06,
        0.06 + across.z.abs() * 0.64,
    );
    let mut ry = 1.0;
    while ry < h {
        spawn_box(commands, meshes, materials, foot + Vec3::new(0.0, ry, 0.0), rung, steel);
        ry += 2.0;
    }
    let id = climbables.0.len() as u32;
    climbables.0.push(Climbable {
        id,
        base: foot,
        top: foot - outward * 0.7 + Vec3::new(0.0, h, 0.0),
        outward,
    });
}

/// Paintable bands up one side of a building of height `h`, as
/// (centre height, band height, zone). Street band at the bottom, heaven
/// band always tight under the roof edge so you can lean over and hit it,
/// scaffold bands sharing whatever is left. Bands never overlap.
pub fn wall_bands(h: f32, alley: bool) -> Vec<(f32, f32, Zone)> {
    const STREET: f32 = 6.4;
    const HEAVEN: f32 = 5.0;
    let street = if alley { Zone::Alley } else { Zone::Ground };
    let mut bands = vec![(STREET / 2.0, STREET, street)];
    if h <= 10.0 {
        return bands;
    }
    let gap = h - HEAVEN - STREET;
    if gap >= 3.0 {
        let count = (gap / STREET).floor().max(1.0);
        let pitch = gap / count;
        for i in 0..count as i32 {
            bands.push((STREET + pitch * (i as f32 + 0.5), (pitch - 0.3).min(STREET), Zone::Scaffold));
        }
    }
    bands.push((h - HEAVEN / 2.0, HEAVEN, Zone::Heaven));
    bands
}

#[allow(clippy::too_many_arguments)]
fn add_wall(
    walls: &mut Walls,
    center: Vec3,
    normal: Vec3,
    width: f32,
    height: f32,
    zone: Zone,
    district: &'static str,
) {
    let right = Vec3::Y.cross(normal).normalize();
    let id = walls.0.len() as u32;
    walls.0.push(WallSurface {
        id,
        center,
        normal,
        right,
        width,
        height,
        zone,
        district,
        fame_mult: zone.fame_mult() * district_mult(district),
    });
}

pub fn spawn_city(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    walls: &mut Walls,
    buildings: &mut Buildings,
    climbables: &mut Climbables,
    platforms: &mut Platforms,
) {
    // ---- ground / streets ----
    spawn_box(commands, meshes, materials,
        Vec3::new(0.0, -0.5, 0.0), Vec3::new(360.0, 1.0, 360.0),
        Color::srgb(0.20, 0.20, 0.22));
    for i in -2..=2 {
        let c = i as f32 * 64.0;
        // road centre lines
        spawn_box(commands, meshes, materials,
            Vec3::new(c + 32.0, 0.02, 0.0), Vec3::new(0.35, 0.04, 340.0),
            Color::srgb(0.85, 0.70, 0.15));
        spawn_box(commands, meshes, materials,
            Vec3::new(0.0, 0.02, c + 32.0), Vec3::new(340.0, 0.04, 0.35),
            Color::srgb(0.85, 0.70, 0.15));
    }

    let palette = [
        Color::srgb(0.55, 0.32, 0.26), // brick
        Color::srgb(0.45, 0.46, 0.50), // concrete
        Color::srgb(0.62, 0.55, 0.42), // tan
        Color::srgb(0.35, 0.42, 0.52), // blue grey
        Color::srgb(0.50, 0.38, 0.34),
        Color::srgb(0.40, 0.40, 0.38),
    ];
    let heights = [8.0f32, 12.0, 16.0, 20.0, 26.0, 32.0];

    for bx in -2..=2i32 {
        for bz in -2..=2i32 {
            let block = Vec3::new(bx as f32 * 64.0, 0.0, bz as f32 * 64.0);
            // sidewalk slab
            spawn_box(commands, meshes, materials,
                block + Vec3::new(0.0, -0.08, 0.0), Vec3::new(52.0, 0.2, 52.0),
                Color::srgb(0.32, 0.32, 0.34));

            if bx == 0 && bz == 0 {
                spawn_plaza(commands, meshes, materials, walls, buildings, platforms);
                continue;
            }

            for (ox, oz) in [(-12.0f32, -12.0f32), (12.0, -12.0), (-12.0, 12.0), (12.0, 12.0)] {
                let seed = hash2(bx * 10 + ox as i32, bz * 10 + oz as i32);
                let h = heights[(seed as usize) % heights.len()];
                let pos = block + Vec3::new(ox, 0.0, oz);
                let (w, d) = (20.0f32, 20.0f32);
                let color = palette[(seed as usize / 7) % palette.len()];
                let district = district_at(pos);

                // building body + roof slab
                spawn_box(commands, meshes, materials,
                    pos + Vec3::new(0.0, h / 2.0, 0.0), Vec3::new(w, h, d), color);
                spawn_box(commands, meshes, materials,
                    pos + Vec3::new(0.0, h + 0.15, 0.0), Vec3::new(w + 0.6, 0.3, d + 0.6),
                    Color::srgb(0.22, 0.22, 0.24));
                buildings.0.push(BuildingBox {
                    min: Vec3::new(pos.x - w / 2.0, 0.0, pos.z - d / 2.0),
                    max: Vec3::new(pos.x + w / 2.0, h, pos.z + d / 2.0),
                });

                // ---- paintable bands up all 4 sides ----
                // (normal, offset from centre, wall width, faces the alley?)
                let sides = [
                    (Vec3::X, Vec3::new(w / 2.0, 0.0, 0.0), d, ox < 0.0),
                    (Vec3::NEG_X, Vec3::new(-w / 2.0, 0.0, 0.0), d, ox > 0.0),
                    (Vec3::Z, Vec3::new(0.0, 0.0, d / 2.0), w, oz < 0.0),
                    (Vec3::NEG_Z, Vec3::new(0.0, 0.0, -d / 2.0), w, oz > 0.0),
                ];
                for (normal, offset, width, alley) in sides {
                    for (y, height, zone) in wall_bands(h, alley) {
                        add_wall(walls, pos + offset + Vec3::new(0.0, y, 0.0),
                            normal, width - 1.0, height, zone, district);
                    }
                }

                // ---- rooftop bulkhead (stair house), paintable ----
                let bulk = pos + Vec3::new(-4.0, h, -4.0);
                spawn_box(commands, meshes, materials,
                    bulk + Vec3::new(0.0, 1.5, 0.0), Vec3::new(6.0, 3.0, 5.0),
                    Color::srgb(0.38, 0.36, 0.34));
                buildings.0.push(BuildingBox {
                    min: Vec3::new(bulk.x - 3.0, h, bulk.z - 2.5),
                    max: Vec3::new(bulk.x + 3.0, h + 3.0, bulk.z + 2.5),
                });
                for (normal, offset, width) in [
                    (Vec3::X, Vec3::new(3.0, 1.5, 0.0), 5.0f32),
                    (Vec3::NEG_X, Vec3::new(-3.0, 1.5, 0.0), 5.0),
                    (Vec3::Z, Vec3::new(0.0, 1.5, 2.5), 6.0),
                    (Vec3::NEG_Z, Vec3::new(0.0, 1.5, -2.5), 6.0),
                ] {
                    add_wall(walls, bulk + offset, normal, width, 3.0, Zone::Rooftop, district);
                }

                // AC unit you can stand on
                let ac = pos + Vec3::new(5.0, h, 4.0);
                spawn_box(commands, meshes, materials,
                    ac + Vec3::new(0.0, 0.5, 0.0), Vec3::new(2.4, 1.0, 2.4),
                    Color::srgb(0.60, 0.62, 0.65));
                platforms.0.push(Platform {
                    min: Vec3::new(ac.x - 1.2, h, ac.z - 1.2),
                    max: Vec3::new(ac.x + 1.2, h + 1.0, ac.z + 1.2),
                });

                // ---- billboard on some roofs: the big fame spot ----
                if seed % 3 == 0 {
                    let panel = pos + Vec3::new(0.0, h + 3.2, d / 2.0 - 2.2);
                    spawn_box(commands, meshes, materials, panel,
                        Vec3::new(12.0, 4.0, 0.3), Color::srgb(0.92, 0.92, 0.90));
                    for px in [-4.5f32, 4.5] {
                        spawn_box(commands, meshes, materials,
                            pos + Vec3::new(px, h + 0.6, d / 2.0 - 2.2),
                            Vec3::new(0.35, 1.6, 0.35), Color::srgb(0.25, 0.25, 0.27));
                    }
                    add_wall(walls, panel + Vec3::new(0.0, 0.0, 0.15),
                        Vec3::Z, 12.0, 4.0, Zone::Billboard, district);
                    // backside of the billboard is a spot too
                    add_wall(walls, panel + Vec3::new(0.0, 0.0, -0.15),
                        Vec3::NEG_Z, 12.0, 4.0, Zone::Billboard, district);
                }

                // water tower silhouette on some roofs
                if seed % 5 == 0 {
                    commands.spawn((
                        Mesh3d(meshes.add(Cylinder::new(2.0, 4.0))),
                        MeshMaterial3d(mat(materials, Color::srgb(0.42, 0.30, 0.22))),
                        Transform::from_translation(pos + Vec3::new(6.0, h + 3.4, -6.0)),
                    ));
                }

                // ---- ladder to the roof (most buildings) ----
                if seed % 10 < 7 {
                    spawn_ladder(commands, meshes, materials, climbables,
                        pos + Vec3::new(-6.0, 0.0, d / 2.0 + 0.7), Vec3::Z, h);
                }

                // ---- scaffold alongside the east wall (some buildings) ----
                if seed % 4 == 0 && h >= 16.0 {
                    let sx = pos.x + w / 2.0 + 0.9;
                    let mut level = 4.0f32;
                    while level < h - 2.0 {
                        spawn_box(commands, meshes, materials,
                            Vec3::new(sx, level - 0.1, pos.z), Vec3::new(1.8, 0.2, 10.0),
                            Color::srgb(0.55, 0.42, 0.28));
                        platforms.0.push(Platform {
                            min: Vec3::new(sx - 0.9, level - 0.2, pos.z - 5.0),
                            max: Vec3::new(sx + 0.9, level, pos.z + 5.0),
                        });
                        for pz in [-4.8f32, 4.8] {
                            spawn_box(commands, meshes, materials,
                                Vec3::new(sx + 0.8, level / 2.0, pos.z + pz),
                                Vec3::new(0.12, level, 0.12), Color::srgb(0.70, 0.70, 0.72));
                        }
                        level += 4.0;
                    }
                    // ladder off the end of the planks: E next to a plank
                    // steps onto it, or keep climbing to the roof
                    spawn_ladder(commands, meshes, materials, climbables,
                        pos + Vec3::new(w / 2.0 + 0.7, 0.0, 5.9), Vec3::X, h);
                    // crate steps up to the first plank
                    for (i, cy) in [0.7f32, 1.4, 2.1, 2.8].iter().enumerate() {
                        let c = Vec3::new(sx + 1.6, *cy / 2.0, pos.z - 6.5 + i as f32 * 1.4);
                        spawn_box(commands, meshes, materials, c,
                            Vec3::new(1.3, *cy, 1.3), Color::srgb(0.48, 0.36, 0.24));
                        platforms.0.push(Platform {
                            min: Vec3::new(c.x - 0.65, 0.0, c.z - 0.65),
                            max: Vec3::new(c.x + 0.65, *cy, c.z + 0.65),
                        });
                    }
                }
            }

            // dumpster in the alley cross: step up, sticker it, climb from it
            let dump = block + Vec3::new(0.0, 0.7, 0.0);
            spawn_box(commands, meshes, materials, dump,
                Vec3::new(3.2, 1.4, 1.7), Color::srgb(0.15, 0.35, 0.22));
            platforms.0.push(Platform {
                min: Vec3::new(dump.x - 1.6, 0.0, dump.z - 0.85),
                max: Vec3::new(dump.x + 1.6, 1.4, dump.z + 0.85),
            });
            add_wall(walls, dump + Vec3::new(0.0, 0.0, 0.85), Vec3::Z,
                3.2, 1.4, Zone::Alley, district_at(block));
        }
    }

    // streetlight poles: sticker / tag surfaces
    for gx in -2..=2i32 {
        for gz in -2..=2i32 {
            let p = Vec3::new(gx as f32 * 64.0 + 28.0, 0.0, gz as f32 * 64.0 + 28.0);
            commands.spawn((
                Mesh3d(meshes.add(Cylinder::new(0.14, 6.0))),
                MeshMaterial3d(mat(materials, Color::srgb(0.30, 0.30, 0.33))),
                Transform::from_translation(p + Vec3::new(0.0, 3.0, 0.0)),
            ));
            add_wall(walls, p + Vec3::new(0.0, 1.8, 0.16), Vec3::Z,
                0.5, 3.0, Zone::Ground, district_at(p));
        }
    }
}

fn spawn_plaza(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    walls: &mut Walls,
    buildings: &mut Buildings,
    platforms: &mut Platforms,
) {
    // freight containers = practice walls + spawn cover + shop corner
    let containers = [
        (Vec3::new(-14.0, 1.5, -10.0), Color::srgb(0.70, 0.25, 0.15)),
        (Vec3::new(14.0, 1.5, -10.0), Color::srgb(0.15, 0.35, 0.65)),
        (Vec3::new(-14.0, 1.5, 12.0), Color::srgb(0.20, 0.55, 0.30)),
        (Vec3::new(14.0, 1.5, 12.0), Color::srgb(0.75, 0.60, 0.15)),
        (Vec3::new(0.0, 1.5, -20.0), Color::srgb(0.45, 0.45, 0.48)),
    ];
    for (c, color) in containers {
        spawn_box(commands, meshes, materials, c, Vec3::new(12.0, 3.0, 3.0), color);
        buildings.0.push(BuildingBox {
            min: Vec3::new(c.x - 6.0, 0.0, c.z - 1.5),
            max: Vec3::new(c.x + 6.0, 3.0, c.z + 1.5),
        });
        platforms.0.push(Platform {
            min: Vec3::new(c.x - 6.0, 0.0, c.z - 1.5),
            max: Vec3::new(c.x + 6.0, 3.0, c.z + 1.5),
        });
        add_wall(walls, c + Vec3::new(0.0, 0.0, 1.5), Vec3::Z, 12.0, 3.0, Zone::Ground, "The Plaza");
        add_wall(walls, c + Vec3::new(0.0, 0.0, -1.5), Vec3::NEG_Z, 12.0, 3.0, Zone::Ground, "The Plaza");
    }
    // shop awning marker (buy cans anywhere in the prototype: B / V)
    spawn_box(commands, meshes, materials,
        Vec3::new(20.0, 3.4, 20.0), Vec3::new(8.0, 0.25, 4.0),
        Color::srgb(0.90, 0.15, 0.20));
}
