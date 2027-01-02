//! The outlines as steps of the part: a drawing on the wall and a cut through it.
use crate::line::{Drawn, Q, inside};
use crate::plan::Wall;
use app_doc::Part;
use ecad_say::word;
use app_doc::steps::{Blend, Does, Drawing, Extrude, Num, Sketch as Draw, To};
use app_sketch::{ConKind, EntityId, PointId, Sketch, Span};

/// Straight lines with rounds at their corners. Corners with the same radius share one size.
pub fn drawn(l: &[Drawn]) -> Sketch {
    let mut s = Sketch::new();
    let mut pads: Vec<(Q, f64, PointId, EntityId)> = vec![];
    let mut rounds: Vec<(f64, Vec<PointId>)> = vec![];
    for o in l {
        let Ok(p) = o.at.iter().map(|q| s.add_point(kern_math::Point2::new(q[0], q[1]))).collect::<Result<Vec<_>, _>>() else { continue };
        let mut side: Vec<Option<EntityId>> = vec![None; p.len()];
        for i in 0..p.len() {
            let j = (i + 1) % p.len();
            if let Some((c, r, left)) = o.arc[i] {
                let known = pads.iter().find(|q| q.0 == c).map(|q| (q.1, q.2, q.3));
                let m = match known { Some(k) => k.1, None => match s.add_point(kern_math::Point2::new(c[0], c[1])) { Ok(m) => m, Err(_) => continue } };
                let Ok(id) = (if left { s.arc(m, p[i], p[j]) } else { s.arc(m, p[j], p[i]) }) else { continue };
                side[i] = Some(id);
                match known { Some(k) if (k.0 - r).abs() < 1e-6 => { let _ = s.add(ConKind::Equal(k.2, id)); } Some(_) => { let _ = s.add(ConKind::Rad(id).value(r)); } None => { let _ = s.add(ConKind::Rad(id).value(r)); pads.push((c, r, m, id)); } }
                continue;
            }
            let Ok(line) = s.line(p[i], p[j]) else { continue };
            side[i] = Some(line);
            let (a, b) = (o.at[i], o.at[j]);
            if a[1] == b[1] { let _ = s.add(ConKind::Level(Span::Line(line))); } else if a[0] == b[0] { let _ = s.add(ConKind::Upright(Span::Line(line))); }
        }
        // a side that touches a pad goes on touching it
        for i in 0..p.len() { let k = (i + p.len() - 1) % p.len(); if o.r[i] == 0.0 && (o.arc[i].is_some() || o.arc[k].is_some()) && let (Some(a), Some(b)) = (side[k], side[i]) { let _ = s.add(ConKind::Tangent(a, b)); } }
        for (p, r) in p.iter().zip(&o.r) { if *r <= 0.0 { continue; } match rounds.iter_mut().find(|q| (q.0 - r).abs() < 1e-3) { Some(q) => q.1.push(*p), None => rounds.push((*r, vec![*p])) } }
    }
    rounds.sort_by(|a, b| a.0.total_cmp(&b.0));
    // all at once, or one after the other where one of them has no room
    for (r, l) in rounds { let r = (r * 100.0).floor() / 100.0; if s.fillet(&l, r).is_err() { for p in l { if let Err(e) = s.fillet(&[p], r) && let Some(m) = e.most { let _ = s.fillet(&[p], m); } } } }
    s
}
/// Whether two outlines lie over each other.
fn over(a: &Drawn, b: &Drawn) -> bool {
    let turn = |a: Q, b: Q, c: Q| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let side = |l: &[Q], i: usize| (l[i], l[(i + 1) % l.len()]);
    a.at.iter().any(|q| inside(&b.at, *q)) || b.at.iter().any(|q| inside(&a.at, *q)) || (0..a.at.len()).any(|i| (0..b.at.len()).any(|j| { let ((p, q), (u, v)) = (side(&a.at, i), side(&b.at, j)); turn(p, q, u) * turn(p, q, v) <= 0.0 && turn(u, v, p) * turn(u, v, q) <= 0.0 }))
}
/// In one drawing none lies over another: a ring of outlines around the part would mean something else.
fn parted(l: &[Drawn]) -> Vec<Vec<Drawn>> {
    let mut out: Vec<Vec<Drawn>> = vec![];
    for o in l { match out.iter_mut().find(|g| g.iter().all(|q| !over(q, o))) { Some(g) => g.push(o.clone()), None => out.push(vec![o.clone()]) } }
    out
}
/// Adds the steps and gives their numbers.
pub fn put(part: &mut Part, walls: &[(Wall, Vec<Drawn>)]) -> Vec<u32> {
    let mut out = vec![];
    for (w, l) in walls.iter().flat_map(|(w, l)| parted(l).into_iter().map(move |l| (w, l))) {
        let of = part.add(Does::Sketch(Draw { on: w.on.clone(), draw: Drawing(drawn(&l)), ..Default::default() }));
        let cut = part.add(Does::Extrude(Extrude { of, result: Blend::Cut, to: if w.deep.is_none() { To::Through } else { To::Far }, h: Num::from(w.deep.map_or(10.0, |d| (d * 1e4).round() / 1e4)), ..Default::default() }));
        let (a, b) = (part.free_name(word!("Lighter, outline")), part.free_name(word!("Lighter, cut")));
        if let Some(s) = part.step_mut(of) { s.name = a; }
        if let Some(s) = part.step_mut(cut) { s.name = b; }
        out.extend([of, cut]);
    }
    out
}
