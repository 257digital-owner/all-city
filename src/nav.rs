//! Street-level pathfinding for the rivals.
//!
//! The city is boiled down once, after spawn_city, to a 1 m grid of
//! "can a writer stand here" cells. Paths are A* over that grid, then
//! straightened so rivals walk clean lines instead of staircases.
//! Rooftop routes are not covered yet: rivals still work the street.

use crate::types::*;
use bevy::prelude::*;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

const HALF: i32 = CITY_HALF as i32;
const SIDE: i32 = HALF * 2 + 1;
/// Kept a little wider than the 0.45 body radius in resolve_buildings,
/// so a rival on a path never rubs against a wall.
const CLEARANCE: f32 = 0.55;

#[derive(Resource, Default)]
pub struct NavGrid {
    blocked: Vec<bool>,
    /// Obstacle footprints (min x, min z, max x, max z), already padded.
    boxes: Vec<[f32; 4]>,
}

impl NavGrid {
    pub fn build(buildings: &[BuildingBox], platforms: &[Platform]) -> Self {
        let mut boxes = Vec::new();
        let mut add = |min: Vec3, max: Vec3| {
            // rooftop bulkheads and scaffold planks are overhead, not in the way
            if min.y < 1.0 {
                boxes.push([
                    min.x - CLEARANCE, min.z - CLEARANCE,
                    max.x + CLEARANCE, max.z + CLEARANCE,
                ]);
            }
        };
        for b in buildings { add(b.min, b.max); }
        for p in platforms { add(p.min, p.max); }

        let mut blocked = vec![false; (SIDE * SIDE) as usize];
        for b in &boxes {
            let x0 = (b[0].ceil() as i32).max(-HALF);
            let x1 = (b[2].floor() as i32).min(HALF);
            let z0 = (b[1].ceil() as i32).max(-HALF);
            let z1 = (b[3].floor() as i32).min(HALF);
            for z in z0..=z1 {
                for x in x0..=x1 {
                    blocked[Self::index(x, z)] = true;
                }
            }
        }
        Self { blocked, boxes }
    }

    fn index(x: i32, z: i32) -> usize {
        ((z + HALF) * SIDE + (x + HALF)) as usize
    }

    fn free(&self, x: i32, z: i32) -> bool {
        x.abs() <= HALF && z.abs() <= HALF
            && !self.blocked.get(Self::index(x, z)).copied().unwrap_or(true)
    }

    fn nearest_free(&self, pos: Vec3) -> Option<(i32, i32)> {
        let (cx, cz) = (pos.x.round() as i32, pos.z.round() as i32);
        let mut best: Option<(f32, (i32, i32))> = None;
        for z in cz - 3..=cz + 3 {
            for x in cx - 3..=cx + 3 {
                if !self.free(x, z) { continue; }
                let d = Vec2::new(x as f32 - pos.x, z as f32 - pos.z).length();
                if best.map(|(b, _)| d < b).unwrap_or(true) {
                    best = Some((d, (x, z)));
                }
            }
        }
        best.map(|(_, cell)| cell)
    }

    /// True if a straight walk from a to b touches no obstacle.
    fn clear_line(&self, a: Vec3, b: Vec3) -> bool {
        let start = [a.x, a.z];
        let delta = [b.x - a.x, b.z - a.z];
        !self.boxes.iter().any(|r| {
            let (mut enter, mut exit) = (0.0f32, 1.0f32);
            for axis in 0..2 {
                let (lo, hi) = (r[axis], r[axis + 2]);
                if delta[axis].abs() < 1e-6 {
                    if start[axis] <= lo || start[axis] >= hi { return false; }
                } else {
                    let t0 = (lo - start[axis]) / delta[axis];
                    let t1 = (hi - start[axis]) / delta[axis];
                    enter = enter.max(t0.min(t1));
                    exit = exit.min(t0.max(t1));
                }
            }
            enter < exit
        })
    }

    /// Waypoints from `from` to `to` at street level, or None if there is
    /// no way through. The last waypoint is `to` itself.
    pub fn find_path(&self, from: Vec3, to: Vec3) -> Option<Vec<Vec3>> {
        let start = self.nearest_free(from)?;
        let goal = self.nearest_free(to)?;
        let guess = |x: i32, z: i32| {
            let (dx, dz) = ((x - goal.0).abs(), (z - goal.1).abs());
            10 * dx.max(dz) + 4 * dx.min(dz)
        };

        let mut cost = vec![i32::MAX; self.blocked.len()];
        let mut came: Vec<(i32, i32)> = vec![(0, 0); self.blocked.len()];
        let mut open = BinaryHeap::new();
        cost[Self::index(start.0, start.1)] = 0;
        open.push(Reverse((guess(start.0, start.1), 0, start.0, start.1)));

        let mut found = false;
        while let Some(Reverse((_, g, x, z))) = open.pop() {
            if (x, z) == goal {
                found = true;
                break;
            }
            if g > cost[Self::index(x, z)] { continue; }
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
                let (nx, nz) = (x + dx, z + dz);
                // no squeezing diagonally past a corner
                if !self.free(nx, nz) || !self.free(x + dx, z) || !self.free(x, z + dz) {
                    continue;
                }
                let ng = g + if dx != 0 && dz != 0 { 14 } else { 10 };
                let i = Self::index(nx, nz);
                if ng < cost[i] {
                    cost[i] = ng;
                    came[i] = (x, z);
                    open.push(Reverse((ng + guess(nx, nz), ng, nx, nz)));
                }
            }
        }
        if !found { return None; }

        let mut points = vec![Vec3::new(to.x, 0.0, to.z)];
        let mut cell = goal;
        while cell != start {
            points.push(Vec3::new(cell.0 as f32, 0.0, cell.1 as f32));
            cell = came[Self::index(cell.0, cell.1)];
        }
        points.push(Vec3::new(start.0 as f32, 0.0, start.1 as f32));
        points.reverse();

        // straighten: keep a waypoint only where the line of walk bends
        let mut path = Vec::new();
        let mut anchor = from;
        for i in 0..points.len() - 1 {
            if !self.clear_line(anchor, points[i + 1]) {
                path.push(points[i]);
                anchor = points[i];
            }
        }
        path.push(points[points.len() - 1]);
        Some(path)
    }
}
