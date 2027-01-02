//! The sheet that a part is bent from, for its workshop drawing: a thin plate with exact borders, and where it is bent.
use app_engine::metal::{Bit, Blank, Metal, points, unfold};
use app_paper::{Bend, Body, Crease, Curve, Edge, Face, Sits};
use app_sketch::Piece;
use kern_math::{Vec2, Vec3};

/// Borders of the same kind that look the same way share a number, and a size takes the nearest of them. So it stays where it was when a notch
/// comes or goes somewhere else.
fn number(kind: u64, x: f64, y: f64) -> u64 { crate::paper::stable(&[kind, (x * 1e4).round() as i64 as u64, (y * 1e4).round() as i64 as u64]) }

/// The flat sheet of a body, if it is one. `metal` is what somebody said about it, without that its thickness is taken from its faces.
pub fn blank(of: &app_engine::Solid, id: u64, metal: Option<&Metal>) -> Option<app_paper::Blank> {
    let own = metal.cloned().or_else(|| Some(Metal { t: Metal::guess(&of.body)?, ..Metal::default() }))?;
    let b = unfold(&of.body, &own, None).ok().filter(|b| b.metal.t > 0.0 && !b.rings.is_empty())?;
    let bends: Vec<Crease> = b.bends.iter().filter(|q| !q.at.is_empty()).map(|q| Crease { at: q.at.clone(), up: q.up, angle: q.th.abs().to_degrees(), r: q.r }).collect();
    let forms: Vec<app_paper::Pressed> = b.forms.iter().map(|q| app_paper::Pressed { name: q.press.name().into(), ring: points(&q.ring, 0.02), up: q.up }).collect();
    if metal.is_none() && bends.is_empty() && forms.is_empty() { return None; }
    Some(app_paper::Blank { body: plate(&b, crate::paper::stable(&[id, 0xF1A7])), bends, forms, guess: metal.is_none() })
}

/// The sheet as a body that lies on its lower side.
fn plate(b: &Blank, id: u64) -> Body {
    let t = b.metal.t;
    let tol = (b.size.x.max(b.size.y) * 1e-4).clamp(1e-3, 0.02);
    let up = |p: Vec2, z: f64| Vec3::new(p.x, p.y, z);
    let mut out = Body { id, part: id, ..Body::default() };
    out.faces = vec![Face { id: 1, sits: Sits::Plane { o: Vec3::new(0.0, 0.0, t), n: Vec3::Z }, thread: None }, Face { id: 2, sits: Sits::Plane { o: Vec3::ZERO, n: -Vec3::Z }, thread: None }];
    let rings: Vec<Vec<Vec2>> = b.rings.iter().map(|r| points(r, tol)).collect();
    for q in app_stage::fill::triangles(&rings[0], &rings[1..]) {
        for (face, z, n) in [(0, t, Vec3::Z), (1, 0.0, -Vec3::Z)] {
            let from = out.at.len() as u32;
            out.at.extend(q.map(|p| up(p, z)));
            out.out.extend([n; 3]);
            out.face.extend([face; 3]);
            out.tri.push(if face == 0 { [from, from + 1, from + 2] } else { [from, from + 2, from + 1] });
        }
    }
    for ring in &b.rings {
        let sides: Vec<Side> = ring.iter().map(|q| Side::new(q, tol)).filter(|s| s.at.len() > 1).collect();
        let first = out.faces.len();
        for s in &sides {
            let f = out.faces.len();
            out.faces.push(Face { id: s.id, sits: s.sits, thread: None });
            for i in 1..s.at.len() {
                let from = out.at.len() as u32;
                for (k, z) in [(i - 1, 0.0), (i, 0.0), (i, t), (i - 1, t)] { out.at.push(up(s.at[k], z)); out.out.push(up(s.way[k], 0.0)); out.face.push(f as u32); }
                out.tri.extend([[from, from + 1, from + 2], [from, from + 2, from + 3]]);
            }
            for (face, z) in [(0, t), (1, 0.0)] {
                let curve = match s.sits { Sits::Cylinder { o, axis, r } => Curve::Circle { o: Vec3::new(o.x, o.y, z), axis, r }, Sits::Plane { .. } => Curve::Line, _ => Curve::Other };
                out.edges.push(Edge { id: crate::paper::stable(&[s.id, face as u64]), pts: s.at.iter().map(|p| up(*p, z)).collect(), curve, faces: [face, f], bend: Bend::Sharp });
            }
        }
        for (i, s) in sides.iter().enumerate() {
            let next = (i + 1) % sides.len();
            let n = &sides[next];
            let bend = if sides.len() == 1 { Bend::Seam } else if s.way[s.way.len() - 1].dot(n.way[0]) > 0.9998 { Bend::Smooth } else { Bend::Sharp };
            let p = n.at[0];
            out.edges.push(Edge { id: crate::paper::stable(&[s.id, n.id, 3]), pts: vec![up(p, 0.0), up(p, t)], curve: Curve::Line, faces: [first + i, first + next], bend });
        }
    }
    out
}

/// A piece of the border: its places, what leads out of the sheet at each, and what it lies on.
struct Side { at: Vec<Vec2>, way: Vec<Vec2>, sits: Sits, id: u64 }
impl Side {
    fn new(q: &Bit, tol: f64) -> Self {
        let at = q.points(tol);
        // the sheet lies to the left of its border
        let out = |d: Vec2| Vec2::new(d.y, -d.x).normalized().unwrap_or(Vec2::ZERO);
        match q {
            Bit::One(Piece::Line { a, b }) => { let w = out(*b - *a); Self { way: vec![w; at.len()], sits: Sits::Plane { o: Vec3::new(a.x, a.y, 0.0), n: Vec3::new(w.x, w.y, 0.0) }, id: number(4, w.x, w.y), at } }
            Bit::One(Piece::Arc { c, r, left, .. }) => {
                let k = if *left { 1.0 } else { -1.0 };
                Self { way: at.iter().map(|p| (*p - *c).normalized().unwrap_or(Vec2::ZERO) * k).collect(), sits: Sits::Cylinder { o: Vec3::new(c.x, c.y, 0.0), axis: Vec3::Z, r: *r }, id: number(5, *r, k), at }
            }
            _ => {
                let n = at.len();
                let way = (0..n).map(|i| out(at[(i + 1).min(n - 1)] - at[i.saturating_sub(1)])).collect();
                Self { way, sits: Sits::Other, id: number(6, 0.0, 0.0), at }
            }
        }
    }
}
