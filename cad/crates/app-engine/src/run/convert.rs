//! A solid becomes a sheet. One of its faces stays, others hang on it by the edges that were chosen as bends, and every other edge between two
//! kept faces is torn open. Each face becomes a plate, each bend a piece of a tube, just as the other tools of a sheet build them.
use super::metal::{Go, Prism, poly, ribbon};
use super::*;
use crate::metal::{Bit, Metal, area, edge_lines, points};
use crate::place::flat;
use app_doc::metal::{Convert, Corner, Relief};
use app_doc::steps::Pick;
use kern_math::Vec2;
use std::f64::consts::FRAC_PI_2;

/// A bend between two kept faces: one edge, or a round face that is there already.
#[derive(Clone, Copy, Debug)]
struct Joint3 {
    /// The faces beside it, by their place in the list of plates.
    a: usize, b: usize,
    /// The edges it takes from each, and the round face if there is one.
    ea: usize, eb: usize, round: Option<usize>,
    th: f64,
    /// The corner goes out of the solid, and not into it.
    out: bool,
    /// The radius on the side of the solid's faces, and how far the bend reaches into both of them.
    rho: f64, back: f64,
}
/// A kept face: its place, its borders with the edge each piece comes from, and by how much each goes inwards.
struct Leaf { face: usize, frame: Frame, rings: Vec<Vec<(usize, Bit)>>, cuts: Vec<Shape> }

impl Run<'_> {
    pub(super) fn convert(&mut self, s: &Step, q: &Convert) -> Do<()> {
        let Some(base) = &q.face else { return no(say!("Click the face that stays where it is")) };
        let (b, f0) = self.face(base)?;
        let solid = self.bodies[b].body.clone();
        if solid.sheet { return no(say!("This is a surface without thickness. Give it one with Thicken, that makes a sheet at once")); }
        let all = lies(&solid)?;
        let Sits::Plane { .. } = all[f0].sits else { return no(say!("The face that stays has to be flat")) };
        let id = self.bodies[b].id;
        let mut m = self.rule(s.id, &q.rule, id)?;
        let edges = solid.edges()?;
        let normal = |f: usize| if let Sits::Plane { n, .. } = all[f].sits { Some(n) } else { None };
        // something that is a sheet already only has to be told its numbers
        if q.bends.is_empty() && let Some(t) = Metal::guess(&solid) && crate::metal::unfold(&solid, &Metal { t, ..Metal::default() }, None).is_ok_and(|u| !u.more && u.size.x.min(u.size.y) > 4.0 * t) {
            if (t - m.t).abs() > 1e-5 { self.remark(Fault::new(say!("It is a sheet of {} already, and stays one", mm((t * 1000.0).round() / 1000.0))).fix(say!("Use {}", mm((t * 1000.0).round() / 1000.0)), Mend::Set(at(s.id, "t"), (t * 1000.0).round() / 1000.0))); }
            (m.t, m.chart) = (t, Metal::chart_of(self.part, id, t));
            self.metals.insert(id, m);
            self.did.met.push((Blend::Join, vec![id]));
            return Ok(());
        }

        // ---- which faces hang on which ----
        let mut links: Vec<(usize, usize, usize, usize, Option<usize>, u32)> = vec![];
        let mut lost = vec![];
        for (k, p) in q.bends.iter().enumerate() {
            match p {
                Pick::Edge(e) => match self.edge(e) {
                    Ok((c, i)) if c == b => {
                        let [x, y] = edges[i].faces;
                        if !matches!(edges[i].kind, EdgeKind::Line { .. }) || normal(x).is_none() || normal(y).is_none() { return no(say!("A bend runs along a straight edge between two flat faces. Take the others out of the list")); }
                        // an edge that is broken by an opening is one bend
                        let d = trace(&solid, i);
                        let dir = (d[1] - d[0]).normalized().unwrap_or(Vec3::X);
                        for (j, e2) in edges.iter().enumerate() {
                            if (e2.faces == [x, y] || e2.faces == [y, x]) && matches!(e2.kind, EdgeKind::Line { .. }) && (e2.mid - d[0]).cross(dir).norm() < 1e-5 && !links.iter().any(|l| l.2 == j) { links.push((x, y, j, j, None, mark(&[&e.a, &e.b]))); }
                        }
                    }
                    Ok(_) => return no(say!("Its bends have to be on the same body as the face that stays")),
                    Err(_) => lost.push(k),
                },
                Pick::Face(f) => match self.face(f) {
                    Ok((c, i)) if c == b => {
                        let Sits::Cylinder { axis, .. } = all[i].sits else { return no(say!("Only a round face between two flat ones can be a bend")) };
                        let side: Vec<(usize, usize)> = edges.iter().enumerate().filter(|(_, e)| e.bend == kern_script::kernel::Bend::Smooth && e.faces.contains(&i) && matches!(e.kind, EdgeKind::Line { dir } if dir.cross(axis).norm() < 1e-6)).map(|(j, e)| (j, e.faces[usize::from(e.faces[0] == i)])).filter(|q| normal(q.1).is_some()).collect();
                        let [(ea, x), (eb, y)] = side[..] else { return no(say!("This round face does not lie between two flat ones, so it cannot be a bend")) };
                        if !links.iter().any(|l| l.2 == ea) { links.push((x, y, ea, eb, Some(i), mark(&[f]))); }
                    }
                    Ok(_) => return no(say!("Its bends have to be on the same body as the face that stays")),
                    Err(_) => lost.push(k),
                },
            }
        }
        if !lost.is_empty() { self.remark(Fault::new(say!("One of its edges is gone|{} of its edges are gone", lost.len())).fix(if lost.len() == 1 { say!("Forget it") } else { say!("Forget them") }, Mend::Drop(s.id, lost))); }
        let mut order = vec![f0];
        let mut used: Vec<(usize, usize, usize, usize, Option<usize>, u32)> = vec![];
        let mut i = 0;
        while i < order.len() {
            let f = order[i];
            for l in &links {
                let (x, y, ea, eb) = if l.0 == f { (l.0, l.1, l.2, l.3) } else if l.1 == f { (l.1, l.0, l.3, l.2) } else { continue };
                if used.iter().any(|u| u.2 == ea || u.2 == eb) { continue; }
                // pieces of one edge lead to the same face
                let twin = used.iter().any(|u| (u.0, u.1) == (x, y) && self.in_line(&solid, u.2, ea));
                if order.contains(&y) && !twin { return Err(Fault::new(say!("The sides close to a ring here. Leave one edge of it out, so that it is torn open there")).at(edges[ea].mid).into()); }
                if !twin { order.push(y); }
                used.push((x, y, ea, eb, l.4, l.5));
            }
            i += 1;
        }
        if used.len() < links.len() { self.remark(Fault::new(say!("{n} of its bends hangs on no face that is kept|{n} of its bends hang on no face that is kept", n = links.len() - used.len()))); }
        self.did.on = vec![(id, used.iter().map(|u| u.2).collect())];

        // ---- how each bend lies ----
        let t = m.t;
        let place = |f: usize| order.iter().position(|g| *g == f).unwrap_or(0);
        let mut joints = vec![];
        for (x, y, ea, eb, round, _) in &used {
            let (Some(n), Some(k)) = (normal(*x), normal(*y)) else { continue };
            let th = n.dot(k).clamp(-1.0, 1.0).acos();
            let out = match round { Some(c) => !all[*c].hollow, None => edges[*ea].bend == kern_script::kernel::Bend::Convex };
            // the faces of the solid are the outside of a bend where the metal goes inwards round a corner that stands out
            let outer = out != q.flip;
            let rho = match round {
                Some(c) => { let Sits::Cylinder { r, .. } = all[*c].sits else { continue }; if outer && r - t < 0.01 { return Err(Fault::new(say!("This round face of {} is too tight for a sheet of {} within it", mm(r), mm(t))).fix(say!("Put the metal outside"), Mend::Flip(s.id)).at(edges[*ea].mid).into()); } r }
                None => if outer { m.r + t } else { m.r },
            };
            if th > 3.1 { return no(say!("Two faces lie back to back here. Keep only one of them")); }
            joints.push(Joint3 { a: place(*x), b: place(*y), ea: *ea, eb: *eb, round: *round, th, out, rho, back: if round.is_some() { 0.0 } else { rho * (0.5 * th).tan() } });
        }

        // ---- the plates ----
        let kept = |f: usize| order.contains(&f);
        let bent = |e: usize| joints.iter().any(|j| j.ea == e || j.eb == e);
        let mut leaves: Vec<Leaf> = vec![];
        for (no_, &f) in order.iter().enumerate() {
            let (Sits::Plane { o, n }, mut rings) = (all[f].sits, edge_lines(&solid, f).ok_or_else(|| Fault::new(say!("The border of a face does not close")))?) else { continue };
            // what stands on a face leaves no hole in it
            let big = (0..rings.len()).max_by(|a, b| { let s = |i: usize| area(&points(&rings[i].iter().map(|b| b.1.clone()).collect::<Vec<_>>(), 0.05)).abs(); s(*a).total_cmp(&s(*b)) }).unwrap_or(0);
            rings.swap(0, big);
            let mut i = 0;
            rings.retain(|r| { i += 1; i == 1 || r.iter().any(|(e, _)| edges[*e].bend != kern_script::kernel::Bend::Concave || bent(*e)) });
            let frame = flat(o, n);
            let by = |e: usize| -> f64 {
                if let Some(j) = joints.iter().find(|j| j.ea == e || j.eb == e) { return j.back; }
                let g = edges[e].faces[usize::from(edges[e].faces[0] == f)];
                // another kept face, or a bend that ends here
                let (other, k) = if kept(g) { (place(g), normal(g)) } else if let Some(j) = joints.iter().find(|j| j.round == Some(g)) { (j.a.min(j.b), { let w = crate::run::metal::outward(&solid, e, f, n); Some(if edges[e].bend == kern_script::kernel::Bend::Convex { w } else { -w }) }) } else { return 0.0 };
                let Some(k) = k else { return 0.0 };
                let th = n.dot(k).clamp(-1.0, 1.0).acos();
                if th < 1e-3 { return 0.5 * m.gap; }
                let first = no_ < other;
                let (s1, c1) = th.sin_cos();
                if (edges[e].bend == kern_script::kernel::Bend::Convex) != q.flip {
                    // both want the corner
                    let under = |gap: f64| (t + gap + t * (-c1).max(0.0)) / s1.max(0.05);
                    match q.corner { Corner::Over => if first { 0.0 } else { under(m.gap) }, Corner::Open => under(m.gap), Corner::Mitre => (0.5 * m.gap + t * (0.5 * th).sin()) / (0.5 * th).cos().max(0.05) }
                } else {
                    // it lies open anyway; square to each other the first one goes over the end of the second
                    if q.corner == Corner::Over && (th - FRAC_PI_2).abs() < 0.02 && first { -t } else if q.corner == Corner::Over && first { 0.0 } else { m.gap }
                }
            };
            let rings = rings.into_iter().map(|r| pushed(r, &by)).collect::<Option<Vec<_>>>().ok_or_else(|| Fault::new(say!("A face is too narrow for the bends beside it, or its border cannot be moved")).fix(say!("Bend with {}", mm(0.5 * t)), Mend::Set(at(s.id, "r"), 0.5 * t)).at(edges[solid_edge(&solid, f)].mid))?;
            leaves.push(Leaf { face: f, frame, rings, cuts: vec![] });
        }

        // ---- the bends, and what has to be open beside them ----
        let space = |l: &Leaf, p: Point2| l.frame.to_world(Vec3::new(p.x, p.y, 0.0));
        let margin = 0.1 * t;
        let slot = if m.relief == Relief::Tear { 0.1f64.min(0.1 * t) } else { m.slot };
        let mut strips: Vec<(usize, Prism)> = vec![];
        for (k, j) in joints.iter().enumerate() {
            let find = |l: &Leaf, e: usize| l.rings.iter().flatten().find(|b| b.0 == e).map(|b| (b.1.start(), b.1.end()));
            let (Some(pa), Some(pb)) = (find(&leaves[j.a], j.ea), find(&leaves[j.b], j.eb)) else { return Err(Fault::new(say!("Nothing is left of an edge that should be bent")).at(edges[j.ea].mid).into()) };
            let na = leaves[j.a].frame.z();
            let (a0, a1, b0, b1) = (space(&leaves[j.a], pa.0), space(&leaves[j.a], pa.1), space(&leaves[j.b], pb.0), space(&leaves[j.b], pb.1));
            // with the metal on the left of a border, its way times the normal leads out
            let e = (a1 - a0).normalized().ok_or_else(|| Fault::new(say!("An edge has no length")))?;
            let u = e.cross(na);
            let on = |p: Vec3| (p - a0).dot(e);
            let (lo_a, hi_a, lo_b, hi_b) = (0.0f64, on(a1), on(b0).min(on(b1)), on(b0).max(on(b1)));
            let (mut lo, mut hi) = (lo_a.max(lo_b), hi_a.min(hi_b));
            // where the metal of a face goes on beside the end of a bend, or two bends meet in a corner
            for (leaf, edge, flat_e) in [(j.a, j.ea, e), (j.b, j.eb, -e)] {
                let (c, before, after) = { let l = &leaves[leaf]; let Some(r) = l.rings.iter().find(|r| r.iter().any(|b| b.0 == edge)) else { continue }; let i = r.iter().position(|b| b.0 == edge).unwrap_or(0); let n = r.len(); (r[i].clone(), r[(i + n - 1) % n].clone(), r[(i + 1) % n].clone()) };
                let d = (c.1.end() - c.1.start()).normalized().unwrap_or(Vec2::ZERO);
                let way = |b: &Bit, end: bool| { let p = b.points(0.01); let n = p.len(); if end { (p[n - 1] - p[n - 2]).normalized() } else { (p[1] - p[0]).normalized() }.unwrap_or(Vec2::ZERO) };
                for (first, next) in [(true, &before), (false, &after)] {
                    let p = if first { c.1.start() } else { c.1.end() };
                    let here = on(space(&leaves[leaf], p));
                    let low = (flat_e.dot(e) > 0.0) == first;
                    if bent(next.0) {
                        // both stop before the corner, and a hole takes it away
                        let w = 0.5 * slot;
                        let corner = if first { d.cross(way(&next.1, true)) < -1e-6 } else { d.cross(way(&next.1, false)) > 1e-6 };
                        if !corner { continue; }
                        if low { lo = lo.max(here + w); } else { hi = hi.min(here - w); }
                        let hole = match m.relief { Relief::Round => Shape::circle(p, 2.0 * w), Relief::Square => { let x = way(&next.1, first) * if first { -1.0 } else { 1.0 }; let y = if first { d } else { -d }; poly(&[p - x * w - y * w, p + x * w - y * w, p + x * w + y * w, p - x * w + y * w]) } Relief::Tear => continue };
                        if !leaves[leaf].cuts.iter().any(|q| q.outer.first().zip(hole.outer.first()).is_some_and(|(a, b)| a.1.start().dist(b.1.start()) < 1e-6 && a.1.end().dist(b.1.end()) < 1e-6)) { leaves[leaf].cuts.push(hole); }
                        continue;
                    }
                    // it goes on beside the bend if the border turns to the outside here
                    let w = way(&next.1, first);
                    let turns = if first { w.cross(d) } else { d.cross(w) };
                    if turns < -1e-6 && j.back > 1e-9 {
                        // a slot just outside of the bend, as deep as the bend goes in
                        let (x, y) = (if first { -d } else { d }, d.perp());
                        let (q0, far) = (p, if next.0 == usize::MAX { j.back + margin } else { j.back });
                        let mut l = vec![q0 - y * far, q0, q0 + x * slot, q0 + x * slot - y * far];
                        if m.relief == Relief::Square { l.splice(1..3, [q0 + y * (0.5 * slot), q0 + x * slot + y * (0.5 * slot)]); }
                        leaves[leaf].cuts.push(poly(&l));
                        if m.relief == Relief::Round { leaves[leaf].cuts.push(Shape::circle(q0 + x * (0.5 * slot), slot)); }
                    }
                }
            }
            if hi - lo < 0.5 * t { return Err(Fault::new(say!("The bend here is too short for a sheet this thick")).at(edges[j.ea].mid).into()); }
            let frame = Frame::new(a0, e, u).ok_or_else(|| Fault::new(say!("An edge has no length")))?;
            // seen along the edge the normal of the face looks down
            let shape = ribbon(Point2::ZERO, Vec2::new(1.0, 0.0), &[(1, Go::Arc(if j.out { j.th } else { -j.th }, j.rho))], t, !q.flip).0;
            strips.push((k, Prism { frame, shape, lo, hi, how: Blend::Join }));
        }

        // ---- all of it together ----
        let mut made: Vec<Made> = vec![];
        let mut taken: BTreeSet<u32> = BTreeSet::from([0]);
        let mut own = |run: &Self, want: u32| { let mut n = want & 0x3fff_ffff; while !taken.insert(n) { n += 1; } run.eng.own(s.id, n) };
        let gone = self.eng.own(s.id, 0);
        let mut sum = 0.0;
        let (lo, hi) = if q.flip { (0.0, t) } else { (-t, 0.0) };
        for l in &leaves {
            let f = own(self, mark(&[&self.bodies[b].faces[l.face]]));
            let bits = |r: &Vec<(usize, Bit)>, from: u32| -> Vec<(u32, Piece)> { r.iter().flat_map(|b| match &b.1 { Bit::One(p) => vec![p.clone()], Bit::Run(l) => l.windows(2).map(|w| Piece::Line { a: w[0], b: w[1] }).collect() }).filter(|p| p.start().dist(p.end()) > 1e-9 || matches!(p, Piece::Arc { full: true, .. })).zip(from..).map(|(p, n)| (n, p)).collect() };
            let mut shape = Shape { outer: bits(&l.rings[0], 1), holes: vec![] };
            for r in &l.rings[1..] { let n = 1 + shape.all().count() as u32; shape.holes.push(bits(r, n)); }
            let prism = Prism { frame: l.frame, shape, lo, hi, how: Blend::Join };
            let (lines, caps) = Self::caps(std::slice::from_ref(&prism.shape));
            self.know(f, Knows::Pull { frame: l.frame, lines, caps, lo, hi });
            let mut is = self.prism(f, &prism)?;
            if !l.cuts.is_empty() {
                let tools = l.cuts.iter().map(|c| self.prism(gone, &Prism { frame: l.frame, shape: c.clone(), lo: lo - margin, hi: hi + margin, how: Blend::Cut })).collect::<Do<Vec<_>>>()?;
                let key = tools.iter().fold(Mix::new("convert").key(is.key), |m, t| m.key(t.key)).int(gone).done();
                let out = self.op(key, gone, |cx| Occt.boolean(cx, BoolOp::Difference, &[&is.body], &tools.iter().map(|t| &t.body).collect::<Vec<_>>()))?;
                let [one] = &out[..] else { return no(say!("A relief beside a bend cuts a side in pieces. Make the reliefs narrower")) };
                is = one.clone();
            }
            sum += is.body.mass()?.volume;
            made.push(is);
        }
        self.know(gone, Knows::Slice { n: leaves[0].frame.x() });
        for (k, p) in &strips {
            let f = own(self, used[*k].5);
            let (lines, caps) = Self::caps(std::slice::from_ref(&p.shape));
            self.know(f, Knows::Pull { frame: p.frame, lines, caps, lo: p.lo, hi: p.hi });
            let is = self.prism(f, p)?;
            sum += is.body.mass()?.volume;
            made.push(is);
        }
        let out = if let [one] = &made[..] { vec![one.clone()] } else {
            let key = made.iter().fold(Mix::new("sheet of"), |m, t| m.key(t.key)).int(gone).done();
            self.op(key, gone, |cx| Occt.boolean(cx, BoolOp::Union, &[&made[0].body], &made[1..].iter().map(|t| &t.body).collect::<Vec<_>>()))?
        };
        if out.len() != 1 { return no(say!("The sides do not hold together. Choose at least one edge of every side as a bend")); }
        let is = out[0].body.mass()?.volume;
        if sum - is > 1e-4 * sum { return no(if q.flip { say!("Two sides run into each other. Put the metal inside, or tear open fewer edges") } else { say!("Two sides run into each other. Make the sheet thinner, or leave one of them out") }); }
        self.did.met.push((Blend::Join, vec![id]));
        self.metals.insert(id, m);
        self.settle(s.id, vec![(b, out)], vec![])
    }
    fn in_line(&self, b: &Body, i: usize, j: usize) -> bool { let (p, q) = (trace(b, i), trace(b, j)); let d = (p[1] - p[0]).normalized().unwrap_or(Vec3::X); q.iter().all(|v| (*v - p[0]).cross(d).norm() < 1e-5) }
}
fn solid_edge(b: &Body, f: usize) -> usize { b.parts.edges.iter().position(|e| e.sides.iter().any(|s| s.face == f)).unwrap_or(0) }

/// What a piece of a border lies on after it was moved.
#[derive(Clone, Copy)]
enum On2 { Line(Point2, Vec2), Ring(Point2, f64), /** It stays as it is. */ Same }
/// Moves every piece of a border inwards by its own distance and joins them again. `None` if one of them vanishes.
fn pushed(ring: Vec<(usize, Bit)>, by: &dyn Fn(usize) -> f64) -> Option<Vec<(usize, Bit)>> {
    let d: Vec<f64> = ring.iter().map(|b| by(b.0)).collect();
    if d.iter().all(|d| d.abs() < 1e-9) { return Some(ring); }
    let n = ring.len();
    let mut on = vec![];
    for (b, d) in ring.iter().zip(&d) {
        on.push(match &b.1 {
            Bit::One(Piece::Line { a, b }) => { let w = (*b - *a).normalized()?; On2::Line(*a + w.perp() * *d, w) }
            // the metal lies on the left: within a circle that goes left
            Bit::One(Piece::Arc { c, r, left, .. }) => { let r = if *left { r - d } else { r + d }; if r < 1e-4 { return None; } On2::Ring(*c, r) }
            _ if d.abs() < 1e-9 => On2::Same,
            _ => return None,
        });
    }
    let moved = |i: usize, end: bool| -> Point2 {
        let b = &ring[i].1;
        let p = if end { b.end() } else { b.start() };
        match on[i] { On2::Line(_, w) => p + w.perp() * d[i], On2::Ring(c, r) => c + (p - c) * (r / p.dist(c)), On2::Same => p }
    };
    if n == 1 { let p = moved(0, false); return Some(vec![(ring[0].0, match (&ring[0].1, on[0]) { (Bit::One(Piece::Arc { c, left, full, .. }), On2::Ring(_, r)) => Bit::One(Piece::Arc { a: p, b: p, c: *c, r, left: *left, full: *full }), (b, _) => b.clone() })]); }
    // from where to where each goes, and what is needed between two that go on straight
    let mut ends = vec![(Vec2::ZERO, Vec2::ZERO); n];
    let mut gaps: Vec<Option<Bit>> = vec![None; n];
    for i in 0..n {
        let j = (i + 1) % n;
        let was = ring[i].1.end();
        let (p, q) = (moved(i, true), moved(j, false));
        if p.dist(q) < 1e-7 { (ends[i].1, ends[j].0) = (p, p); continue; }
        let hits: Vec<Point2> = match (on[i], on[j]) {
            (On2::Line(a, u), On2::Line(b, v)) => { let c = u.cross(v); if c.abs() > 1e-6 { vec![a + u * ((b - a).cross(v) / c)] } else { vec![] } }
            (On2::Line(a, u), On2::Ring(c, r)) | (On2::Ring(c, r), On2::Line(a, u)) => { let m = a + u * (c - a).dot(u); let h = r * r - c.dist(m).powi(2); if h < 1e-9 { vec![] } else { vec![m + u * h.sqrt(), m - u * h.sqrt()] } }
            (On2::Ring(a, r), On2::Ring(b, s)) => { let l = a.dist(b); if l < 1e-9 { vec![] } else { let x = (l * l + r * r - s * s) / (2.0 * l); let h = r * r - x * x; if h < 1e-9 { vec![] } else { let (u, m) = ((b - a) / l, a + (b - a) * (x / l)); vec![m + u.perp() * h.sqrt(), m - u.perp() * h.sqrt()] } } }
            _ => vec![],
        };
        let far = 20.0 * (d[i].abs() + d[j].abs());
        match hits.into_iter().min_by(|a, b| a.dist(was).total_cmp(&b.dist(was))).filter(|h| h.dist(was) < far) {
            Some(h) => (ends[i].1, ends[j].0) = (h, h),
            None => { (ends[i].1, ends[j].0) = (p, q); gaps[i] = Some(Bit::One(Piece::Line { a: p, b: q })); }
        }
    }
    let mut out = vec![];
    for (i, (e, b)) in ring.into_iter().enumerate() {
        let (p, q) = ends[i];
        let b = match (b, on[i]) {
            (Bit::One(Piece::Line { .. }), On2::Line(_, w)) => { if (q - p).dot(w) < 1e-6 { return None; } Bit::One(Piece::Line { a: p, b: q }) }
            (Bit::One(Piece::Arc { c, left, .. }), On2::Ring(_, r)) => Bit::One(Piece::Arc { a: p, b: q, c, r, left, full: false }),
            (b, _) => b,
        };
        out.push((e, b));
        if let Some(g) = gaps[i].take() { out.push((usize::MAX, g)); }
    }
    Some(out)
}
