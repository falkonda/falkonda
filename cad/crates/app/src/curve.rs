//! Curves in space at the desk: a helix, a spiral, or a line through points that are clicked and dragged; and what is led along them.
use ecad_say::{Said, say};
use crate::app::App;
use crate::kit::{act, divider, entry, fmt};
use crate::tools::whole;
use crate::work::{Sel, Work};
use app_doc::Key;
use app_doc::steps::*;
use app_ui::el::{Mods, Side, To, key};
use app_ui::geom::Pt;
use kern_math::{Frame, Vec3};

/// Formulas to begin with: the name, what it is good for, the sums, and from where to where `t` runs.
pub const LAWS: [(Said, Said, [&str; 3], [&str; 2]); 6] = [
    (say!("Wave"), say!("a sine"), ["t / 5", ecad_say::code("10 * sin(2 * t)"), "0"], ["0", "360"]),
    (say!("Coil around a ring"), say!("a spring that closes"), ["(30 + 5*cos(12*t)) * cos(t)", "(30 + 5*cos(12*t)) * sin(t)", ecad_say::code("5 * sin(12*t)")], ["0", "360"]),
    (say!("Tooth flank"), say!("the involute of a circle"), [ecad_say::code("20 * (cos(t) + t*pi/180 * sin(t))"), ecad_say::code("20 * (sin(t) - t*pi/180 * cos(t))"), "0"], ["0", "60"]),
    (say!("Rolling wheel"), say!("a cycloid"), [ecad_say::code("10 * (t*pi/180 - sin(t))"), ecad_say::code("10 * (1 - cos(t))"), "0"], ["0", "360"]),
    (say!("Mirror dish"), say!("a parabola"), ["t", "t^2 / 40", "0"], ["-30", "30"]),
    (say!("Hanging chain"), say!("a catenary"), ["t", ecad_say::code("20 * (cosh(t/20) - 1)"), "0"], ["-30", "30"]),
];
pub fn law_key(i: usize) -> u64 { key(("law", i)) }

/// A point of a curve, with its numbers written out.
pub fn stop(p: Vec3) -> Stop { Stop { x: whole(p.x), y: whole(p.y), z: whole(p.z), ..Default::default() } }

/// A place for a point of a line in space, as the plane of the line sees it.
#[derive(Clone, Debug, Default)]
pub struct Place { pub at: Vec3, /** The end of something that it holds on to. */ pub tie: Option<Tip>, /** The axis it was found on, from the point before. */ pub guide: Option<[Vec3; 2]> }
impl Place {
    /// Puts a point there. How the line goes on from it stays as it was.
    pub fn put(self, s: &mut Stop) {
        let n = if self.tie.is_some() { Stop::default() } else { stop(self.at) };
        (s.x, s.y, s.z, s.tie) = (n.x, n.y, n.z, self.tie);
    }
}

/// A curve in space, that something can be led along.
pub fn is_curve(d: &Does) -> bool { matches!(d, Does::Curve(_) | Does::Meet(_) | Does::Bridge(_)) }
/// A trail as it is drawn. That of a curve is fine enough as it is, and has straight pieces that must not bend.
pub fn drawn(d: &Does, l: &[Vec3]) -> Vec<Vec3> { if is_curve(d) { l.to_vec() } else { app_engine::smooth(l) } }

impl Work {
    /// What a bridge can begin at. Nothing for what has no end, like a circle.
    pub fn tip_of(&self, s: &Sel) -> Option<(Tip, [Vec3; 2])> {
        let t = match s {
            Sel::Edge(e) => Tip { edge: Some(*e), ..Default::default() },
            Sel::Line(of, line) => Tip { of: *of, line: *line, ..Default::default() },
            Sel::Step(of) if is_curve(&self.part.step(*of)?.does) => Tip { of: *of, ..Default::default() },
            _ => return None,
        };
        let e = self.tip_ends(&t)?;
        Some((t, e))
    }
    /// The two ends of what a tip belongs to, first the one it begins at.
    pub fn tip_ends(&self, t: &Tip) -> Option<[Vec3; 2]> {
        if let Some(e) = &t.edge {
            // with no tool in the hand nothing stands before it
            let (s, i) = if let Some((b, i)) = self.was(e) { (&self.before[b], i) } else { let (b, i) = self.find_edge(e)?; (&self.shown[b], i) };
            return app_engine::ends(&s.solid.body, i);
        }
        let b = self.built.as_ref()?;
        let e = if let Some(f) = b.flats.get(&t.of) {
            let p = &f.plan.lines.iter().find(|l| l.0 == t.line)?.1;
            if p.is_full() { return None; }
            [p.start(), p.end()].map(|q| f.frame.to_world(Vec3::new(q.x, q.y, 0.0)))
        } else { let l = &b.trails.get(&t.of)?.first()?.1; [*l.first()?, *l.last()?] };
        (e[0].dist(e[1]) > 1e-6).then_some(e)
    }
    /// The whole line that a tip belongs to, as it is seen.
    pub fn tip_line(&self, t: &Tip) -> Option<Vec<Vec3>> {
        if let Some(e) = &t.edge { let (b, i) = self.was(e)?; return self.before[b].seen.mesh.edges.get(i).map(|e| e.pts.clone()); }
        let b = self.built.as_ref()?;
        if let Some(f) = b.flats.get(&t.of) { return f.plan.lines.iter().find(|l| l.0 == t.line).map(|l| l.1.trace(0.0, 1.0).iter().map(|q| f.frame.to_world(Vec3::new(q.x, q.y, 0.0))).collect()); }
        b.trails.get(&t.of)?.first().map(|l| l.1.clone())
    }
    /// The end that is meant by a click on something: the nearer one. Without a place it is the one closer to the other side. How it
    /// goes over stays as it was set.
    pub fn tip_at(&self, s: &Sel, at: Option<Vec3>, now: &Tip, other: &Tip) -> Option<Tip> {
        let (t, e) = self.tip_of(s)?;
        let to = at.or_else(|| self.tip_ends(other).map(|e| e[usize::from(other.last)]));
        let last = to.is_none_or(|p| e[1].dist(p) < e[0].dist(p));
        let mut t = Tip { last, how: now.how.clone(), pull: now.pull.clone(), ..t };
        // both ends of one and the same thing close it
        if t.same(other) { t.last = !last; }
        Some(t)
    }
    /// The end that a click would take, for the open tool.
    pub fn tip_near(&self) -> Option<Vec3> {
        let t = self.tool.as_ref().filter(|t| t.id == "bridge")?;
        let u = self.hot.as_ref()?;
        let Does::Bridge(q) = &self.part.step(t.step?)?.does else { return None };
        let (now, other) = if t.slot == Some(crate::tools::Slot::By) { (&q.b, &q.a) } else { (&q.a, &q.b) };
        let t = self.tip_at(&u.what, Some(u.at), now, other)?;
        Some(self.tip_ends(&t)?[usize::from(t.last)])
    }

    /// Curves in space that nothing goes along yet, the newest first.
    pub fn free_curves(&self) -> Vec<u32> { self.part.steps.iter().take(self.part.now).rev().filter(|s| is_curve(&s.does) && self.unused(s.id)).map(|s| s.id).collect() }
    /// Whether the line of a curve shows: until something goes along it, and whenever it matters.
    pub fn shows_curve(&self, id: u32) -> bool {
        let own = self.tool.as_ref().and_then(|t| t.step);
        // the tool draws its own
        if own == Some(id) && matches!(self.part.step(id).map(|s| &s.does), Some(Does::Meet(_))) { return false; }
        self.unused(id) || own == Some(id) || self.hot_step == Some(id) || self.sel.iter().any(|p| matches!(p.what, Sel::Step(k) if k == id)) || own.and_then(|k| self.part.step(k)).is_some_and(|s| s.uses().contains(&id))
    }
    /// A wire that fits a curve: thin enough to stay clear of itself.
    pub fn wire_for(&self, id: u32) -> Num {
        let v = |n: &Num| self.vals.num(n).unwrap_or(0.0);
        let free = || self.trails(id).map_or(2.0, |l| {
            let long = l.iter().flat_map(|l| l.1.windows(2)).map(|p| p[0].dist(p[1])).sum::<f64>();
            // and it has to get round the tightest bend. A corner is no bend.
            let bend = |p: &[Vec3]| { let (u, v) = (p[1] - p[0], p[2] - p[1]); let w = u.angle(v); if w > 1e-6 && w < 0.5 { (u.norm() + v.norm()) / 2.0 / w } else { f64::INFINITY } };
            l.iter().flat_map(|l| l.1.windows(3)).map(bend).fold(long / 25.0, f64::min)
        });
        let d = match self.part.step(id).map(|s| &s.does) {
            Some(Does::Meet(_) | Does::Bridge(_)) => free(),
            Some(Does::Curve(c)) => match c.how {
                Bow::Helix => (if c.counted { v(&c.h) / v(&c.n).max(1e-3) } else { v(&c.pitch) }).min(v(&c.d).min(c.d2.as_ref().map_or(f64::INFINITY, v))) * 0.4,
                Bow::Spiral => v(&c.pitch).min(v(&c.d)) * 0.4,
                Bow::Through | Bow::Formula | Bow::Net => free(),
            },
            _ => 2.0,
        };
        let d = d.clamp(0.1, 20.0);
        whole(if d < 1.0 { (d * 10.0).round() / 10.0 } else { (d * 2.0).round() / 2.0 })
    }
    /// The sketch of a sweep does not lie where its way begins, so it has to be put there.
    pub fn lies_off(&self, e: &Sweep) -> bool {
        if e.wire.is_some() || !e.edges.is_empty() || !self.part.step(e.along).is_some_and(|s| is_curve(&s.does)) { return false; }
        let Some(b) = &self.built else { return false };
        let (Some(f), Some(p)) = (b.flats.get(&e.of), b.trails.get(&e.along).and_then(|l| l.first()).map(|l| &l.1)) else { return false };
        let (Some(a), Some(z)) = (p.first(), p.get(1)) else { return false };
        f.frame.to_local(*a).z.abs() > 1e-4 || (*z - *a).normalized().is_none_or(|d| d.dot(f.frame.z()).abs() < 0.85)
    }

    /// Whether what goes along it may stand in the plane through its axis: only a helix that stays as wide as it is.
    pub fn winds(&self, id: u32) -> bool { matches!(self.part.step(id).map(|s| &s.does), Some(Does::Curve(c)) if c.how == Bow::Helix && c.d2.is_none()) }
    /// How a sweep lays its sketch once that or the way is chosen: put there if it lies elsewhere, and as it is drawn if it is drawn
    /// through the axis of a helix, like the form of a thread.
    pub fn lay(&self, e: &mut Sweep) {
        e.put = self.lies_off(e);
        let axis = || {
            let Does::Curve(c) = &self.part.step(e.along)?.does else { return None };
            let (f, n) = (self.frame(&c.on)?, self.built.as_ref()?.flats.get(&e.of)?.frame);
            let v = |n: &Num| self.vals.num(n).unwrap_or(0.0);
            Some(n.z().dot(f.z()).abs() < 1e-6 && n.to_local(f.to_world(Vec3::new(v(&c.x), v(&c.y), 0.0))).z.abs() < 1e-4)
        };
        e.axial = e.edges.is_empty() && self.winds(e.along) && (e.axial || !e.put && e.wire.is_none() && axis().unwrap_or(false));
    }

    /// The points of a curve in space.
    pub fn stops(&self, c: &Curve) -> Vec<Vec3> {
        let Some(f) = self.frame(&c.on) else { return vec![] };
        let v = |n: &Num| self.vals.num(n).unwrap_or(0.0);
        c.stops.iter().map(|s| {
            let by = Vec3::new(v(&s.x), v(&s.y), v(&s.z));
            match s.tie.as_ref().and_then(|t| Some(self.tip_ends(t)?[usize::from(t.last)])) { Some(o) => o + f.dir_to_world(by), None => f.to_world(by) }
        }).collect()
    }
    /// With nothing else to go by, the plane shows on which points are clicked.
    pub fn stops_on(&self) -> Option<On> {
        let t = self.tool.as_ref().filter(|t| t.slot == Some(crate::tools::Slot::Stops) && self.shown.is_empty())?;
        self.open_curve(t.step).map(|c| c.on.clone()).filter(|o| !matches!(o, On::Face(_)))
    }
    fn open_curve(&self, step: Option<u32>) -> Option<&Curve> { if let Does::Curve(c) = &self.part.step(step?)?.does { c.has_stops().then_some(c) } else { None } }
    pub fn stop_near(&self, p: Pt, step: Option<u32>) -> Option<usize> {
        self.stops(self.open_curve(step)?).into_iter().enumerate().map(|(i, q)| ((self.seen_at(q) - p).len(), i)).filter(|x| x.0 < 11.0).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
    }
    /// The ends that a point can hold on to: corners of the part, and where lines of sketches and curves stop.
    fn end_near(&self, p: Pt) -> Option<(Vec3, Option<Tip>)> {
        let step = self.tool.as_ref()?.step?;
        let off = |q: Vec3| (self.seen_at(q) - p).len();
        let mut best: Option<(f32, Vec3, Option<Tip>)> = None;
        let mut take = |q: Vec3, t: &dyn Fn() -> Option<Tip>| { let d = off(q); if d < 9.0 && best.as_ref().is_none_or(|b| d < b.0 - 1e-3) { best = Some((d, q, t())); } };
        let eye = self.eye();
        for s in &self.before {
            for (i, e) in s.seen.mesh.edges.iter().enumerate().filter(|e| e.1.sharp) {
                for q in e.pts.first().into_iter().chain(e.pts.last()) {
                    if off(*q) > 9.0 || !self.scene.clear(&eye, *q) { continue; }
                    take(*q, &|| {
                        let e = app_engine::ends(&s.solid.body, i)?;
                        let Some(Pick::Edge(edge)) = app_engine::pick_edge(&s.solid, i) else { return None };
                        Some(Tip { edge: Some(edge), last: e[1].dist(*q) < e[0].dist(*q), ..Default::default() })
                    });
                }
            }
        }
        let b = self.built.as_ref()?;
        let earlier = |id: u32| self.part.index(id) < self.part.index(step);
        let drawn = b.flats.iter().filter(|(id, _)| earlier(**id) && self.unused(**id)).flat_map(|(id, f)| f.plan.lines.iter().map(move |l| Tip { of: *id, line: l.0, ..Default::default() }));
        let bent = self.part.steps.iter().filter(|s| is_curve(&s.does) && earlier(s.id) && self.shows_curve(s.id)).map(|s| Tip { of: s.id, ..Default::default() });
        for t in drawn.chain(bent) { if let Some(e) = self.tip_ends(&t) { for (k, q) in e.into_iter().enumerate() { take(q, &|| Some(Tip { last: k == 1, ..t.clone() })); } } }
        best.map(|b| (b.1, b.2))
    }
    /// The place on one of the three axes through a point that the pointer is close to, in whole steps from there.
    fn on_axis(&self, p: Pt, f: &Frame, o: Vec3) -> Option<(Vec3, [Vec3; 2])> {
        let to_us = self.eye().z;
        [f.x(), f.y(), f.z()].into_iter().filter_map(|d| {
            // the sheet through this axis that is seen best. An axis that points at the viewer is only a dot.
            let n = to_us - d * to_us.dot(d);
            if n.norm() < 0.2 { return None; }
            let (q, _) = self.on_flat(p, &Frame::new(o, n, d)?)?;
            let long = q.x.round();
            let off = (self.seen_at(o + d * q.x) - p).len();
            (off < 7.0 && long != 0.0 && long.abs() < 9000.0).then(|| (off, o + d * long, [o, o + d * (long * 1.25)]))
        }).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| (x.1, x.2))
    }
    /// Where the pointer means in space: a corner of the part or the end of a line, a place straight along an axis from the point before,
    /// a place on the skin of the part, or else level with the last point. With `of` a point that is there already moves, and stays at its height.
    pub fn stop_at(&self, p: Pt, free: bool, of: Option<usize>) -> Option<Place> {
        let c = self.open_curve(self.tool.as_ref()?.step)?;
        let f = self.frame(&c.on)?;
        if !free {
            if let Some((q, tie)) = self.end_near(p) { return Some(Place { at: f.to_local(q), tie, guide: None }); }
            let all = self.stops(c);
            // on a line that is there, the new point stands on it
            if c.how == Bow::Net && of.is_none() && let Some(q) = self.on_rod(p, c, free) { return Some(Place { at: f.to_local(q), tie: None, guide: None }); }
            let from = match of {
                None if c.how == Bow::Net => self.pen().and_then(|i| all.get(i)),
                Some(i) if c.how == Bow::Net => c.rods.iter().find_map(|r| if r.a as usize == i { Some(r.b) } else if r.b as usize == i { Some(r.a) } else { None }).and_then(|k| all.get(k as usize)),
                None => all.last(), Some(0) => all.get(1), Some(i) => all.get(i - 1),
            };
            if let Some((q, g)) = from.and_then(|o| self.on_axis(p, &f, *o)) { return Some(Place { at: f.to_local(q), tie: None, guide: Some(g) }); }
        }
        self.stop_level(p, free, of, c, &f).map(|at| Place { at, ..Default::default() })
    }
    fn stop_level(&self, p: Pt, free: bool, of: Option<usize>, c: &Curve, f: &Frame) -> Option<Vec3> {
        let step = |v: f64| if free { (v * 10.0).round() / 10.0 } else { v.round() };
        if of.is_none() && let Some(u) = self.under(p, false, false) && let Sel::Face(g) = &u.what {
            let q = f.to_local(u.at);
            let flat = self.frame(&On::Face(*g)).map(|h| f.dir_to_local(h.z()));
            // whole numbers along the face, and exactly on it
            return Some(match flat {
                Some(n) if n.x.abs() > 1.0 - 1e-9 => Vec3::new(q.x, step(q.y), step(q.z)), Some(n) if n.y.abs() > 1.0 - 1e-9 => Vec3::new(step(q.x), q.y, step(q.z)), Some(n) if n.z.abs() > 1.0 - 1e-9 => Vec3::new(step(q.x), step(q.y), q.z),
                _ => q,
            });
        }
        let f = *f;
        let all = self.stops(c);
        // one that is pulled over a corner or an axis on its way comes back to the height it had
        let had = self.tool.as_ref().and_then(|t| t.hit).filter(|_| of.is_some());
        let z = had.as_ref().or(of.and_then(|i| all.get(i))).or(if c.how == Bow::Net { self.pen().and_then(|i| all.get(i)) } else { None }).or(all.last()).map_or(0.0, |q| f.to_local(*q).z);
        let (q, _) = self.on_flat(p, &f.with_origin(f.origin() + f.z() * z))?;
        // near the edge of the horizon a pixel is a kilometre
        (q.x.abs().max(q.y.abs()) < 9000.0).then(|| Vec3::new(step(q.x), step(q.y), z))
    }
    /// The arrows of a curve: which number, where it stands, which way it goes, how fast, and where it begins.
    pub fn curve_grips(&self, _id: u32, c: &Curve, spot: Option<usize>) -> Vec<(Key, Vec3, Vec3, f64, Option<Vec3>)> {
        let Some(f) = self.frame(&c.on) else { return vec![] };
        let v = |n: &Num| self.vals.num(n).unwrap_or(0.0);
        match c.how {
            Bow::Helix => { let o = f.to_world(Vec3::new(v(&c.x), v(&c.y), 0.0)); let up = if c.flip { -f.z() } else { f.z() }; vec![(Key::new("h"), o + up * v(&c.h), up, 1.0, Some(o))] }
            Bow::Spiral | Bow::Formula => vec![],
            Bow::Through | Bow::Net => { let Some((i, p)) = spot.and_then(|i| Some((i, *self.stops(c).get(i)?))) else { return vec![] }; [("x", f.x()), ("y", f.y()), ("z", f.z())].map(|(k, d)| (Key(k, i as u32), p, d, 1.0, None)).to_vec() }
        }
    }
}

impl App {
    /// A click with a curve through points in hand: takes one that is there, or adds the next.
    pub fn stop_click(&mut self, p: Pt, m: Mods) {
        if self.tool().is_some_and(|t| t.id == "net") { self.net_click(p, m); return; }
        let Some(w) = self.work() else { return };
        let near = w.stop_near(p, w.tool.as_ref().and_then(|t| t.step));
        let next = if near.is_none() { w.stop_at(p, m.alt, None) } else { None };
        // on the first point again it closes
        let n = self.tool_step().map_or(0, |s| if let Does::Curve(c) = &s.does { if c.closed { 0 } else { c.stops.len() } } else { 0 });
        if near == Some(0) && n > 2 && self.tool().and_then(|t| t.was).is_none_or(|i| i + 1 == n) { self.alter_tool(|d| if let Does::Curve(c) = d { c.closed = true; }); }
        else if let Some(q) = next.clone() { self.alter_tool(|d| if let Does::Curve(c) = d { let mut s = Stop::default(); q.put(&mut s); c.stops.push(s); }); }
        let last = self.tool_step().map_or(0, |s| if let Does::Curve(c) = &s.does { c.stops.len() } else { 0 });
        if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.spot = near.or(if next.is_some() { last.checked_sub(1) } else { t.spot }); (t.next, t.hit) = (None, None); t.guides.clear(); }
        self.dirty = true;
    }
    /// One more point, a little further on, for those who type their numbers.
    pub fn stop_more(&mut self) {
        // where the last one holds on to something the next one still has its own place
        let held = self.work().zip(self.tool_step()).and_then(|(w, s)| if let Does::Curve(c) = &s.does && c.stops.last()?.tie.is_some() { Some(w.frame(&c.on)?.to_local(*w.stops(c).last()?)) } else { None });
        self.alter_tool(|d| if let Does::Curve(c) = d {
            if let Some(q) = held { c.stops.push(stop(q + Vec3::X * 10.0)); return; }
            let next = c.stops.last().map_or_else(Stop::default, |s| Stop { x: Num(ecad_say::plain!("{}+10", s.x.0)), y: s.y.clone(), z: s.z.clone(), ..Default::default() });
            let next = Stop { x: next.x.0.strip_suffix("+10").and_then(|x| x.parse::<f64>().ok()).map_or(next.x.clone(), |x| whole(x + 10.0)), ..next };
            c.stops.push(next);
        });
        let n = self.tool_step().map_or(0, |s| if let Does::Curve(c) = &s.does { c.stops.len() } else { 0 });
        if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.spot = n.checked_sub(1); }
    }
    /// The point in hand no longer holds on to anything and stays where it is.
    pub fn stop_free(&mut self, i: usize) {
        let at = self.work().zip(self.tool_step()).and_then(|(w, s)| if let Does::Curve(c) = &s.does { Some(w.frame(&c.on)?.to_local(*w.stops(c).get(i)?)) } else { None });
        if let Some(at) = at { self.alter_tool(|d| if let Does::Curve(c) = d && let Some(s) = c.stops.get_mut(i) { Place { at, ..Default::default() }.put(s); }); }
    }
    /// What a sum of a formula says. The curve follows with every key.
    pub fn write_law(&mut self, i: usize, s: &str) {
        self.alter_tool(|d| if let Does::Curve(c) = d { *[&mut c.fx, &mut c.fy, &mut c.fz][i] = Num(s.into()); });
        self.dirty = true;
    }
    /// One of the ready formulas.
    pub fn take_law(&mut self, i: usize) {
        let (_, _, [x, y, z], [a, b]) = LAWS[i];
        self.alter_tool(|d| if let Does::Curve(c) = d { (c.fx, c.fy, c.fz, c.low, c.high) = (x.into(), y.into(), z.into(), a.into(), b.into()); });
        self.focus = None;
        self.dirty = true;
    }
    pub fn laws_menu(&mut self) {
        let l = LAWS.iter().enumerate().map(|(i, l)| entry(None, l.0.clone(), act(move |a: &mut App| a.take_law(i))).value(l.1.clone())).collect();
        self.open_menu(To::Key(key("laws")), Side::BelowEnd, l);
    }
    /// What can stand in a sum: what runs, the parameters, and what it can work out.
    pub fn law_menu(&mut self, i: usize) {
        let Some(w) = self.work() else { return };
        let put = |s: String| act(move |a: &mut App| { a.insert = Some((law_key(i), s.clone())); a.dirty = true; });
        let mut l = vec![entry(None, Said::same(RUNS), put(RUNS.into())).value(say!("runs along the curve"))];
        for p in &w.part.params { l.push(entry(None, Said::name(p.id.clone()), put(p.id.clone())).value(w.vals.get(&p.id).map_or(Said::default(), |v| Said::measure(fmt(v, 2))))); }
        l.push(divider());
        for (f, say) in [("sin", say!("angles in degrees")), ("cos", Said::default()), ("sqrt", say!("root")), ("abs", say!("without its sign")), ("exp", say!("e to the power of")), ("ln", say!("natural logarithm"))] { l.push(entry(None, Said::name(ecad_say::plain!("{f}( )")), put(ecad_say::plain!("{f}("))).value(say)); }
        l.push(entry(None, Said::same("pi"), put("pi".into())).value(Said::measure("3.1416")));
        self.open_menu(To::Key(key(("law more", i))), Side::BelowEnd, l);
    }
    /// Another kind of curve, with the numbers it had.
    pub fn bend_as(&mut self, how: Bow) {
        let q = how.clone();
        self.alter_tool(|d| if let Does::Curve(c) = d { c.how = q; });
        let t = self.t;
        if let Some(w) = self.work_mut() { if let Some(x) = &mut w.tool { x.slot = Some(if matches!(how, Bow::Through | Bow::Net) { crate::tools::Slot::Stops } else { crate::tools::Slot::On }); x.spot = None; x.next = None; } w.paint(t, false); }
    }
    /// What a sweep leads along its way.
    pub fn sweep_what(&mut self, wire: bool, tube: bool) {
        let d = self.work().zip(self.tool_step()).map(|(w, s)| if let Does::Sweep(e) = &s.does { e.wire.clone().unwrap_or_else(|| w.wire_for(e.along)) } else { Num::from(2.0) });
        let v = self.work().zip(d.as_ref()).and_then(|(w, d)| w.vals.num(d).ok()).unwrap_or(2.0);
        self.alter_tool(|x| if let Does::Sweep(e) = x {
            e.wire = if wire { d } else { None };
            e.wall = if wire && tube { e.wall.take().or(Some(whole((v / 8.0 * 10.0).round().max(1.0) / 10.0))) } else { None };
        });
        if let Some(k) = self.tool_step().and_then(|s| crate::tools::next_slot(&s.does, None)) { self.set_slot(k); }
    }
}

