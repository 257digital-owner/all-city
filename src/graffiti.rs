//! Painting, posters, stickers, and the go-over system.
//!
//! A finished piece is a quad placed on a WallSurface at a layer offset,
//! so later work literally renders over earlier work. Overlap is computed
//! in wall-space rectangles. The host (or solo loop) is the only place
//! spawn_graffiti() is called, which keeps layer order authoritative.

use crate::art::ArtCache;
use crate::net::{Msg, Session};
use crate::types::*;
use bevy::pbr::NotShadowCaster;
use bevy::prelude::*;

/// Gap between stacked works, in metres. Each work is one flat sheet, so
/// later work always renders over earlier work.
const LAYER_STEP: f32 = 0.015;

pub struct PaintOutcome {
    pub entity: Entity,
    pub new_graffiti: Graffiti,
    pub attacker_fame: i32,
    pub attacker_respect: i32,
    pub victim_deltas: Vec<(u8, i32)>,          // fame loss per victim
    pub covered_updates: Vec<(Entity, f32, bool)>, // entity, covered, still active
    pub events: Vec<GameEvent>,
    pub log: String,
}

fn rect_overlap_ratio(new_uv: Vec2, new_size: Vec2, old_uv: Vec2, old_size: Vec2) -> f32 {
    let nx0 = new_uv.x - new_size.x / 2.0;
    let nx1 = new_uv.x + new_size.x / 2.0;
    let ny0 = new_uv.y - new_size.y / 2.0;
    let ny1 = new_uv.y + new_size.y / 2.0;
    let ox0 = old_uv.x - old_size.x / 2.0;
    let ox1 = old_uv.x + old_size.x / 2.0;
    let oy0 = old_uv.y - old_size.y / 2.0;
    let oy1 = old_uv.y + old_size.y / 2.0;
    let ix = (nx1.min(ox1) - nx0.max(ox0)).max(0.0);
    let iy = (ny1.min(oy1) - ny0.max(oy0)).max(0.0);
    let old_area = (old_size.x * old_size.y).max(0.01);
    (ix * iy / old_area).clamp(0.0, 1.0)
}

#[allow(clippy::too_many_arguments)]
pub fn spawn_graffiti(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    art: &mut ArtCache,
    wall: &WallSurface,
    owner: u8,
    owner_name: &str,
    owner_tag: &str,
    owner_color: Color,
    kind: GraffitiKind,
    uv: Vec2,
    existing: &[(Entity, Graffiti)],
) -> PaintOutcome {
    // shrink to fit small surfaces (poles, dumpsters, bulkheads)
    let size = Vec2::new(
        kind.size().x.min(wall.width * 0.95),
        kind.size().y.min(wall.height * 0.95),
    );
    // never let work hang off the edge of a small surface (poles, dumpsters)
    let uv = Vec2::new(
        uv.x.clamp(-(wall.width / 2.0 - size.x / 2.0).max(0.0),
                   (wall.width / 2.0 - size.x / 2.0).max(0.0)),
        uv.y.clamp(-(wall.height / 2.0 - size.y / 2.0).max(0.0),
                   (wall.height / 2.0 - size.y / 2.0).max(0.0)),
    );
    let layer = existing
        .iter()
        .filter(|(_, g)| g.wall_id == wall.id)
        .map(|(_, g)| g.layer)
        .max()
        .map(|l| l + 1)
        .unwrap_or(0);
    // Sit just in front of the visible work underneath. Counting only that,
    // not everything ever painted here, keeps busy walls flat.
    let depth = existing
        .iter()
        .filter(|(_, g)| {
            g.wall_id == wall.id && g.active
                && rect_overlap_ratio(uv, size, g.uv_center, g.size) > 0.0
        })
        .map(|(_, g)| g.depth + 1)
        .max()
        .unwrap_or(0);

    let mut fame = (kind.base_fame() as f32 * wall.fame_mult) as i32;
    let mut already_paid = 0i32;
    let mut respect = 0i32;
    let mut victim_deltas: Vec<(u8, i32)> = Vec::new();
    let mut covered_updates = Vec::new();
    let mut events = vec![GameEvent::Painted {
        player: owner,
        kind,
        wall_id: wall.id,
        zone: wall.zone,
        district: wall.district.to_string(),
    }];
    let mut notes: Vec<String> = Vec::new();

    for (entity, old) in existing {
        if old.wall_id != wall.id || !old.active {
            continue;
        }
        let overlap = rect_overlap_ratio(uv, size, old.uv_center, old.size);
        if old.owner == owner {
            // Touching up your own spot: you only get paid for what is new.
            // Covering half or more counts as repainting the whole thing.
            if overlap > 0.0 {
                let share = if overlap >= 0.5 { 1.0 } else { overlap };
                already_paid += (old.fame as f32 * share).ceil() as i32;
                covered_updates.push((*entity, old.covered.max(overlap), overlap < 0.70));
            }
            continue;
        }
        if overlap < 0.15 {
            continue;
        }
        let legit = is_legit_go_over(kind, old.kind);
        let new_covered = (old.covered + overlap).clamp(0.0, 1.0);
        let still_active = new_covered < 0.70 && !(legit && overlap > 0.55);
        covered_updates.push((*entity, new_covered, still_active));
        events.push(GameEvent::WentOver {
            attacker: owner,
            victim: old.owner,
            attacker_kind: kind,
            victim_kind: old.kind,
            legit,
        });
        if legit {
            fame += (old.fame as f32 * overlap * 0.6) as i32;
            respect += 4;
            victim_deltas.push((old.owner, -((old.fame as f32 * overlap * 0.5) as i32)));
            notes.push(format!("went over player {} legit", old.owner + 1));
        } else {
            // cross-out: you get notoriety, not respect, and you start beef
            fame += (old.fame as f32 * overlap * 0.25) as i32;
            respect -= 12;
            victim_deltas.push((old.owner, -((old.fame as f32 * overlap * 0.2) as i32)));
            notes.push(format!("CROSSED OUT player {} - beef started", old.owner + 1));
        }
    }

    let paid = (fame - already_paid).max(0);

    let center = wall.center
        + wall.right * uv.x
        + Vec3::Y * uv.y
        + wall.normal * (0.07 + depth as f32 * LAYER_STEP);
    let rotation = Quat::from_mat3(&Mat3::from_cols(wall.right, Vec3::Y, wall.normal));

    // the version comes from the layer, so every machine paints the same one
    let material = art.material(materials, owner, owner_tag, owner_color, kind, size, layer);
    let entity = commands
        .spawn((
            Mesh3d(meshes.add(Rectangle::new(size.x, size.y))),
            MeshMaterial3d(material),
            Transform::from_translation(center).with_rotation(rotation),
            Visibility::default(),
            NotShadowCaster,
            Graffiti {
                wall_id: wall.id,
                owner,
                kind,
                uv_center: uv,
                size,
                layer,
                depth,
                fame,
                active: true,
                covered: 0.0,
            },
        ))
        .id();

    let new_graffiti = Graffiti {
        wall_id: wall.id,
        owner,
        kind,
        uv_center: uv,
        size,
        layer,
        depth,
        fame,
        active: true,
        covered: 0.0,
    };
    let log = format!(
        "{} put a {} up in {} ({}) +{} fame{}",
        owner_name,
        kind.label(),
        wall.district,
        wall.zone.label(),
        paid,
        if notes.is_empty() { String::new() } else { format!(" - {}", notes.join(", ")) }
    );

    PaintOutcome {
        entity,
        new_graffiti,
        attacker_fame: paid,
        attacker_respect: respect,
        victim_deltas,
        covered_updates,
        events,
        log,
    }
}

/// Nearest paintable wall in front of the player, with clamped UV.
pub fn find_target_wall(
    player_pos: Vec3,
    walls: &[WallSurface],
    kind: GraffitiKind,
) -> Option<(WallSurface, Vec2)> {
    let hand = player_pos + Vec3::new(0.0, 1.4, 0.0);
    let mut best: Option<(f32, WallSurface, Vec2)> = None;
    for wall in walls {
        let rel = hand - wall.center;
        let plane_dist = rel.dot(wall.normal);
        // Normally you stand in front of the wall. Exception: leaning over
        // a roof edge, your hand is slightly behind the wall plane but
        // above its centre - that is how heaven spots get painted from roofs.
        let leaning_over = plane_dist >= -1.2 && hand.y > wall.center.y + 0.5;
        if (plane_dist < 0.35 && !leaning_over) || plane_dist > kind.reach() {
            continue;
        }
        let raw_uv = Vec2::new(rel.dot(wall.right), rel.y);
        if raw_uv.x.abs() > wall.width / 2.0 + 1.0 || raw_uv.y.abs() > wall.height / 2.0 + 2.5 {
            continue;
        }
        let size = Vec2::new(
            kind.size().x.min(wall.width * 0.95),
            kind.size().y.min(wall.height * 0.95),
        );
        let max_x = (wall.width / 2.0 - size.x / 2.0).max(0.0);
        let max_y = (wall.height / 2.0 - size.y / 2.0).max(0.0);
        let uv = Vec2::new(raw_uv.x.clamp(-max_x, max_x), raw_uv.y.clamp(-max_y, max_y));
        let score = plane_dist.abs() + (raw_uv - uv).length() * 0.6;
        if best.as_ref().map(|(s, _, _)| score < *s).unwrap_or(true) {
            best = Some((score, wall.clone(), uv));
        }
    }
    best.map(|(_, wall, uv)| (wall, uv))
}

#[allow(clippy::too_many_arguments)]
pub fn graffiti_input(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    walls: Res<Walls>,
    session: Res<Session>,
    mut paint: ResMut<PaintState>,
    mut queue: ResMut<PaintQueue>,
    mut players: Query<(&Transform, &mut Player, &Motor)>,
) {
    let dt = time.delta_secs().min(0.05);
    for (key, kind) in [
        (KeyCode::Digit1, GraffitiKind::Tag),
        (KeyCode::Digit2, GraffitiKind::ThrowUp),
        (KeyCode::Digit3, GraffitiKind::Piece),
        (KeyCode::Digit4, GraffitiKind::Poster),
        (KeyCode::Digit5, GraffitiKind::Sticker),
    ] {
        if keys.just_pressed(key) {
            paint.selected = kind;
            paint.progress = 0.0;
        }
    }

    for (transform, mut player, motor) in &mut players {
        if player.id != session.local_id {
            continue;
        }
        for (key, paste) in [(KeyCode::KeyB, false), (KeyCode::KeyV, true)] {
            if keys.just_pressed(key) {
                if session.authority() {
                    player.buy(paste);
                } else {
                    session.send_to_host(Msg::Buy { paste });
                }
            }
        }

        let pos = transform.translation;
        let supplied = player.has_supplies(paint.selected);
        let target = find_target_wall(pos, &walls.0, paint.selected);
        match &target {
            Some((wall, _)) => {
                if paint.target_wall != Some(wall.id) {
                    paint.target_wall = Some(wall.id);
                    paint.progress = 0.0;
                }
                paint.prompt = format!(
                    "{} wall - {} ({}) x{:.1} fame. Hold F: {}",
                    wall.district,
                    wall.zone.label(),
                    if supplied { "ready" } else { "NO SUPPLIES - B cans / V posters+stickers" },
                    wall.fame_mult,
                    paint.selected.label()
                );
            }
            None => {
                paint.target_wall = None;
                paint.progress = 0.0;
                paint.prompt = "Find a wall. Ladders (E) get you to heavens, roofs, billboards.".into();
            }
        }

        if !keys.pressed(KeyCode::KeyF) {
            paint.progress = (paint.progress - dt * 0.8).max(0.0);
            continue;
        }
        let Some((wall, uv)) = target else { continue };
        if !supplied {
            continue;
        }
        let rate = if motor.climbing { 0.55 } else { 1.0 };
        paint.progress += dt * rate / paint.selected.paint_time();
        if paint.progress < 1.0 {
            continue;
        }
        paint.progress = 0.0;
        if session.authority() {
            queue.0.push(PaintRecord {
                owner: player.id, wall_id: wall.id, kind: paint.selected, uv,
                name: player.name.clone(), tag: player.tag.clone(), replay: false,
            });
        } else {
            // tell the host where we are first, then ask
            let p = transform.translation;
            session.send_to_host(Msg::State {
                pos: [p.x, p.y, p.z],
                yaw: transform.rotation.to_euler(EulerRot::YXZ).0,
            });
            session.send_to_host(Msg::PaintRequest {
                wall_id: wall.id, kind: paint.selected, uv: [uv.x, uv.y],
            });
        }
    }
}

/// The one place queued paint reaches a wall, for players, bots and the
/// network alike. Only the host or a solo game moves fame and supplies.
#[allow(clippy::too_many_arguments)]
pub fn commit_paints(
    walls: Res<Walls>,
    mut session: ResMut<Session>,
    mut queue: ResMut<PaintQueue>,
    mut log: ResMut<Log>,
    mut events: ResMut<EventQueue>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut art: ResMut<ArtCache>,
    mut players: Query<&mut Player>,
    graffiti_q: Query<(Entity, &Graffiti)>,
) {
    if queue.0.is_empty() {
        return;
    }
    let authority = session.authority();
    let mut existing: Vec<(Entity, Graffiti)> =
        graffiti_q.iter().map(|(e, g)| (e, g.clone())).collect();
    let mut changed: Vec<Entity> = Vec::new();

    for record in std::mem::take(&mut queue.0) {
        let Some(wall) = walls.0.iter().find(|w| w.id == record.wall_id) else { continue };
        let mut human = false;
        if authority {
            let mut paid_for = false;
            for mut p in &mut players {
                if p.id == record.owner && p.has_supplies(record.kind) {
                    p.use_supplies(record.kind);
                    human = p.human;
                    paid_for = true;
                }
            }
            if !paid_for {
                continue;
            }
        }

        let color = player_color(record.owner);
        let out = spawn_graffiti(
            &mut commands, &mut meshes, &mut materials, &mut art,
            wall, record.owner, &record.name, &record.tag, color,
            record.kind, record.uv, &existing,
        );
        for (target, covered, active) in &out.covered_updates {
            for (entity, g) in &mut existing {
                if entity == target {
                    g.covered = *covered;
                    g.active = *active;
                    changed.push(*entity);
                }
            }
        }
        existing.push((out.entity, out.new_graffiti.clone()));
        crate::autoplay::record(format!("PAINTED {} {} on wall #{} ({} {}) fame {:+} :: {}",
            record.tag, record.kind.label(), wall.id, wall.district, wall.zone.label(),
            out.attacker_fame, out.log));

        if authority {
            for mut p in &mut players {
                if p.id == record.owner {
                    p.fame += out.attacker_fame;
                    p.respect = (p.respect + out.attacker_respect).clamp(0, 100);
                    if human {
                        p.heat += match wall.zone {
                            Zone::Ground | Zone::Billboard => 9.0,
                            Zone::Alley => 3.0,
                            _ => 1.5,
                        };
                    }
                }
                for (victim, delta) in &out.victim_deltas {
                    if p.id == *victim {
                        p.fame = (p.fame + delta).max(0);
                    }
                }
            }
            session.publish(&record);
        }

        if !record.replay {
            // bot work only makes the feed when it matters, or it floods
            let interesting = record.owner == session.local_id
                || record.kind == GraffitiKind::Piece
                || out.events.iter().any(|e| matches!(e, GameEvent::WentOver { .. }));
            if interesting {
                log.push(out.log);
            }
            events.0.extend(out.events);
        }
    }

    // re-inserting works even for works spawned a moment ago
    for (entity, g) in &existing {
        if changed.contains(entity) {
            let shown = if g.active { Visibility::Inherited } else { Visibility::Hidden };
            commands.entity(*entity).insert((g.clone(), shown));
        }
    }
}
