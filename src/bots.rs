//! The other 7 players. In solo mode bots fill the lobby; each bot
//! walks to a wall, paints, and sometimes deliberately targets your
//! work to go over it. When real networking is wired in, a connected
//! human replaces the Bot component in that slot and this system
//! simply stops driving them.

use crate::nav::NavGrid;
use crate::net::Session;
use crate::types::*;
use bevy::prelude::*;

const BOT_SPEED: f32 = 5.6;

/// Where a rival stands to paint: in front of the wall centre, on the street.
pub fn stand_point(wall: &WallSurface) -> Vec3 {
    Vec3::new(
        wall.center.x + wall.normal.x * 2.4,
        0.0,
        wall.center.z + wall.normal.z * 2.4,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn bot_ai(
    time: Res<Time>,
    walls: Res<Walls>,
    buildings: Res<Buildings>,
    nav: Res<NavGrid>,
    session: Res<Session>,
    auto: Res<crate::autoplay::AutoPlay>,
    mut rng: ResMut<Rng>,
    mut queue: ResMut<PaintQueue>,
    mut players: Query<(&mut Transform, &mut Player, Option<&mut Bot>)>,
    graffiti_q: Query<&Graffiti>,
) {
    if !session.authority() {
        return; // the host drives the bots
    }
    let dt = time.delta_secs().min(0.05);
    let existing: Vec<Graffiti> = graffiti_q.iter().cloned().collect();

    for (mut transform, mut player, bot) in &mut players {
        let Some(mut bot) = bot else { continue };
        if player.human && !(player.is_local && auto.on) {
            continue;
        }

        if bot.wait_timer > 0.0 {
            bot.wait_timer -= dt;
            continue;
        }

        // pick a target wall
        if bot.target_wall.is_none() {
            let go_over_candidates: Vec<&Graffiti> = existing
                .iter()
                .filter(|g| {
                    g.active
                        && g.owner != player.id
                        && walls.0.iter().any(|w| {
                            w.id == g.wall_id && matches!(w.zone, Zone::Ground | Zone::Alley)
                        })
                })
                .collect();

            if !go_over_candidates.is_empty() && rng.f32() < 0.45 {
                // go over somebody: match or beat their kind if we can
                let victim = go_over_candidates[rng.usize(go_over_candidates.len())].clone();
                bot.target_wall = Some(victim.wall_id);
                bot.kind = match victim.kind {
                    GraffitiKind::Piece => {
                        if rng.f32() < 0.6 { GraffitiKind::Piece } else { GraffitiKind::Tag } // sometimes a toy cross-out
                    }
                    GraffitiKind::ThrowUp => GraffitiKind::ThrowUp,
                    _ => {
                        if rng.f32() < 0.5 { GraffitiKind::ThrowUp } else { GraffitiKind::Tag }
                    }
                };
            } else {
                // random street / alley wall
                for _ in 0..24 {
                    let wall = &walls.0[rng.usize(walls.0.len())];
                    if matches!(wall.zone, Zone::Ground | Zone::Alley) {
                        bot.target_wall = Some(wall.id);
                        break;
                    }
                }
                bot.kind = match rng.f32() {
                    x if x < 0.40 => GraffitiKind::Tag,
                    x if x < 0.70 => GraffitiKind::ThrowUp,
                    x if x < 0.82 => GraffitiKind::Piece,
                    x if x < 0.92 => GraffitiKind::Poster,
                    _ => GraffitiKind::Sticker,
                };
            }
            bot.paint_timer = bot.kind.paint_time() * rng.range(0.8, 1.3);
            if player.is_local {
                // auto play pays for its supplies like you do
                if player.cans < 6 { player.buy(false); }
                if player.posters < 2 || player.stickers < 5 { player.buy(true); }
                if !player.has_supplies(bot.kind) {
                    let other = [GraffitiKind::Tag, GraffitiKind::ThrowUp, GraffitiKind::Sticker, GraffitiKind::Poster]
                        .into_iter()
                        .find(|k| player.has_supplies(*k));
                    match other {
                        Some(k) => bot.kind = k,
                        None => {
                            crate::autoplay::record(format!("OUT OF SUPPLIES money={} - waiting", player.money));
                            bot.target_wall = None;
                            bot.wait_timer = 10.0;
                            continue;
                        }
                    }
                }
                bot.paint_timer = bot.kind.paint_time() * rng.range(0.8, 1.3);
            } else {
                if player.cans < 6 { player.cans = 14; }
                if player.posters < 2 { player.posters = 8; }
                if player.stickers < 5 { player.stickers = 24; }
            }

            // work out the walk there, around the buildings
            let route = bot
                .target_wall
                .and_then(|id| walls.0.iter().find(|w| w.id == id))
                .and_then(|w| nav.find_path(transform.translation, stand_point(w)));
            bot.stuck_timer = 0.0;
            bot.last_pos = transform.translation;
            match route {
                Some(path) => {
                    if let Some(w) = walls.0.iter().find(|w| Some(w.id) == bot.target_wall) {
                        crate::autoplay::record(format!("{} heads to wall #{} ({} {}) for a {}, {} waypoints",
                            player.tag, w.id, w.district, w.zone.label(), bot.kind.label(), path.len()));
                    }
                    bot.path = path;
                }
                None => {
                    crate::autoplay::record(format!("NO PATH {} from ({:.0},{:.0}) to wall #{:?}",
                        player.tag, transform.translation.x, transform.translation.z, bot.target_wall));
                    // no way there: think again in a moment
                    bot.target_wall = None;
                    bot.wait_timer = 0.5;
                    continue;
                }
            }
        }

        let Some(wall_id) = bot.target_wall else { continue };
        let Some(wall) = walls.0.iter().find(|w| w.id == wall_id).cloned() else {
            bot.target_wall = None;
            continue;
        };

        // walk the route one waypoint at a time (bots stay at ground level;
        // rooftop bot pathing via ladders is a listed next step)
        if let Some(next) = bot.path.first().copied() {
            let to = Vec3::new(next.x - transform.translation.x, 0.0, next.z - transform.translation.z);
            let dist = to.length();
            if dist < 0.3 {
                bot.path.remove(0);
                continue;
            }
            let dir = to / dist;
            transform.translation += dir * (BOT_SPEED * dt).min(dist);
            transform.translation.y = 0.0;
            resolve_buildings(&mut transform.translation, &buildings.0);
            transform.rotation =
                Quat::from_rotation_y((-dir.x).atan2(-dir.z));

            // should never trigger on a valid route, but a rival must not
            // be able to freeze for the rest of the match
            bot.stuck_timer += dt;
            if (transform.translation - bot.last_pos).length() > 0.5 {
                bot.last_pos = transform.translation;
                bot.stuck_timer = 0.0;
            } else if bot.stuck_timer > 3.0 {
                crate::autoplay::record(format!("STUCK {} at ({:.1},{:.1}) heading to wall #{wall_id}",
                    player.tag, transform.translation.x, transform.translation.z));
                bot.target_wall = None;
                bot.path.clear();
            }
        } else {
            // face the wall and paint
            let facing = -wall.normal;
            transform.rotation =
                Quat::from_rotation_y((-facing.x).atan2(-facing.z));
            bot.paint_timer -= dt;
            if bot.paint_timer <= 0.0 {
                let uv = Vec2::new(rng.range(-2.0, 2.0), rng.range(-0.8, 0.8));
                queue.0.push(PaintRecord {
                    owner: player.id, wall_id, kind: bot.kind, uv,
                    name: player.name.clone(), tag: player.tag.clone(), replay: false,
                });
                bot.target_wall = None;
                bot.wait_timer = rng.range(2.0, 7.0);
            }
        }
    }
}
