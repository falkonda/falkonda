//! A solid that becomes a sheet, forms that are pressed into one, and a sheet between two lines: what these tools take from the stage.
use ecad_say::word;
use crate::app::App;
use crate::tools::{Slot, whole};
use crate::work::{Sel, Work, vec};
use crate::worker::Shown;
use app_doc::metal::{Convert, Morph, Press, Rule, Stamp};
use app_doc::steps::*;
use app_doc::Face;
use app_engine::metal::{Metal, unfold};
use app_ui::geom::Pt;
use kern_math::{Vec2, Vec3};
use kern_occt::show::Sits;
use kern_script::kernel::{Bend as Joint, EdgeKind};

/// An edge of a solid, or a round one between two flat faces, where the sheet can be bent or torn open.
pub struct Crease { pub pick: Pick, pub line: [Vec3; 2], /** The two flat faces that meet there. */ pub sides: [usize; 2], /** It is bent. */ pub bent: bool }

fn flat(s: &Shown, i: usize) -> bool { matches!(s.seen.faces.get(i).map(|f| &f.sits), Some(Sits::Plane { .. })) }
/// All of them on one body.
fn creases(s: &Shown, bends: &[Pick]) -> Vec<Crease> {
    let Ok(edges) = s.solid.body.edges() else { return vec![] };
    let mut out: Vec<Crease> = vec![];
    for (i, e) in edges.iter().enumerate() {
        let [a, b] = e.faces;
        if a == b || !flat(s, a) || !flat(s, b) || e.inner || !matches!(e.kind, EdgeKind::Line { .. }) || e.bend == Joint::Smooth { continue; }
        let Some(pick @ Pick::Edge(name)) = app_engine::pick_edge(&s.solid, i) else { continue };
        let Some(line) = ends(s, i) else { continue };
        let bent = bends.iter().any(|p| matches!(p, Pick::Edge(q) if *q == name && vec(q.near).dist(vec(name.near)) < 1e-3));
        out.push(Crease { pick, line, sides: [a, b], bent });
    }
    for (i, f) in s.seen.faces.iter().enumerate() {
        let Sits::Cylinder { axis, .. } = f.sits else { continue };
        // its two long edges run along it and lead on to flat faces without a corner
        let long: Vec<(usize, usize)> = edges.iter().enumerate().filter(|(_, e)| e.faces.contains(&i) && e.faces[0] != e.faces[1] && e.bend == Joint::Smooth).map(|(k, e)| (k, e.faces[usize::from(e.faces[0] == i)])).filter(|(k, o)| flat(s, *o) && ends(s, *k).is_some_and(|l| (l[1] - l[0]).cross(axis).norm() < 1e-4 * l[0].dist(l[1]))).collect();
        let [(a, x), (b, y)] = long[..] else { continue };
        let (Some(p), Some(q), Some(name)) = (ends(s, a), ends(s, b), s.solid.faces.get(i)) else { continue };
        let q = if p[0].dist(q[0]) > p[0].dist(q[1]) { [q[1], q[0]] } else { q };
        let bent = bends.iter().any(|p| matches!(p, Pick::Face(f) if f == name && (vec(f.near).dist(vec(name.near)) < 1e-3)));
        out.push(Crease { pick: Pick::Face(*name), line: [0, 1].map(|k| f.spot + (p[k] + q[k] - (p[0] + p[1] + q[0] + q[1]) * 0.5) * 0.5), sides: [x, y], bent });
    }
    out
}
fn ends(s: &Shown, i: usize) -> Option<[Vec3; 2]> { let l = s.seen.mesh.edges.get(i)?; Some([*l.pts.first()?, *l.pts.last()?]) }

/// Sizes that are usual for a form in a sheet this thick.
pub fn usual(q: &mut Stamp, t: f64) {
    let (l, w, h) = match q.press {
        Press::Louver => (40.0, 10.0, (2.5 * t).max(5.0)), Press::Bridge => (24.0, 8.0, (2.5 * t).max(4.0)), Press::Emboss => (30.0, 30.0, (1.5 * t).max(3.0)),
        Press::Bead => (40.0, 10.0, (1.5 * t).max(2.5)), Press::Dimple => (40.0, 9.4, 5.0), Press::Collar => (40.0, 10.0, 1.5 * t),
    };
    // a thicker sheet needs wider bends
    let k = (t / 2.0).max(1.0);
    let half = |v: f64| Num::from((v * 2.0 - 1e-6).ceil() / 2.0);
    if q.press == Press::Dimple { q.w = Num::from(if t > 1.6 { (4.5 + 5.0 * t).ceil() } else { w }); q.d = Num::from(4.5); } else { (q.l, q.w) = (half(l * k), half(w * k)); q.h = half(h); }
}
/// What it is good for, for the card.
pub fn good_for(p: &Press) -> &'static str {
    match p {
        Press::Louver => word!("Cut along one side and raised there. Lets air through and keeps water out"), Press::Bridge => word!("Cut along two sides and raised between them, for a strap, a cable tie or a card guide"),
        Press::Emboss => word!("Raised with a flat top. Keeps things apart, or makes a thin sheet stiff. As long as wide it is round"), Press::Bead => word!("Raised like half a pipe, so that a large sheet does not bend or rattle"),
        Press::Dimple => word!("Sunk around a hole, so that the head of a countersunk screw lies flush"), Press::Collar => word!("A hole with a collar, where a thread or a pipe has more to hold on to"),
    }
}

/// The places of a step that stands at points of a face, as a hole has them.
pub fn places(d: &Does) -> Option<Hole> {
    match d {
        Does::Hole(h) => Some(h.clone()),
        Does::Stamp(q) => Some(Hole { on: q.on.clone(), spots: q.spots.clone(), of: q.of, dots: q.dots.clone(), circle: None, ..Default::default() }),
        _ => None,
    }
}
/// Writes them back.
pub fn place(d: &mut Does, h: Hole) { match d { Does::Hole(q) => *q = h, Does::Stamp(q) => (q.on, q.spots, q.of, q.dots) = (h.on, h.spots, h.of, h.dots), _ => {} } }
/// The same with a change to them.
pub fn with_places(d: &mut Does, f: impl FnOnce(&mut Hole)) { if let Some(mut h) = places(d) { f(&mut h); place(d, h); } }

impl Work {
    /// The bodies as they were before the step in hand.
    fn earlier(&self) -> &[Shown] { if self.tool.as_ref().is_some_and(|t| t.step.is_some()) && !self.before.is_empty() { &self.before } else { &self.shown } }
    /// Where the solid of a step can be bent.
    pub fn creases(&self, q: &Convert) -> Vec<Crease> { let Some(f) = &q.face else { return vec![] }; self.face_was(f).map_or(vec![], |(s, _)| creases(s, &q.bends)) }
    /// What is bent if nobody says so: everything around the face that stays. The side opposite to it is open then.
    pub fn around(&self, f: &Face) -> Vec<Pick> { self.face_was(f).filter(|(s, _)| !is_sheet(s)).map_or(vec![], |(s, i)| creases(s, &[]).into_iter().filter(|c| c.sides.contains(&i)).map(|c| c.pick).collect()) }
    /// How thick the sheet is that somebody brought along.
    pub fn is_sheet_already(&self, f: &Face) -> Option<f64> { self.face_was(f).filter(|(s, _)| is_sheet(s)).and_then(|(s, _)| Metal::guess(&s.solid.body)) }
    /// A tool for sheets where there is none yet.
    pub fn convert_start(&self, face: Option<Face>, rule: Rule) -> Convert {
        // the largest flat face, and the lowest of those that are alike
        let best = || self.shown.iter().filter(|s| !s.solid.body.sheet).flat_map(|s| s.solid.body.faces().ok().into_iter().flatten().enumerate().filter(move |(i, _)| flat(s, *i)).filter_map(move |(i, f)| Some((*s.solid.faces.get(i)?, f.area, s.seen.faces[i].spot.z)))).max_by(|a, b| if (a.1 - b.1).abs() < 1e-6 * a.1.max(1.0) { b.2.total_cmp(&a.2) } else { a.1.total_cmp(&b.1) }).map(|x| x.0);
        let mut q = Convert { face: face.filter(|f| self.is_flat(f)).or_else(best), rule, ..Default::default() };
        if let Some(f) = q.face { self.stays(&mut q, f); }
        q
    }
    fn stays(&self, q: &mut Convert, f: Face) { q.bends = self.around(&f); q.face = Some(f); if let Some(t) = self.is_sheet_already(&f) { q.rule.t = whole(t); } }
    /// A flat face of the solid at a place of the sheet that stands there now.
    fn face_at(&self, p: Vec3) -> Option<Face> {
        self.earlier().iter().flat_map(|s| s.seen.faces.iter().zip(s.solid.faces.iter())).filter(|(g, _)| matches!(g.sits, Sits::Plane { o, n } if (p - o).dot(n).abs() < 1e-2)).min_by(|a, b| a.0.spot.dist(p).total_cmp(&b.0.spot.dist(p))).map(|x| *x.1)
    }
    /// The crease nearest to a place, if it is as near as the bend there is wide.
    fn crease_at(&self, q: &Convert, p: Vec3) -> Option<Pick> {
        let n = |v: &Num, e: f64| self.vals.num(v).unwrap_or(e);
        let most = 2.5 * (n(&q.rule.t, 2.0) + n(&q.rule.r, 2.0)) + 1.0;
        self.creases(q).into_iter().map(|c| { let d = c.line[1] - c.line[0]; let k = ((p - c.line[0]).dot(d) / d.norm2().max(1e-12)).clamp(0.0, 1.0); (p.dist(c.line[0] + d * k), c.pick) }).filter(|c| c.0 < most).min_by(|a, b| a.0.total_cmp(&b.0)).map(|c| c.1)
    }
    /// A click into one of the two fields of a solid that becomes a sheet.
    pub fn put_convert(&self, own: u32, q: &mut Convert, slot: Slot, s: &Sel) -> Option<()> {
        let hit = self.tool.as_ref().and_then(|t| t.hit);
        let mine = |f: &Face| f.step == own;
        let ready = q.face.is_some_and(|f| self.is_sheet_already(&f).is_some());
        if slot == Slot::Fixed || ready {
            // while bends are chosen a click beside them changes nothing
            if !ready && q.face.is_some() && self.tool.as_ref().is_some_and(|t| t.slot != Some(Slot::Fixed)) { return None; }
            let f = match s { Sel::Face(f) if mine(f) => self.face_at(hit?)?, Sel::Face(f) => *f, _ => return None };
            let (b, i) = self.face_was(&f)?;
            if !flat(b, i) { return None; }
            self.stays(q, f);
            return Some(());
        }
        let all = self.creases(q);
        // an edge of the solid itself, or what stands nearest to where the sheet was clicked
        let named = match s {
            Sel::Edge(e) if !mine(&e.a) && !mine(&e.b) => self.edge_was(e).and_then(|(b, i)| app_engine::pick_edge(&self.before.get(b)?.solid, i)),
            Sel::Face(f) if !mine(f) => Some(Pick::Face(*f)), _ => None,
        };
        let itself = match s { Sel::Edge(e) => Some(Pick::Edge(*e)), Sel::Face(f) => Some(Pick::Face(*f)), _ => None };
        let named = itself.filter(|p| all.iter().any(|c| c.pick == *p)).or(named).filter(|p| all.iter().any(|c| c.pick == *p));
        let pick = named.or_else(|| self.crease_at(q, hit?))?;
        let same = |p: &Pick| match (p, &pick) { (Pick::Edge(a), Pick::Edge(b)) => a == b && vec(a.near).dist(vec(b.near)) < 1e-3, (Pick::Face(a), Pick::Face(b)) => a == b && vec(a.near).dist(vec(b.near)) < 1e-3, _ => false };
        if let Some(i) = q.bends.iter().position(same) { q.bends.remove(i); } else { q.bends.push(pick); }
        Some(())
    }
    /// The crease under the pointer, for the stage.
    pub fn crease_near(&self, q: &Convert, p: Pt) -> Option<usize> {
        self.creases(q).iter().enumerate().filter_map(|(i, c)| Some((i, self.near_line(p, &c.line)?.0))).filter(|c| c.1 < 9.0).min_by(|a, b| a.1.total_cmp(&b.1)).map(|c| c.0)
    }
    /// The lines a form would have on the sheet, for the one at the pointer.
    pub fn stamp_line(&self, q: &Stamp) -> Vec<Vec2> {
        let n = |v: &Num| self.vals.num(v).unwrap_or(10.0);
        let (l, w) = match q.press { Press::Collar => (n(&q.d), n(&q.d)), Press::Dimple => (n(&q.w), n(&q.w)), _ => (n(&q.l), n(&q.w)) };
        let a = n(&q.turn).to_radians();
        let turn = |p: Vec2| Vec2::new(p.x * a.cos() - p.y * a.sin(), p.x * a.sin() + p.y * a.cos());
        let (x, y) = (0.5 * l, 0.5 * w);
        let all: Vec<Vec2> = match q.press {
            Press::Bridge => vec![Vec2::new(-x, -y), Vec2::new(x, -y), Vec2::new(x, y), Vec2::new(-x, y), Vec2::new(-x, -y)],
            Press::Louver => { let c = (1..8).map(|i| (i as f64 / 8.0 * std::f64::consts::FRAC_PI_2).sin_cos()); let mut v = vec![Vec2::new(x, y), Vec2::new(-x, y)]; let w = w.min(x); v.extend(c.clone().map(|(s, k)| Vec2::new(w - x - w * k, y - 2.0 * y * s))); v.extend([Vec2::new(w - x, -y), Vec2::new(x - w, -y)]); v.extend(c.map(|(s, k)| Vec2::new(x - w + w * s, y - 2.0 * y * k))); v.push(Vec2::new(x, y)); v }
            _ => { let (r, c) = (x.min(y), Vec2::new((x - y).max(0.0), (y - x).max(0.0))); (0..=48).map(|i| { let a = i as f64 / 48.0 * std::f64::consts::TAU; Vec2::new(c.x * a.cos().signum() + r * a.cos(), c.y * a.sin().signum() + r * a.sin()) }).collect() }
        };
        all.into_iter().map(turn).collect()
    }
    /// How thick the sheet is that a face belongs to.
    pub fn thick_at(&self, f: &Face) -> Option<f64> { let (s, _) = self.face_was(f)?; self.metal_of(s.solid.id).map(|m| m.t).or_else(|| Metal::guess(&s.solid.body)) }
}
/// A block is as thick as a sheet can be seen to be, so one without a bend has to be thin.
fn is_sheet(s: &Shown) -> bool { Metal::guess(&s.solid.body).is_some_and(|t| t > 0.0 && unfold(&s.solid.body, &Metal { t, ..Default::default() }, None).is_ok_and(|b| !b.more && (!b.bends.is_empty() || t < 0.15 * b.size.x.min(b.size.y)))) }

/// The two open lines that a sheet goes between, if there are as many that nothing was made of.
pub fn morph_start(w: &Work, picked: Vec<u32>, rule: Rule) -> Morph {
    let mut l = picked;
    for k in w.free_sketches(false) { if !l.contains(&k) { l.push(k); } }
    let mut it = l.into_iter();
    let (b, a) = (it.next().unwrap_or(0), it.next().unwrap_or(0));
    Morph { from: if a == 0 { b } else { a }, to: if a == 0 { 0 } else { b }, rule, ..Default::default() }
}
pub fn put_morph(w: &Work, q: &mut Morph, slot: Slot, s: &Sel) -> Option<()> {
    let id = match s { Sel::Line(id, _) | Sel::Step(id) | Sel::Shape(id, _) if w.part.step(*id)?.sketch().is_some() => *id, _ => return None };
    let (own, other) = if slot == Slot::From { (&mut q.from, &mut q.to) } else { (&mut q.to, &mut q.from) };
    // the one from the other end changes places with it
    if *other == id { std::mem::swap(own, other); } else { *own = id; }
    Some(())
}

impl App {
    /// Another form, with sizes that are usual for it.
    pub fn stamp_as(&mut self, p: Press) {
        let t = self.tool_step().and_then(|s| if let Does::Stamp(Stamp { on: On::Face(f), .. }) = &s.does { Some(*f) } else { None }).and_then(|f| self.work()?.thick_at(&f)).or_else(|| self.work()?.built.as_ref()?.metals.values().next().map(|m| m.t)).unwrap_or(1.5);
        let make = move |q: &mut Stamp| { if q.press != p { q.press = p; usual(q, t); q.r = None; } };
        if self.tool_step().is_some() { self.alter_tool(|d| if let Does::Stamp(q) = d { make(q); }); } else { make(&mut self.last.stamp); self.dirty = true; }
    }
    /// Everything around the face that stays is bent again, as at the start.
    pub fn bend_around(&mut self) {
        let Some(l) = self.tool_step().and_then(|s| if let Does::Convert(q) = &s.does { q.face } else { None }).and_then(|f| Some(self.work()?.around(&f))) else { return };
        self.alter_tool(|d| if let Does::Convert(q) = d { q.bends = l; });
    }
}
/// What these tools ask for.
pub fn asks(id: &str, s: Option<Slot>) -> Option<&'static str> {
    Some(match (id, s) {
        ("tosheet", Some(Slot::Fixed)) => word!("Click the flat face that stays where it is"), ("tosheet", _) => word!("Click an edge: it is bent there, or torn open"),
        ("stamp", Some(Slot::Drawing)) => word!("Click a sketch with points in it"), ("stamp", _) => word!("Click on the sheet where it should be"),
        ("loftedbend", Some(Slot::By)) => word!("Click the open line where it ends"), ("loftedbend", _) => word!("Click the open line where it begins"), _ => return None,
    })
}
