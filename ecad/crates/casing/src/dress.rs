//! What a board adds to the model of a part: solder at its contacts, and what the maker prints on it. Both are found
//! on the model itself, so it works for any.

use crate::mesh::{Mesh, P2, P3};
use crate::{LASER, SOLDER, WHITE, print};
use ecad_solid::{Piece, Solid};

/// Contacts end at the height of the board, and a few stand a little above it.
const LOW: f32 = 0.06;

/// `pads`: the middles and halves of those that lie on the board, `holes`: the same of those with a hole through a board
/// of this `thickness`.
pub fn dress(model: &Solid, pads: &[[P2; 2]], holes: &[[P2; 2]], thickness: f32, marking: &[&str]) -> Solid {
    let mut m = Mesh::default();
    let metal: Vec<[P3; 3]> = model.pieces.iter().filter(|p| p.material.metal).flat_map(triangles).collect();
    for &pad in pads {
        if let Some((contact, high)) = contact(&metal, pad) {
            let [at, half] = contact;
            let [p, h] = pad;
            // Around a contact there is always a little of it.
            let low = [0, 1].map(|i| (p[i] - h[i] + 0.01).min(at[i] - half[i] - 0.01));
            let top = [0, 1].map(|i| (p[i] + h[i] - 0.01).max(at[i] + half[i] + 0.01));
            let outer = [[0, 1].map(|i| (low[i] + top[i]) / 2.0), [0, 1].map(|i| (top[i] - low[i]) / 2.0)];
            m.fillet(outer, contact, high, SOLDER);
        }
    }
    for &[p, h] in holes {
        // From above, and from below, where the pin comes out.
        for (from, to, is_below) in [(-0.3, -0.05, false), (-thickness - 0.35, -thickness - 0.15, true)] {
            let Some((a, b)) = room(&metal, [p[0] - h[0], p[1] - h[1], from], [p[0] + h[0], p[1] + h[1], to]) else {
                continue;
            };
            let half = [(b[0] - a[0]) / 2.0, (b[1] - a[1]) / 2.0];
            let at = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
            if half[0].min(half[1]) < 0.05 || (0..2).any(|i| half[i] > h[i] - 0.05) {
                continue;
            }
            let climbs = (0.9 * (h[0] - half[0]).min(h[1] - half[1]) + 0.1).min(0.7);
            let mut own = Mesh::default();
            own.fillet([p, h.map(|h| h - 0.02)], [at, half], climbs, SOLDER);
            m.add(own, |[x, y, z]| [x, y, if is_below { -thickness - z } else { z }]);
        }
    }
    if let Some((low, high, z, is_glossy)) = top(model) {
        let (at, half) = ([0, 1].map(|i| (low[i] + high[i]) / 2.0), [0, 1].map(|i| (high[i] - low[i]) / 2.0));
        // Beside the dot of the first pin, and not up to the edges.
        let room = if is_glossy { [0.86 * half[0], 0.68 * half[1]] } else { [0.78 * half[0], 0.58 * half[1]] };
        let ink = if is_glossy { WHITE } else { LASER };
        print(&mut m, marking, [at[0] - room[0], at[1] - room[1]], [at[0] + room[0], at[1] + room[1]], z, ink);
    }
    m.done()
}

fn triangles(p: &Piece) -> impl Iterator<Item = [P3; 3]> {
    p.triangles.iter().map(|t| t.map(|i| p.points[i as usize]))
}

fn normal([a, b, c]: [P3; 3]) -> P3 {
    let (u, v) = ([0, 1, 2].map(|i| b[i] - a[i]), [0, 1, 2].map(|i| c[i] - a[i]));
    let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    let l = n.iter().map(|c| c * c).sum::<f32>().sqrt().max(1e-12);
    n.map(|c| c / l)
}

/// The part of a triangle inside of a box.
fn cut(t: &[P3; 3], low: P3, high: P3) -> Vec<P3> {
    let mut points = t.to_vec();
    for axis in 0..3 {
        for (limit, sign) in [(low[axis], 1.0), (high[axis], -1.0)] {
            let inside = |p: &P3| sign * (p[axis] - limit);
            let mut next = Vec::with_capacity(points.len() + 1);
            for (i, p) in points.iter().enumerate() {
                let q = &points[(i + 1) % points.len()];
                let (a, b) = (inside(p), inside(q));
                if a >= 0.0 {
                    next.push(*p);
                }
                if (a >= 0.0) != (b >= 0.0) {
                    let k = a / (a - b);
                    next.push([0, 1, 2].map(|i| p[i] + k * (q[i] - p[i])));
                }
            }
            points = next;
        }
    }
    points
}

/// The box around what lies in a box.
fn room(metal: &[[P3; 3]], low: P3, high: P3) -> Option<(P3, P3)> {
    let near = |t: &&[P3; 3]| {
        (0..3).all(|i| t.iter().any(|p| p[i] >= low[i]) && t.iter().any(|p| p[i] <= high[i]))
    };
    metal.iter().filter(near).flat_map(|t| cut(t, low, high)).fold(None, |r: Option<(P3, P3)>, p| {
        let (a, b) = r.unwrap_or((p, p));
        Some(([0, 1, 2].map(|i| a[i].min(p[i])), [0, 1, 2].map(|i| b[i].max(p[i]))))
    })
}

/// Where metal stands on this pad, by its middle and half, and how high solder climbs there.
fn contact(metal: &[[P3; 3]], [p, h]: [P2; 2]) -> Option<([P2; 2], f32)> {
    let box_of = |low: P2, high: P2, a: f32, b: f32| ([low[0], low[1], a], [high[0], high[1], b]);
    let (low, high) = ([p[0] - h[0], p[1] - h[1]], [p[0] + h[0], p[1] + h[1]]);
    let (a, b) = box_of(low, high, -0.05, LOW);
    let (a, b) = room(metal, a, b)?;
    let half = [(b[0] - a[0]) / 2.0, (b[1] - a[1]) / 2.0];
    if half[0].min(half[1]) < 0.02 {
        return None;
    }
    let at = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    // How high the metal is right at each of its sides. A lead goes up behind its foot, and the end of a chip is low on
    // its inner side: neither counts.
    let mut tall = [0.0f32; 4];
    for (k, tall) in tall.iter_mut().enumerate() {
        let (axis, sign) = (k / 2, if k % 2 == 0 { -1.0 } else { 1.0 });
        let (mut l, mut u) = (at, at);
        for i in 0..2 {
            let (from, to) = if i == axis { (0.96, 1.04) } else { (-0.3, 0.3) };
            let ends = [at[i] + sign * from * half[i], at[i] + sign * to * half[i]];
            (l[i], u[i]) = (ends[0].min(ends[1]), ends[0].max(ends[1]));
        }
        let (l, u) = box_of(l, u, -0.05, 3.0);
        *tall = room(metal, l, u).map_or(0.0, |(_, b)| b[2]);
    }
    tall.sort_by(f32::total_cmp);
    let high_up = (0.7 * tall[1]).min(0.10 + 0.28 * tall[1]).min(0.4);
    if high_up < 0.02 {
        return None;
    }
    // Round lower edges do not count: the solder reaches the side above them.
    let around = [0, 1].map(|i| 0.10f32.min(0.2 * half[i]) + 0.01);
    let (l, u) = box_of(
        [a[0] - around[0], a[1] - around[1]],
        [b[0] + around[0], b[1] + around[1]],
        -0.05,
        high_up,
    );
    let (a, b) = room(metal, l, u)?;
    Some(([[(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0], [(b[0] - a[0]) / 2.0, (b[1] - a[1]) / 2.0]], high_up))
}

/// The flat top of a body on which something can be printed: its corners, its height and whether it is glass.
fn top(model: &Solid) -> Option<(P2, P2, f32, bool)> {
    let highest = model.pieces.iter().flat_map(|p| &p.points).map(|p| p[2]).fold(f32::MIN, f32::max);
    let mut found: Option<(P2, P2, bool)> = None;
    let mut area = 0.0;
    for piece in model.pieces.iter().filter(|p| !p.material.metal && p.material.opacity == 1.0) {
        // On light plastic and on bare ceramic nothing is printed.
        if piece.material.color.iter().sum::<f32>() > 0.9 {
            continue;
        }
        for t in triangles(piece) {
            if normal(t)[2] < 0.99 || t.iter().any(|p| p[2] < highest - 0.02) {
                continue;
            }
            let (low, high, _) = found.get_or_insert(([f32::MAX; 2], [f32::MIN; 2], piece.material.roughness < 0.3));
            for p in t {
                (*low, *high) = ([0, 1].map(|i| low[i].min(p[i])), [0, 1].map(|i| high[i].max(p[i])));
            }
            let [a, b, c] = t;
            area += ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() / 2.0;
        }
    }
    let (low, high, is_glossy) = found?;
    // Not on something with holes or with many small tops, such as a connector.
    (area > 0.8 * (high[0] - low[0]) * (high[1] - low[1])).then_some((low, high, highest, is_glossy))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_solid::Material;

    /// A box of one material, each side with corners of its own.
    fn block(low: P3, high: P3, metal: bool) -> Piece {
        let mut material = Material::of(if metal { [0.8; 3] } else { [0.03; 3] }, 1.0);
        material.metal = metal;
        let mut out = Piece { material, ..Piece::default() };
        for axis in 0..3 {
            for (side, far) in [(-1.0, low[axis]), (1.0, high[axis])] {
                let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
                let first = out.points.len() as u32;
                for (a, b) in [(low[u], low[v]), (high[u], low[v]), (high[u], high[v]), (low[u], high[v])] {
                    let (mut p, mut n) = ([0.0; 3], [0.0; 3]);
                    (p[axis], p[u], p[v], n[axis]) = (far, a, b, side);
                    out.points.push(p);
                    out.normals.push(n);
                }
                let order = if side > 0.0 { [[0, 1, 2], [0, 2, 3]] } else { [[0, 2, 1], [0, 3, 2]] };
                out.triangles.extend(order.map(|t| t.map(|i| i + first)));
            }
        }
        out
    }

    #[test]
    fn solder_and_print_are_added() {
        let contact = block([-2.0, -0.3, 0.0], [-1.2, 0.3, 0.5], true);
        let body = block([-1.5, -1.5, 0.1], [1.5, 1.5, 1.0], false);
        let model = Solid { pieces: vec![contact, body], ..Solid::default() };
        let pad = [[-1.8, 0.0], [0.6, 0.5]];
        let added = dress(&model, &[pad], &[], 1.6, &[]);
        let [low, high] = added.bounds().unwrap();
        // On its pad, and it climbs, but not over the contact.
        assert!(low[0] > -2.45 && high[0] < -1.1 && low[2] > -0.01 && high[2] > 0.1 && high[2] <= 0.51, "{low:?} {high:?}");
        // A pad without a contact gets none.
        assert_eq!(dress(&model, &[[[5.0, 0.0], [0.5, 0.5]]], &[], 1.6, &[]).triangle_count(), 0);
        let print = dress(&model, &[], &[], 1.6, &["ABC"]);
        let [low, high] = print.bounds().unwrap();
        assert!(low[2] >= 1.0 && high[2] < 1.1 && low[0] > -1.5 && high[0] < 1.5, "{low:?} {high:?}");
    }
}
