//! What a view can show: the bare board, the parts of a side, the board from its edge, or one layer.

use ecad_say::word;
use crate::facts::{mm, of};
use crate::parts::Side;
use crate::plate::{self, Facts, View};
use crate::sheet::{Area, HAIR, LETTER, P2, Sheet, THICK, THIN};
use ecad_board::{Board, Layer};
use ecad_geom::{Rect, Vec2, pt};
use ecad_scene::{Bar, Stand, Surface};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shows {
    Board,
    Parts(Layer),
    /// From its lower edge, or from the right one.
    Edge { is_right: bool },
    Layer(Layer),
}

impl Shows {
    pub fn parse(board: &Board, name: &str) -> Option<Shows> {
        Some(match name {
            "board" => Shows::Board,
            "front" => Shows::Parts(Layer::F_CU),
            "back" => Shows::Parts(Layer::B_CU),
            "side" => Shows::Edge { is_right: false },
            "right side" => Shows::Edge { is_right: true },
            other => {
                let named = |d: &&ecad_board::LayerDef| d.user_name.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(other)) || d.layer.name().eq_ignore_ascii_case(other);
                Shows::Layer(board.layers.iter().find(named)?.layer)
            }
        })
    }

    pub fn title(self, board: &Board) -> String {
        match self {
            Shows::Board => word!("Board, seen from the front").to_owned(),
            Shows::Parts(Layer::B_CU) => word!("Parts on the back, seen from the back").to_owned(),
            Shows::Parts(_) => word!("Parts on the front").to_owned(),
            Shows::Edge { is_right: false } => word!("Seen from its lower edge").to_owned(),
            Shows::Edge { is_right: true } => word!("Seen from its right edge").to_owned(),
            Shows::Layer(l) => {
                let def = board.layers.iter().find(|d| d.layer == l);
                let name = def.and_then(|d| d.user_name.clone()).unwrap_or_else(|| l.name());
                format!("{name}, seen from the front")
            }
        }
    }

    /// Whether places of the board can be found on it.
    pub fn is_flat(self) -> bool {
        !matches!(self, Shows::Edge { .. })
    }

    /// The room it takes on the board. From the edge, up is where the front is.
    pub fn extent(self, facts: &Facts) -> Rect {
        match self {
            Shows::Board | Shows::Layer(_) => facts.bounds,
            Shows::Parts(side) => Side::new(facts, side).bounds,
            Shows::Edge { is_right } => {
                let r = Side::new(facts, Layer::F_CU).bounds.union(Side::new(facts, Layer::B_CU).bounds);
                let [up, down] = tallest(facts);
                let up = -((up * 1e6) as i32);
                let down = facts.board.thickness + (down * 1e6) as i32;
                if is_right { Rect { min: pt(-r.max.y, up), max: pt(-r.min.y, down) } } else { Rect { min: pt(r.min.x, up), max: pt(r.max.x, down) } }
            }
        }
    }

    /// Draws it, the board first. Gives what has to be said about it.
    pub fn draw(self, s: &mut Sheet, facts: &Facts, v: &View) -> Vec<String> {
        match self {
            Shows::Board => plate::outline(s, facts, v),
            Shows::Parts(side) => return Side::new(facts, side).draw(s, facts, v),
            Shows::Edge { is_right } => return from_edge(s, facts, v, is_right),
            Shows::Layer(l) => {
                layer(s, facts, v, l);
                for line in &facts.edge {
                    s.canvas.line(&v.all(line), THICK);
                }
            }
        }
        Vec::new()
    }
}

/// How far parts stand up from the front, and from the back.
fn tallest(facts: &Facts) -> [f64; 2] {
    let mut out = [0.0f64; 2];
    for (f, h) in facts.board.footprints.iter().zip(facts.heights()) {
        let side = usize::from(f.side == Layer::B_CU);
        out[side] = out[side].max(h.mm);
    }
    out
}

/// The board from its edge, with how tall it is. Parts behind others are seen only where they stand out.
fn from_edge(s: &mut Sheet, facts: &Facts, v: &View, is_right: bool) -> Vec<String> {
    let thick = facts.board.thickness;
    let along = |r: Rect| if is_right { [-r.max.y, -r.min.y] } else { [r.min.x, r.max.x] };
    // Boxes from the nearest to the furthest.
    let mut boxes: Vec<(i32, Area)> = Vec::new();
    let mut guessed = Vec::new();
    for side in [Layer::F_CU, Layer::B_CU] {
        for (i, body) in Side::new(facts, side).bodies() {
            let h = facts.heights()[i];
            if h.mm <= 0.0 {
                continue;
            }
            if h.is_guess {
                guessed.push(facts.board.footprints[i].reference());
            }
            let [a, b] = along(body);
            let up = f64::from(thick) + h.mm * 1e6;
            let (top, bottom) = if side == Layer::F_CU { (-h.mm * 1e6, 0.0) } else { (f64::from(thick), up) };
            let corner = |x: i32, y: f64| v.at(Vec2::new(f64::from(x), y));
            let (p, q) = (corner(a, top), corner(b, bottom));
            boxes.push((if is_right { -body.max.x } else { -body.max.y }, Area { min: p, max: q }));
        }
    }
    boxes.sort_by_key(|b| b.0);
    for (i, (_, b)) in boxes.iter().enumerate() {
        let near: Vec<Area> = boxes[..i].iter().map(|b| b.1).collect();
        let [a, c] = [b.min, b.max];
        for (p, q) in [(a, [a[0], c[1]]), (a, [c[0], a[1]]), ([c[0], a[1]], c), ([a[0], c[1]], c)] {
            for (p, q) in seen(p, q, &near) {
                s.canvas.line(&[p, q], THIN);
            }
        }
    }
    let [a, b] = along(facts.bounds);
    let (p, q) = (v.at(Vec2::new(f64::from(a), 0.0)), v.at(Vec2::new(f64::from(b), f64::from(thick))));
    s.canvas.ring(&[p, [q[0], p[1]], q, [p[0], q[1]]], THICK);
    let [up, down] = tallest(facts);
    let mut says = vec![format!("{} mm from the lowest to the highest place, the board is {} mm of it.", mm(up + down + of(thick)), mm(of(thick)))];
    let ends = [(up > 0.0, "front", up), (down > 0.0, "back", down)];
    let parts: Vec<String> = ends.iter().filter(|e| e.0).map(|(_, side, h)| format!("{} mm over the {side}", mm(*h))).collect();
    if !parts.is_empty() {
        says.push(format!("Parts stand up to {}.", parts.join(" and ")));
    }
    if !guessed.is_empty() {
        says.push(format!("Nothing says how tall these are, so it is a guess: {}", crate::parts::some(&guessed)));
    }
    says
}

/// What of an upright or level line isn't hidden by these boxes.
fn seen(a: P2, b: P2, near: &[Area]) -> Vec<(P2, P2)> {
    let i = usize::from(a[0] == b[0]);
    let j = 1 - i;
    let mut open = vec![(a[i], b[i])];
    for n in near {
        if a[j] <= n.min[j] || a[j] >= n.max[j] {
            continue;
        }
        open = open.into_iter().flat_map(|(p, q)| [(p, q.min(n.min[i])), (p.max(n.max[i]), q)]).filter(|(p, q)| p < q).collect();
    }
    let at = |t: f64| if i == 0 { [t, a[1]] } else { [a[0], t] };
    open.into_iter().map(|(p, q)| (at(p), at(q))).collect()
}

/// Everything on one layer, in grey.
fn layer(s: &mut Sheet, facts: &Facts, v: &View, l: Layer) {
    let Some(sheet) = facts.scene().sheet(Surface::Layer(l)) else { return };
    s.canvas.pale(true);
    let nm = |p: [i32; 2]| v.at(Vec2::new(f64::from(p[0]), f64::from(p[1])));
    for b in &sheet.bars {
        if b.radius >= b.across && b.along[0].hypot(b.along[1]) > b.across {
            // A track: a line with round ends.
            let long = b.along[0].hypot(b.along[1]);
            let k = f64::from((long - b.across) / long);
            let d = [f64::from(b.along[0]) * k, f64::from(b.along[1]) * k];
            let c = Vec2::new(f64::from(b.center[0]), f64::from(b.center[1]));
            let ends = [c - Vec2::new(d[0], d[1]), c + Vec2::new(d[0], d[1])].map(|p| v.at(p));
            s.canvas.line(&ends, f64::from(b.across) * 2.0 * v.scale / 1e6);
        } else {
            let ring: Vec<P2> = corners(b).into_iter().map(|p| v.at(p)).collect();
            s.canvas.area(&ring);
        }
    }
    let (triangles, _) = sheet.indices.as_chunks::<3>();
    for t in triangles {
        s.canvas.area(&t.map(|i| nm(sheet.vertices[i as usize].at)));
    }
    s.canvas.pale(false);
}

/// A box with round corners as points.
fn corners(b: &Bar) -> Vec<Vec2> {
    let c = Vec2::new(f64::from(b.center[0]), f64::from(b.center[1]));
    let long = f64::from(b.along[0].hypot(b.along[1]));
    let (across, r) = (f64::from(b.across), f64::from(b.radius));
    let x = if long > 0.0 { Vec2::new(f64::from(b.along[0]) / long, f64::from(b.along[1]) / long) } else { Vec2::new(1.0, 0.0) };
    let y = Vec2::new(-x.y, x.x);
    let mut out = Vec::new();
    for (i, (sx, sy)) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)].into_iter().enumerate() {
        let steps = if r > 0.0 { 5 } else { 0 };
        for k in 0..=steps {
            let t = (i as f64 + if steps == 0 { 0.0 } else { f64::from(k) / f64::from(steps) }) * std::f64::consts::FRAC_PI_2;
            let (sin, cos) = t.sin_cos();
            out.push(c + x.scaled(sx * (long - r) + r * cos) + y.scaled(sy * (across - r) + r * sin));
        }
    }
    if r == 0.0 {
        out = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)].map(|(sx, sy)| c + x.scaled(sx * long) + y.scaled(sy * across)).to_vec();
    }
    out
}

/// A window on a part of a view, with a name.
pub fn frame(s: &mut Sheet, window: Area) {
    let [a, b] = [window.min, window.max];
    s.canvas.ring(&[a, [b[0], a[1]], b, [a[0], b[1]]], THIN);
}

/// Marks on a view what another one shows larger.
pub fn mark(s: &mut Sheet, v: &View, area: [f64; 4], name: &str) {
    let [a, b] = [[area[0], area[1]], [area[2], area[3]]].map(|p| v.at(Vec2::new(p[0], p[1]).scaled(1e6)));
    let (min, max) = ([a[0].min(b[0]), a[1].min(b[1])], [a[0].max(b[0]), a[1].max(b[1])]);
    s.canvas.ring(&[min, [max[0], min[1]], max, [min[0], max[1]]], HAIR);
    s.canvas.text(name, [max[0] + 1.0, min[1] - LETTER * 0.6], Stand::left(LETTER).bold());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_what_is_behind() {
        let near = [Area { min: [2.0, 0.0], max: [4.0, 10.0] }];
        assert_eq!(seen([0.0, 5.0], [10.0, 5.0], &near), [([0.0, 5.0], [2.0, 5.0]), ([4.0, 5.0], [10.0, 5.0])]);
        assert_eq!(seen([3.0, 5.0], [3.0, 12.0], &near), [([3.0, 10.0], [3.0, 12.0])]);
        assert_eq!(seen([5.0, 5.0], [5.0, 12.0], &near), [([5.0, 5.0], [5.0, 12.0])]);
    }
}
