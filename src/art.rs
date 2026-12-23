//! Graffiti artwork, generated in code: no image files, works for any
//! writer name made of A-Z and 0-9.
//!
//! Every letter is a skeleton of pen strokes. The styles differ in what is
//! dragged along that skeleton:
//!   tag      - a flat marker nib, slanted, with underline, crown, drips
//!   throw-up - a fat round nib = bubble letters, two colours, shine
//!   piece    - a square nib = blockbuster letters, fades, 3D, cloud, arrows
//! Shapes are distance fields, so outlines are just "a bit further out".
//!
//! `render` is plain pixels and knows nothing about Bevy. `ArtCache` at the
//! bottom turns the result into materials and shares them between works.

use crate::types::*;
use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Mutex;

type P = [f32; 2];
type Rgb = [f32; 3];

/// Different versions of the same work each writer rotates through.
pub const VARIANTS: u32 = 3;

pub struct Bitmap {
    pub w: usize,
    pub h: usize,
    pub rgba: Vec<u8>,
}

// ---------------------------------------------------------------- letters

/// Skeleton of one character: width, then strokes. Unit height, y up.
fn glyph(ch: char) -> Option<(f32, &'static [&'static [P]])> {
    Some(match ch.to_ascii_uppercase() {
        'A' => (0.95, &[&[[0.0, 0.0], [0.42, 1.0], [0.56, 1.0], [0.95, 0.0]], &[[0.18, 0.34], [0.8, 0.34]]]),
        'B' => (0.8, &[&[[0.0, 0.0], [0.0, 1.0], [0.6, 0.96], [0.68, 0.72], [0.45, 0.53], [0.05, 0.52]],
                       &[[0.45, 0.53], [0.8, 0.36], [0.72, 0.06], [0.0, 0.0]]]),
        'C' => (0.82, &[&[[0.82, 0.84], [0.5, 1.0], [0.1, 0.82], [0.0, 0.48], [0.12, 0.14], [0.5, 0.0], [0.82, 0.16]]]),
        'D' => (0.85, &[&[[0.0, 0.0], [0.0, 1.0], [0.52, 0.95], [0.85, 0.62], [0.82, 0.28], [0.5, 0.03], [0.0, 0.0]]]),
        'E' => (0.76, &[&[[0.76, 1.0], [0.04, 1.0], [0.0, 0.5], [0.04, 0.0], [0.76, 0.0]], &[[0.0, 0.5], [0.62, 0.52]]]),
        'F' => (0.76, &[&[[0.76, 1.0], [0.02, 1.0], [0.0, 0.5], [0.0, 0.0]], &[[0.0, 0.5], [0.6, 0.53]]]),
        'G' => (0.88, &[&[[0.82, 0.86], [0.48, 1.0], [0.1, 0.82], [0.0, 0.48], [0.12, 0.13], [0.5, 0.0],
                          [0.86, 0.12], [0.88, 0.44], [0.52, 0.44]]]),
        'H' => (0.85, &[&[[0.0, 1.0], [0.0, 0.0]], &[[0.85, 1.0], [0.85, 0.0]], &[[0.0, 0.5], [0.85, 0.5]]]),
        'I' => (0.36, &[&[[0.18, 1.0], [0.18, 0.0]]]),
        'J' => (0.74, &[&[[0.28, 1.0], [0.74, 1.0], [0.72, 0.3], [0.45, 0.0], [0.04, 0.14], [0.0, 0.32]]]),
        'K' => (0.84, &[&[[0.0, 1.0], [0.0, 0.0]], &[[0.8, 1.0], [0.06, 0.46]], &[[0.28, 0.58], [0.84, 0.0]]]),
        'L' => (0.72, &[&[[0.0, 1.0], [0.0, 0.02], [0.72, 0.0]]]),
        'M' => (1.15, &[&[[0.0, 0.0], [0.1, 1.0], [0.57, 0.34], [1.05, 1.0], [1.15, 0.0]]]),
        'N' => (0.88, &[&[[0.0, 0.0], [0.02, 1.0], [0.86, 0.0], [0.88, 1.0]]]),
        'O' => (0.92, &[&[[0.46, 1.0], [0.08, 0.8], [0.0, 0.46], [0.12, 0.13], [0.46, 0.0], [0.82, 0.13],
                          [0.92, 0.5], [0.82, 0.84], [0.46, 1.0]]]),
        'P' => (0.8, &[&[[0.0, 0.0], [0.0, 1.0], [0.58, 0.98], [0.8, 0.74], [0.6, 0.46], [0.02, 0.4]]]),
        'Q' => (0.95, &[&[[0.46, 1.0], [0.08, 0.8], [0.0, 0.46], [0.12, 0.13], [0.46, 0.0], [0.82, 0.13],
                          [0.92, 0.5], [0.82, 0.84], [0.46, 1.0]], &[[0.55, 0.32], [1.0, -0.08]]]),
        'R' => (0.84, &[&[[0.0, 0.0], [0.0, 1.0], [0.58, 0.98], [0.78, 0.75], [0.58, 0.48], [0.02, 0.44]],
                       &[[0.4, 0.46], [0.84, 0.0]]]),
        'S' => (0.78, &[&[[0.76, 0.86], [0.42, 1.0], [0.06, 0.82], [0.12, 0.58], [0.62, 0.46], [0.78, 0.22],
                          [0.42, 0.0], [0.0, 0.13]]]),
        'T' => (0.88, &[&[[0.0, 1.0], [0.88, 1.0]], &[[0.44, 1.0], [0.44, 0.0]]]),
        'U' => (0.85, &[&[[0.0, 1.0], [0.0, 0.3], [0.2, 0.03], [0.62, 0.03], [0.84, 0.3], [0.85, 1.0]]]),
        'V' => (0.92, &[&[[0.0, 1.0], [0.4, 0.0], [0.52, 0.0], [0.92, 1.0]]]),
        'W' => (1.25, &[&[[0.0, 1.0], [0.22, 0.0], [0.62, 0.66], [1.03, 0.0], [1.25, 1.0]]]),
        'X' => (0.9, &[&[[0.0, 1.0], [0.9, 0.0]], &[[0.88, 1.0], [0.02, 0.0]]]),
        'Y' => (0.88, &[&[[0.0, 1.0], [0.43, 0.46], [0.88, 1.0]], &[[0.43, 0.46], [0.43, 0.0]]]),
        'Z' => (0.84, &[&[[0.02, 1.0], [0.82, 1.0], [0.0, 0.0], [0.84, 0.0]]]),
        '0' => (0.8, &[&[[0.4, 1.0], [0.05, 0.78], [0.0, 0.46], [0.1, 0.12], [0.4, 0.0], [0.7, 0.12],
                         [0.8, 0.5], [0.72, 0.84], [0.4, 1.0]], &[[0.28, 0.3], [0.52, 0.7]]]),
        '1' => (0.42, &[&[[0.0, 0.76], [0.28, 1.0], [0.28, 0.0]]]),
        '2' => (0.78, &[&[[0.02, 0.8], [0.36, 1.0], [0.72, 0.8], [0.6, 0.48], [0.0, 0.0], [0.78, 0.0]]]),
        '3' => (0.74, &[&[[0.02, 0.98], [0.68, 0.98], [0.3, 0.58], [0.7, 0.42], [0.64, 0.1], [0.3, 0.0], [0.0, 0.12]]]),
        '4' => (0.82, &[&[[0.56, 0.0], [0.56, 1.0], [0.0, 0.32], [0.82, 0.32]]]),
        '5' => (0.76, &[&[[0.72, 1.0], [0.08, 1.0], [0.04, 0.58], [0.5, 0.6], [0.76, 0.3], [0.5, 0.02], [0.0, 0.08]]]),
        '6' => (0.78, &[&[[0.68, 0.96], [0.2, 0.76], [0.0, 0.34], [0.3, 0.0], [0.72, 0.1], [0.74, 0.44], [0.4, 0.56], [0.06, 0.38]]]),
        '7' => (0.78, &[&[[0.0, 1.0], [0.78, 1.0], [0.28, 0.0]]]),
        '8' => (0.78, &[&[[0.4, 0.54], [0.08, 0.72], [0.16, 0.95], [0.4, 1.0], [0.66, 0.93], [0.7, 0.72], [0.4, 0.54],
                          [0.02, 0.3], [0.12, 0.06], [0.4, 0.0], [0.7, 0.07], [0.78, 0.3], [0.4, 0.54]]]),
        '9' => (0.78, &[&[[0.72, 0.62], [0.38, 0.44], [0.04, 0.6], [0.08, 0.9], [0.42, 1.0], [0.74, 0.84], [0.72, 0.4], [0.5, 0.0]]]),
        _ => return None,
    })
}

/// Rounds a stroke off into a flowing line through the same points.
fn smooth(pts: &[P]) -> Vec<P> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let n = pts.len();
    let closed = pts[0] == pts[n - 1];
    let at = |i: i32| -> P {
        if i < 0 { if closed { pts[n - 2] } else { pts[0] } }
        else if i as usize >= n { if closed { pts[1] } else { pts[n - 1] } }
        else { pts[i as usize] }
    };
    let mut out = vec![pts[0]];
    for i in 0..n as i32 - 1 {
        let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        for k in 1..=6 {
            let t = k as f32 / 6.0;
            let f = |j: usize| {
                0.5 * (2.0 * b[j] + (c[j] - a[j]) * t
                    + (2.0 * a[j] - 5.0 * b[j] + 4.0 * c[j] - d[j]) * t * t
                    + (3.0 * b[j] - a[j] - 3.0 * c[j] + d[j]) * t * t * t)
            };
            out.push([f(0), f(1)]);
        }
    }
    out
}

struct Letter {
    strokes: Vec<Vec<P>>,
}

struct Lettering {
    letters: Vec<Letter>,
    /// arrows, underlines and so on, placed in the same space as the letters
    extras: Vec<Vec<P>>,
}

impl Lettering {
    fn bounds(&self) -> (P, P) {
        let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
        let strokes = self.letters.iter().flat_map(|l| l.strokes.iter()).chain(self.extras.iter());
        for p in strokes.flatten() {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        (lo, hi)
    }

    /// Scale onto a w x h pixel canvas (y down). `pad` = room to leave on
    /// the left, top, right and bottom in letter heights; `stretch` = how
    /// far proportions may bend to fill the space. Returns pixels per
    /// letter height, for pen sizes.
    fn fit(&mut self, w: f32, h: f32, pad: [f32; 4], stretch: f32) -> f32 {
        let (lo, hi) = self.bounds();
        let (bw, bh) = ((hi[0] - lo[0]).max(0.05), (hi[1] - lo[1]).max(0.05));
        let (px, py) = (pad[0] + pad[2], pad[1] + pad[3]);
        let s = (w / (bw + px)).min(h / (bh + py));
        let sx = ((w - px * s) / bw).min(s * stretch);
        let sy = ((h - py * s) / bh).min(s * stretch);
        let ox = (w - px * s - bw * sx) / 2.0 + pad[0] * s;
        let oy = (h - py * s - bh * sy) / 2.0 + pad[1] * s;
        let map = |p: &mut P| {
            *p = [ox + (p[0] - lo[0]) * sx, oy + (hi[1] - p[1]) * sy];
        };
        self.letters.iter_mut().flat_map(|l| l.strokes.iter_mut()).flatten().for_each(map);
        self.extras.iter_mut().flatten().for_each(map);
        s
    }
}

struct Layout {
    round: bool,     // flowing strokes instead of straight ones
    gap: f32,        // space between letters; fat pens need more
    slant: f32,
    tilt: f32,       // random rotation per letter
    bounce: f32,     // random baseline shift
    grow: f32,       // random height change
    first: f32,      // size of the first letter
}

fn lay_out(text: &str, style: &Layout, stacked: bool, rng: &mut Rng) -> Lettering {
    let mut letters = Vec::new();
    let mut pen = 0.0f32;
    for (width, strokes) in text.chars().filter_map(glyph) {
        let size = if letters.is_empty() { style.first } else { 1.0 }
            + rng.range(-style.grow, style.grow);
        let angle = rng.range(-style.tilt, style.tilt);
        let lift = rng.range(-style.bounce, style.bounce);
        let (sin, cos) = angle.sin_cos();
        let place = |p: &P| -> P {
            let (x, y) = ((p[0] - width / 2.0) * size, (p[1] - 0.5) * size);
            let (x, y) = (x * cos - y * sin, x * sin + y * cos);
            let x = x + y * style.slant;
            if stacked {
                [x, y - pen]
            } else {
                [pen + width * size / 2.0 + x, y + lift + 0.5]
            }
        };
        let strokes = strokes
            .iter()
            .map(|s| {
                let s = if style.round { smooth(s) } else { s.to_vec() };
                s.iter().map(place).collect()
            })
            .collect();
        letters.push(Letter { strokes });
        pen += if stacked { size + style.gap } else { width * size + style.gap };
    }
    Lettering { letters, extras: Vec::new() }
}

// ----------------------------------------------------------------- shapes

#[derive(Clone, Copy)]
enum Nib {
    Round(f32),
    /// half length, half width, angle: a marker or fat-cap edge
    Flat(f32, f32, f32),
}

/// Signed distance in pixels to a shape; negative = inside. Only filled in
/// near the shape, everything else stays "far away".
#[derive(Clone)]
struct Field {
    w: usize,
    h: usize,
    d: Vec<f32>,
}

const FAR: f32 = 1.0e6;

impl Field {
    fn new(w: usize, h: usize) -> Self {
        Self { w, h, d: vec![FAR; w * h] }
    }

    fn at(&self, x: i32, y: i32) -> f32 {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 { FAR } else { self.d[y as usize * self.w + x as usize] }
    }

    fn add(&mut self, lo: P, hi: P, dist: impl Fn(P) -> f32) {
        let x0 = lo[0].floor().max(0.0) as usize;
        let y0 = lo[1].floor().max(0.0) as usize;
        let x1 = (hi[0].ceil().max(0.0) as usize).min(self.w);
        let y1 = (hi[1].ceil().max(0.0) as usize).min(self.h);
        for y in y0..y1 {
            for x in x0..x1 {
                let d = &mut self.d[y * self.w + x];
                *d = d.min(dist([x as f32 + 0.5, y as f32 + 0.5]));
            }
        }
    }

    /// Drag a nib along a stroke. `reach` = how far outside the shape the
    /// distance is still needed (the widest outline that will be drawn).
    fn stroke(&mut self, pts: &[P], nib: Nib, reach: f32) {
        let r = reach + match nib { Nib::Round(r) => r, Nib::Flat(a, b, _) => a.hypot(b) };
        for pair in pts.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let d = [b[0] - a[0], b[1] - a[1]];
            let lo = [a[0].min(b[0]) - r, a[1].min(b[1]) - r];
            let hi = [a[0].max(b[0]) + r, a[1].max(b[1]) + r];
            match nib {
                Nib::Round(radius) => {
                    let len2 = (d[0] * d[0] + d[1] * d[1]).max(1e-6);
                    self.add(lo, hi, |p| {
                        let q = [p[0] - a[0], p[1] - a[1]];
                        let t = ((q[0] * d[0] + q[1] * d[1]) / len2).clamp(0.0, 1.0);
                        (q[0] - t * d[0]).hypot(q[1] - t * d[1]) - radius
                    });
                }
                Nib::Flat(ha, hb, angle) => {
                    // distance measured with the nib's own square corners, so
                    // outlines stay sharp: the best t is one of eight crossings
                    let (sin, cos) = angle.sin_cos();
                    let (du, dv) = (d[0] * cos + d[1] * sin, d[1] * cos - d[0] * sin);
                    let inv = |x: f32| if x.abs() < 1e-5 { 0.0 } else { 1.0 / x };
                    let (iu, iv, im, ip) = (inv(du), inv(dv), inv(du - dv), inv(du + dv));
                    let k = ha - hb;
                    self.add(lo, hi, |p| {
                        let q = [p[0] - a[0], p[1] - a[1]];
                        let (u, v) = (q[0] * cos + q[1] * sin, q[1] * cos - q[0] * sin);
                        let mut best = FAR;
                        for t in [0.0, 1.0, u * iu, v * iv,
                                  (u - v - k) * im, (u - v + k) * im,
                                  (u + v - k) * ip, (u + v + k) * ip] {
                            let t = t.clamp(0.0, 1.0);
                            best = best.min(((u - t * du).abs() - ha).max((v - t * dv).abs() - hb));
                        }
                        best
                    });
                }
            }
        }
    }

    /// Convex shape with sharp corners, any winding.
    fn polygon(&mut self, pts: &[P], reach: f32) {
        let n = pts.len();
        let mid = [pts.iter().map(|p| p[0]).sum::<f32>() / n as f32, pts.iter().map(|p| p[1]).sum::<f32>() / n as f32];
        let far = pts.iter().map(|p| (p[0] - mid[0]).hypot(p[1] - mid[1])).fold(0.0, f32::max);
        let area: f32 = (0..n).map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            a[0] * b[1] - a[1] * b[0]
        }).sum();
        let edges: Vec<(P, P)> = (0..n).map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            let d = [b[0] - a[0], b[1] - a[1]];
            let len = d[0].hypot(d[1]).max(1e-6) * area.signum();
            (a, [d[1] / len, -d[0] / len])
        }).collect();
        let r = reach * 3.0;
        let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
        for p in pts {
            for k in 0..2 { lo[k] = lo[k].min(p[k] - r); hi[k] = hi[k].max(p[k] + r); }
        }
        self.add(lo, hi, |p| {
            edges.iter().map(|(a, n)| (p[0] - a[0]) * n[0] + (p[1] - a[1]) * n[1])
                // outlines of a sharp tip would shoot off into a spike
                .fold((p[0] - mid[0]).hypot(p[1] - mid[1]) - far, f32::max)
        });
    }

    fn dot(&mut self, c: P, r: f32, reach: f32) {
        self.stroke(&[c, [c[0] + 0.01, c[1]]], Nib::Round(r), reach);
    }

    fn merge(&mut self, other: &Field) {
        for (a, b) in self.d.iter_mut().zip(&other.d) { *a = a.min(*b); }
    }

    /// The solid swept out by pushing the shape along (dx, dy): block 3D.
    fn extrude(&self, dx: f32, dy: f32) -> Field {
        let mut out = self.clone();
        let steps = dx.abs().max(dy.abs()).ceil().max(1.0) as i32;
        let mut done = (0, 0);
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            let (sx, sy) = ((dx * t).round() as i32, (dy * t).round() as i32);
            if (sx, sy) == done { continue; }
            done = (sx, sy);
            for y in 0..self.h as i32 {
                for x in 0..self.w as i32 {
                    let v = self.at(x - sx, y - sy);
                    let d = &mut out.d[y as usize * self.w + x as usize];
                    if v < *d { *d = v; }
                }
            }
        }
        out
    }
}

// ----------------------------------------------------------------- colour

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// Same colour, hue turned by a fraction of the wheel.
fn turn_hue(c: Rgb, turn: f32) -> Rgb {
    let (max, min) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
    let d = (max - min).max(1e-5);
    let h = if max == c[0] { (c[1] - c[2]) / d }
        else if max == c[1] { 2.0 + (c[2] - c[0]) / d }
        else { 4.0 + (c[0] - c[1]) / d };
    let h = (h / 6.0 + turn).rem_euclid(1.0) * 6.0;
    let f = |n: f32| {
        let k = (n + h) % 6.0;
        max - d * (k.min(4.0 - k)).clamp(0.0, 1.0)
    };
    [f(5.0), f(3.0), f(1.0)]
}

const WHITE: Rgb = [0.97, 0.97, 0.95];
const BLACK: Rgb = [0.05, 0.05, 0.07];

struct Canvas {
    w: usize,
    h: usize,
    px: Vec<[f32; 4]>,
}

impl Canvas {
    fn new(w: usize, h: usize) -> Self {
        Self { w, h, px: vec![[0.0; 4]; w * h] }
    }

    fn put(&mut self, i: usize, c: Rgb, a: f32) {
        if a <= 0.0 { return; }
        let p = &mut self.px[i];
        let under = p[3] * (1.0 - a);
        let total = a + under;
        for k in 0..3 { p[k] = (c[k] * a + p[k] * under) / total; }
        p[3] = total;
    }

    /// Fill everything within `grow` pixels of the shape.
    fn fill(&mut self, f: &Field, grow: f32, colour: impl Fn(f32, f32) -> Rgb) {
        for i in 0..f.d.len() {
            let a = (0.5 + grow - f.d[i]).clamp(0.0, 1.0);
            if a > 0.0 {
                self.put(i, colour((i % self.w) as f32, (i / self.w) as f32), a);
            }
        }
    }

    /// Gloss line just inside the edges that face up and to the left.
    fn shine(&mut self, f: &Field, inset: f32, width: f32, strength: f32) {
        for i in 0..f.d.len() {
            let d = -f.d[i];
            if d < inset - 1.0 || d > inset + width + 1.0 { continue; }
            let (x, y) = ((i % self.w) as i32, (i / self.w) as i32);
            let n = [f.at(x + 1, y) - f.at(x - 1, y), f.at(x, y + 1) - f.at(x, y - 1)];
            let len = n[0].hypot(n[1]);
            // skip the creases in the middle of a stroke
            if !(1.3..=2.3).contains(&len) { continue; }
            let facing = (-n[0] * 0.6 - n[1] * 0.8) / len;
            let band = (d - inset + 0.5).min(inset + width - d + 0.5).clamp(0.0, 1.0);
            self.put(i, WHITE, band * ((facing - 0.72) * 8.0).clamp(0.0, 1.0) * strength);
        }
    }

    /// Shaded side: the strip of fill along the bottom right edges.
    fn shade(&mut self, f: &Field, shift: f32, colour: Rgb, strength: f32) {
        let s = shift.round() as i32;
        for i in 0..f.d.len() {
            let inside = (0.5 - f.d[i]).clamp(0.0, 1.0);
            if inside == 0.0 { continue; }
            let (x, y) = ((i % self.w) as i32, (i / self.w) as i32);
            let edge = (f.at(x + s, y + s).min(9.0) + 0.5).clamp(0.0, 1.0);
            self.put(i, colour, inside * edge * strength);
        }
    }

    fn sparkle(&mut self, c: P, r: f32) {
        let mut f = Field::new(self.w, self.h);
        let t = r * 0.16;
        f.polygon(&[[c[0], c[1] - r], [c[0] + t, c[1]], [c[0], c[1] + r], [c[0] - t, c[1]]], 2.0);
        f.polygon(&[[c[0] - r, c[1]], [c[0], c[1] - t], [c[0] + r, c[1]], [c[0], c[1] + t]], 2.0);
        f.dot(c, r * 0.2, 2.0);
        self.fill(&f, 0.0, |_, _| WHITE);
    }

    fn finish(self) -> Bitmap {
        let mut rgba = Vec::with_capacity(self.px.len() * 4);
        for p in &self.px {
            for v in p { rgba.push((v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8); }
        }
        Bitmap { w: self.w, h: self.h, rgba }
    }
}

// ----------------------------------------------------------------- styles

fn letters_field(l: &Lettering, w: usize, h: usize, nib: Nib, reach: f32) -> Field {
    let mut f = Field::new(w, h);
    for s in l.letters.iter().flat_map(|l| &l.strokes).chain(&l.extras) {
        f.stroke(s, nib, reach);
    }
    f
}

fn tag(text: &str, colour: Rgb, w: usize, h: usize, variant: u32, rng: &mut Rng) -> Canvas {
    let stacked = (w as f32) < h as f32 * 0.8;
    let style = Layout { round: true, gap: if stacked { 0.2 } else { 0.17 }, slant: 0.26, tilt: 0.1, bounce: 0.05, grow: 0.08, first: 1.18 };
    let mut l = lay_out(text, &style, stacked, rng);
    let (lo, hi) = l.bounds();
    if !stacked {
        let (x0, x1, y) = (lo[0], hi[0], lo[1]);
        // the underline: out of the last letter, back under the name, flick
        match variant % 3 {
            0 => {
                l.extras.push(smooth(&[[x0 - 0.1, y - 0.24], [(x0 + x1) / 2.0, y - 0.12], [x1 + 0.4, y - 0.2]]));
                l.extras.push(vec![[x1 + 0.16, y - 0.03], [x1 + 0.42, y - 0.2], [x1 + 0.14, y - 0.34]]);
            }
            1 => {
                l.extras.push(smooth(&[[x0 - 0.1, y - 0.1], [(x0 + x1) / 2.0, y - 0.22], [x1 + 0.25, y - 0.08]]));
                for i in 0..3 {
                    let x = (x0 + x1) / 2.0 - 0.2 + i as f32 * 0.2;
                    l.extras.push(vec![[x, y - 0.38], [x + 0.03, y - 0.37]]);
                }
            }
            _ => {
                l.extras.push(smooth(&[[x0 - 0.1, y - 0.16], [x0 + (x1 - x0) * 0.35, y - 0.08],
                    [x0 + (x1 - x0) * 0.65, y - 0.26], [x1 + 0.3, y - 0.12]]));
                // star signed off at the end
                let (cx, cy) = (x1 + 0.3, y + 0.75);
                let tip = |k: i32| {
                    let a = k as f32 * 2.0 * std::f32::consts::TAU / 5.0;
                    [cx + a.sin() * 0.24, cy + a.cos() * 0.24]
                };
                l.extras.push((0..=5).map(tip).collect());
            }
        }
    }
    // crown over the first letter, or the name in quotes
    let (cx, cy) = {
        let first = Lettering { letters: vec![Letter { strokes: l.letters[0].strokes.clone() }], extras: vec![] };
        let (a, b) = first.bounds();
        ((a[0] + b[0]) / 2.0 + 0.14, b[1] + 0.17)
    };
    match variant % 3 {
        0 => l.extras.push(vec![[cx - 0.24, cy], [cx - 0.3, cy + 0.26], [cx - 0.11, cy + 0.1], [cx, cy + 0.3],
            [cx + 0.11, cy + 0.1], [cx + 0.3, cy + 0.26], [cx + 0.24, cy], [cx - 0.24, cy]]),
        1 if !stacked => for x in [lo[0] + 0.02, lo[0] + 0.16, hi[0] + 0.14, hi[0] + 0.28] {
            l.extras.push(vec![[x + 0.06, hi[1] + 0.02], [x, hi[1] - 0.2]]);
        },
        _ => {}
    }

    let s = l.fit(w as f32, h as f32, [0.14, 0.12, 0.14, 0.16], 1.6);
    let nib = Nib::Flat(0.115 * s, 0.045 * s, -0.75);
    let thin = Nib::Flat(0.06 * s, 0.03 * s, -0.75);
    let extras = std::mem::take(&mut l.extras);
    let mut f = letters_field(&l, w, h, nib, 2.0);
    for (i, line) in extras.iter().enumerate() {
        // the underline comes first and gets the full marker
        f.stroke(line, if i == 0 && !stacked { nib } else { thin }, 2.0);
    }
    // paint runs where the marker sat longest
    for letter in l.letters.iter() {
        if rng.f32() > 0.55 { continue; }
        let Some(p) = letter.strokes.last().and_then(|s| s.last()) else { continue };
        let end = (p[1] + rng.range(0.12, 0.34) * s).min(h as f32 - 0.05 * s);
        f.stroke(&[*p, [p[0], end]], Nib::Round(0.022 * s), 2.0);
        f.dot([p[0], end], 0.036 * s, 2.0);
    }
    let mut c = Canvas::new(w, h);
    c.fill(&f, 0.0, |_, _| colour);
    c
}

fn throw_up(text: &str, colour: Rgb, w: usize, h: usize, variant: u32, rng: &mut Rng) -> Canvas {
    let stacked = (w as f32) < h as f32 * 0.8;
    let style = Layout { round: true, gap: if stacked { 0.16 } else { 0.2 }, slant: 0.0, tilt: 0.12, bounce: 0.07, grow: 0.07, first: 1.12 };
    let mut l = lay_out(text, &style, stacked, rng);
    let (r, line, halo) = (0.235, 0.05, 0.12);
    let pad = r + halo;
    let s = l.fit(w as f32, h as f32, [pad, pad, pad, pad], 1.35);
    let (r, line, halo) = (r * s, line * s, halo * s - 1.0);

    let fields: Vec<Field> = l.letters.iter().map(|letter| {
        let mut f = Field::new(w, h);
        for stroke in &letter.strokes { f.stroke(stroke, Nib::Round(r), halo + 2.0); }
        f
    }).collect();
    let mut all = Field::new(w, h);
    for f in &fields { all.merge(f); }

    // each version flips the scheme: full colour, white fill, or silver
    let (fill, low, outline, edge) = match variant % 3 {
        0 => (colour, mix(colour, BLACK, 0.28), BLACK, WHITE),
        1 => (WHITE, mix(WHITE, colour, 0.35), mix(colour, BLACK, 0.25), mix(colour, WHITE, 0.72)),
        _ => ([0.80, 0.82, 0.86], [0.60, 0.63, 0.69], BLACK, colour),
    };
    let mut c = Canvas::new(w, h);
    c.fill(&all, halo, |_, _| edge);
    c.fill(&all, line * 1.25, |_, _| outline);
    // letters tuck behind each other from right to left
    for f in fields.iter().rev() {
        c.fill(f, line, |_, _| outline);
        c.fill(f, 0.0, |_, _| fill);
        c.shade(f, 0.075 * s, low, 1.0);
        c.shine(f, 0.055 * s, 0.045 * s, 0.95);
    }
    c
}

fn piece(text: &str, colour: Rgb, w: usize, h: usize, variant: u32, rng: &mut Rng) -> Canvas {
    let stacked = (w as f32) < h as f32 * 0.8;
    let style = Layout { round: false, gap: if stacked { 0.3 } else { 0.33 }, slant: 0.0, tilt: 0.1, bounce: 0.07, grow: 0.08, first: 1.14 };
    let mut l = lay_out(text, &style, stacked, rng);
    let count = l.letters.len();
    // connections: a kick out of the first and last letter, ending in arrows
    if !stacked {
        let (lo, hi) = l.bounds();
        l.extras.push(vec![[hi[0] - 0.1, lo[1] + 0.06], [hi[0] + 0.4, lo[1] + 0.1], [hi[0] + 0.5, lo[1] + 0.52]]);
        l.extras.push(vec![[lo[0] + 0.1, hi[1] - 0.1], [lo[0] - 0.36, hi[1] - 0.12], [lo[0] - 0.46, hi[1] - 0.52]]);
    }
    let (r, line, key) = (0.155, 0.045, 0.1);
    let (dx, dy): (f32, f32) = (if variant % 2 == 0 { -0.17 } else { 0.17 }, 0.17);
    let cloud = 0.16;
    let pad = r * 1.2 + key + cloud;
    let s = l.fit(w as f32, h as f32,
        [pad + (-dx).max(0.0), pad, pad + dx.max(0.0), pad + dy], 1.4);
    let (r, line, key, cloud, dx, dy) = (r * s, line * s, key * s, cloud * s, dx * s, dy * s);
    let nib = Nib::Flat(r * 1.08, r * 0.92, 0.16);
    let reach = key + 2.0;

    let mut fields: Vec<Field> = l.letters.iter().map(|letter| {
        let mut f = Field::new(w, h);
        for stroke in &letter.strokes { f.stroke(stroke, nib, reach); }
        f
    }).collect();
    for (i, arm) in l.extras.iter().enumerate() {
        let f = &mut fields[if i == 0 { count - 1 } else { 0 }];
        f.stroke(arm, Nib::Flat(r * 0.6, r * 0.55, 0.16), reach);
        let (a, b) = (arm[arm.len() - 2], arm[arm.len() - 1]);
        let d = [b[0] - a[0], b[1] - a[1]];
        let len = d[0].hypot(d[1]).max(1e-3);
        let d = [d[0] / len * r, d[1] / len * r];
        f.polygon(&[
            [b[0] + d[0] * 2.1, b[1] + d[1] * 2.1],
            [b[0] - d[1] * 1.8, b[1] + d[0] * 1.8],
            [b[0] + d[1] * 1.8, b[1] - d[0] * 1.8],
        ], reach);
    }
    let mut all = Field::new(w, h);
    for f in &fields { all.merge(f); }
    let block = all.extrude(dx, dy);

    // colour scheme
    let accent = turn_hue(colour, [0.48, 0.36, 0.6][variant as usize % 3]);
    let bright = mix(turn_hue(colour, 0.09), WHITE, 0.45);
    let deep = mix(turn_hue(colour, -0.08), BLACK, 0.18);
    let back = mix(accent, WHITE, 0.35);
    let side = mix(accent, BLACK, 0.45);

    let mut c = Canvas::new(w, h);
    // cloud behind everything, puffed out around the letters
    let mut puff = Field::new(w, h);
    for p in l.letters.iter().flat_map(|l| &l.strokes).chain(&l.extras).flatten() {
        let size = r * 1.2 + key + cloud * rng.range(0.55, 0.95);
        puff.dot([p[0] + dx * 0.5, p[1] + dy * 0.5], size, 3.0);
    }
    c.fill(&puff, 0.0, |_, _| mix(back, BLACK, 0.55));
    c.fill(&puff, -0.035 * s, |_, y| mix(back, WHITE, 0.45 - 0.6 * y / h as f32));

    // keyline, 3D block, then the letters one by one
    c.fill(&block, key, |_, _| WHITE);
    c.fill(&block, line, |_, _| BLACK);
    c.fill(&block, -line * 0.4, |_, y| mix(side, BLACK, 0.45 * y / h as f32));

    let (top, bottom) = {
        let (lo, hi) = l.bounds();
        (lo[1] - r, hi[1] + r)
    };
    let phase = rng.range(0.0, 6.0);
    let split = |x: f32| 0.56 + 0.055 * (x / s * 4.2 + phase).sin() + 0.025 * (x / s * 9.7 + phase).sin();
    let mut bubbles = Field::new(w, h);
    for _ in 0..(14 * count) {
        let p = [rng.range(0.0, w as f32), top + (bottom - top) * rng.range(0.5, 0.98)];
        bubbles.dot(p, s * rng.range(0.018, 0.055), 2.0);
    }
    for f in fields.iter().rev() {
        c.fill(f, line, |_, _| BLACK);
        c.fill(f, 0.0, |x, y| {
            let t = (y - top) / (bottom - top);
            let cut = split(x);
            // fade above the wave, second fade below it
            if t < cut {
                mix(bright, colour, t / cut * 1.15)
            } else if t < cut + 0.035 {
                WHITE
            } else {
                mix(deep, mix(deep, accent, 0.75), (t - cut) / (1.0 - cut))
            }
        });
        for i in 0..f.d.len() {
            let a = (0.5 - f.d[i]).clamp(0.0, 1.0) * (0.5 - bubbles.d[i]).clamp(0.0, 1.0);
            if a > 0.0 { c.put(i, bright, a * 0.85); }
        }
        c.shade(f, 0.05 * s, BLACK, 0.28);
        c.shine(f, 0.035 * s, 0.03 * s, 0.95);
    }
    // stars on a couple of corners
    for i in [0, count - 1] {
        let Some(p) = l.letters[i].strokes.first().and_then(|s| s.iter().min_by(|a, b| a[1].total_cmp(&b[1]))) else { continue };
        c.sparkle([p[0] - r * 0.5, p[1] - r * 0.5], 0.19 * s);
    }
    c
}

fn small_caps(c: &mut Canvas, text: &str, x: [f32; 2], y: [f32; 2], weight: f32, colour: Rgb, rng: &mut Rng) {
    let style = Layout { round: false, gap: 0.3, slant: 0.0, tilt: 0.0, bounce: 0.0, grow: 0.0, first: 1.0 };
    let mut l = lay_out(text, &style, false, rng);
    let (bw, bh) = (x[1] - x[0], y[1] - y[0]);
    let s = l.fit(bw, bh, [weight; 4], 1.5);
    for p in l.letters.iter_mut().flat_map(|l| l.strokes.iter_mut()).flatten() {
        p[0] += x[0];
        p[1] += y[0];
    }
    let f = letters_field(&l, c.w, c.h, Nib::Flat(weight * s, weight * s, 0.0), 2.0);
    c.fill(&f, 0.0, |_, _| colour);
}

fn poster(text: &str, colour: Rgb, w: usize, h: usize, variant: u32, rng: &mut Rng) -> Canvas {
    let (fw, fh) = (w as f32, h as f32);
    let mut c = Canvas::new(w, h);
    let paper: Rgb = [0.93, 0.91, 0.85];
    // hand-torn sheet
    let mut sheet = Vec::new();
    let m = fw * 0.03;
    let (a, b) = (rng.range(0.0, 6.0), rng.range(0.0, 6.0));
    let tear = |t: f32, k: f32| m * (0.6 + 0.35 * (t * 0.11 + k).sin() + 0.25 * (t * 0.31 + k * 2.0).sin());
    for y in 0..h {
        for x in 0..w {
            let (x, y) = (x as f32, y as f32);
            let d = (x - tear(y, a)).min(fw - x - tear(y, b)).min(y - tear(x, b)).min(fh - y - tear(x, a));
            sheet.push(-d);
        }
    }
    let sheet = Field { w, h, d: sheet };
    // sunburst from behind the can
    let centre = [fw * 0.5, fh * 0.42];
    let rays = 9.0;
    let spin = rng.range(0.0, 1.0);
    let ground = if variant % 2 == 0 { colour } else { BLACK };
    let ray = if variant % 2 == 0 { mix(colour, WHITE, 0.35) } else { colour };
    c.fill(&sheet, 0.0, |_, _| paper);
    c.fill(&sheet, -fw * 0.05, |x, y| {
        let angle = (y - centre[1]).atan2(x - centre[0]) / std::f32::consts::TAU;
        let wave = ((angle * rays + spin).rem_euclid(1.0) - 0.5).abs() - 0.25;
        let soft = (x - centre[0]).hypot(y - centre[1]) * std::f32::consts::TAU / rays;
        mix(ground, ray, 0.5 + wave * soft)
    });
    // spray can
    let u = (fw * 0.13).min(fh * 0.085);
    let [cx, cy] = centre;
    let mut can = Field::new(w, h);
    can.stroke(&[[cx, cy - u * 0.4], [cx, cy + u * 1.7]], Nib::Flat(u * 1.05, u * 0.8, 0.0), u);
    can.stroke(&[[cx - u * 0.35, cy - u * 1.25], [cx + u * 0.35, cy - u * 1.25]], Nib::Round(u * 0.55), u);
    can.stroke(&[[cx, cy - u * 1.9], [cx, cy - u * 2.1]], Nib::Flat(u * 0.3, u * 0.16, 0.0), u);
    // burst of paint from the cap
    let mut mist = Field::new(w, h);
    for _ in 0..70 {
        let t = rng.range(0.08, 1.0);
        let p = [cx - u * (0.45 + t * 2.4), cy - u * (2.05 + rng.range(-0.62, 0.62) * t)];
        mist.dot(p, u * rng.range(0.03, 0.05 + 0.13 * t), 3.0);
    }
    c.fill(&mist, 1.0, |_, _| if variant % 2 == 0 { BLACK } else { paper });
    c.fill(&can, u * 0.42, |_, _| paper);
    c.fill(&can, u * 0.2, |_, _| BLACK);
    let label = if variant % 2 == 0 { BLACK } else { colour };
    c.fill(&can, 0.0, |x, y| {
        if y < cy - u * 1.68 { WHITE }
        else if y < cy - u * 1.02 { [0.66, 0.67, 0.71] }
        else if y > cy + u * 0.1 && y < cy + u * 1.5 { label }
        else if x < cx - u * 0.55 { WHITE } else { [0.84, 0.85, 0.87] }
    });
    // name block
    let mut band = Field::new(w, h);
    band.stroke(&[[fw * 0.12, fh * 0.845], [fw * 0.88, fh * 0.845]], Nib::Flat(fw * 0.02, fh * 0.095, 0.0), 2.0);
    c.fill(&band, 0.0, |_, _| paper);
    small_caps(&mut c, text, [fw * 0.12, fw * 0.88], [fh * 0.765, fh * 0.925], 0.13, BLACK, rng);
    // paste wrinkles
    let mut folds = Field::new(w, h);
    for _ in 0..5 {
        let (x, y) = (rng.range(0.1, 0.8) * fw, rng.range(0.05, 0.95) * fh);
        folds.stroke(&[[x, y], [x + rng.range(0.05, 0.2) * fw, y + rng.range(-0.05, 0.05) * fh]], Nib::Round(0.6), 2.0);
    }
    for i in 0..folds.d.len() {
        let a = (0.5 - folds.d[i]).clamp(0.0, 1.0) * (0.5 - sheet.d[i]).clamp(0.0, 1.0);
        c.put(i, WHITE, a * 0.5);
    }
    c
}

fn sticker(text: &str, colour: Rgb, w: usize, h: usize, variant: u32, rng: &mut Rng) -> Canvas {
    let (fw, fh) = (w as f32, h as f32);
    let mut c = Canvas::new(w, h);
    let r = fw.min(fh) * 0.1;
    let mut body = Field::new(w, h);
    body.stroke(&[[r + 2.0, fh / 2.0], [fw - r - 2.0, fh / 2.0]], Nib::Flat(0.5, (fh / 2.0 - r - 2.0).max(1.0), 0.0), r + 2.0);
    c.fill(&body, r, |_, _| WHITE);
    c.fill(&body, r * 0.6, |_, _| colour);
    small_caps(&mut c, "HELLO", [fw * 0.2, fw * 0.8], [fh * 0.1, fh * 0.25], 0.12, WHITE, rng);
    let mut panel = Field::new(w, h);
    panel.stroke(&[[fw * 0.1, fh * 0.59], [fw * 0.9, fh * 0.59]], Nib::Flat(0.5, fh * 0.28, 0.0), 2.0);
    c.fill(&panel, 0.0, |_, _| WHITE);
    let (pw, ph) = ((fw * 0.76) as usize, (fh * 0.5) as usize);
    let ink = tag(text, BLACK, pw, ph, variant, rng);
    let (ox, oy) = ((w - pw) / 2, (fh * 0.34) as usize);
    for y in 0..ph {
        for x in 0..pw {
            let p = ink.px[y * pw + x];
            if x + ox < w && y + oy < h { c.put((y + oy) * w + x + ox, [p[0], p[1], p[2]], p[3]); }
        }
    }
    c
}

/// Paint one work. `size` is metres on the wall.
pub fn render(text: &str, colour: Rgb, kind: GraffitiKind, size: P, variant: u32) -> Bitmap {
    let text: String = text.chars().filter(|c| glyph(*c).is_some()).take(8).collect();
    let text = if text.is_empty() { "X" } else { &text };
    let per_metre = match kind {
        GraffitiKind::Piece => 80.0,
        GraffitiKind::ThrowUp => 110.0,
        GraffitiKind::Tag => 170.0,
        GraffitiKind::Poster => 160.0,
        GraffitiKind::Sticker => 400.0,
    };
    let w = ((size[0] * per_metre).round() as usize).max(24);
    let h = ((size[1] * per_metre).round() as usize).max(24);
    let mut seed = 0xcbf2_9ce4_8422_2325u64 ^ variant as u64 ^ ((kind as u64) << 8);
    for b in text.bytes() { seed = (seed ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3); }
    let mut rng = Rng(seed | 1);
    for _ in 0..8 { rng.next_u32(); }
    match kind {
        GraffitiKind::Tag => tag(text, colour, w, h, variant, &mut rng),
        GraffitiKind::ThrowUp => throw_up(text, colour, w, h, variant, &mut rng),
        GraffitiKind::Piece => piece(text, colour, w, h, variant, &mut rng),
        GraffitiKind::Poster => poster(text, colour, w, h, variant, &mut rng),
        GraffitiKind::Sticker => sticker(text, colour, w, h, variant, &mut rng),
    }.finish()
}

// ------------------------------------------------------------------- bevy

/// Full image followed by every half-size step down to 1x1, so work seen
/// from across the city stays clean instead of shimmering.
fn with_mips(b: Bitmap) -> (Vec<u8>, u32) {
    let (mut w, mut h) = (b.w, b.h);
    let mut out = b.rgba.clone();
    let mut prev = b.rgba;
    let mut levels = 1;
    while w > 1 || h > 1 {
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let mut next = Vec::with_capacity(nw * nh * 4);
        for y in 0..nh {
            for x in 0..nw {
                let (mut rgb, mut alpha) = ([0u32; 3], 0u32);
                for (sx, sy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let i = ((y * 2 + sy).min(h - 1) * w + (x * 2 + sx).min(w - 1)) * 4;
                    let a = prev[i + 3] as u32;
                    for k in 0..3 { rgb[k] += prev[i + k] as u32 * a; }
                    alpha += a;
                }
                for v in rgb { next.push((v / alpha.max(1)) as u8); }
                next.push((alpha / 4) as u8);
            }
        }
        out.extend_from_slice(&next);
        prev = next;
        (w, h) = (nw, nh);
        levels += 1;
    }
    (out, levels)
}

type ArtKey = (u8, GraffitiKind, i32, i32, u32, String);

struct Job {
    key: ArtKey,
    text: String,
    colour: Rgb,
}

struct Finished {
    key: ArtKey,
    size: (u32, u32),
    data: Vec<u8>,
    levels: u32,
}

/// One material per writer / kind / size / version, shared by every work
/// that looks the same. A big piece takes tens of milliseconds to draw, so
/// that happens on its own thread and never stalls the game: the material
/// starts out invisible and gets its picture a moment later.
#[derive(Resource)]
pub struct ArtCache {
    ready: HashMap<ArtKey, Handle<StandardMaterial>>,
    jobs: Sender<Job>,
    finished: Mutex<Receiver<Finished>>,
    /// browsers give us no second thread, so the game draws these itself
    #[cfg(target_arch = "wasm32")]
    todo: Mutex<(Receiver<Job>, Sender<Finished>)>,
}

impl Default for ArtCache {
    fn default() -> Self {
        let (jobs, todo) = channel::<Job>();
        let (done, finished) = channel();
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::spawn(move || {
            // ends by itself when the game closes and drops the sender
            for job in todo {
                if done.send(draw(job)).is_err() {
                    break;
                }
            }
        });
        Self {
            ready: HashMap::new(),
            jobs,
            finished: Mutex::new(finished),
            #[cfg(target_arch = "wasm32")]
            todo: Mutex::new((todo, done)),
        }
    }
}

fn draw(job: Job) -> Finished {
    let (_, kind, w, h, variant, _) = job.key.clone();
    let art = render(&job.text, job.colour, kind, [w as f32 / 10.0, h as f32 / 10.0], variant);
    let size = (art.w as u32, art.h as u32);
    let (data, levels) = with_mips(art);
    Finished { key: job.key, size, data, levels }
}

impl ArtCache {
    /// Material for this writer's work. Sizes are rounded to 10 cm so
    /// near-identical walls share artwork.
    #[allow(clippy::too_many_arguments)]
    pub fn material(
        &mut self,
        materials: &mut Assets<StandardMaterial>,
        owner: u8,
        text: &str,
        colour: Color,
        kind: GraffitiKind,
        size: Vec2,
        variant: u32,
    ) -> Handle<StandardMaterial> {
        let key = (owner, kind, (size.x * 10.0).round() as i32, (size.y * 10.0).round() as i32, variant % VARIANTS, text.to_string());
        let jobs = &self.jobs;
        self.ready
            .entry(key.clone())
            .or_insert_with(|| {
                let c = colour.to_srgba();
                let _ = jobs.send(Job { key, text: text.to_string(), colour: [c.red, c.green, c.blue] });
                materials.add(StandardMaterial {
                    base_color: Color::srgba(1.0, 1.0, 1.0, 0.0),
                    perceptual_roughness: 0.85,
                    alpha_mode: AlphaMode::AlphaToCoverage,
                    ..default()
                })
            })
            .clone()
    }
}

/// Hands finished artwork over to the materials waiting for it.
pub fn deliver_art(
    cache: Res<ArtCache>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // one a frame in the browser
    #[cfg(target_arch = "wasm32")]
    if let Ok(todo) = cache.todo.lock() {
        if let Ok(job) = todo.0.try_recv() {
            let _ = todo.1.send(draw(job));
        }
    }
    let Ok(finished) = cache.finished.lock() else { return };
    for art in finished.try_iter() {
        let Some(handle) = cache.ready.get(&art.key) else { continue };
        let Some(material) = materials.get_mut(handle) else { continue };
        let extent = Extent3d { width: art.size.0, height: art.size.1, depth_or_array_layers: 1 };
        let base = (art.size.0 * art.size.1 * 4) as usize;
        let mut image = Image::new(extent, TextureDimension::D2, art.data[..base].to_vec(),
            TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
        image.data = Some(art.data);
        image.texture_descriptor.mip_level_count = art.levels;
        material.base_color_texture = Some(images.add(image));
        material.base_color = Color::WHITE;
    }
}
