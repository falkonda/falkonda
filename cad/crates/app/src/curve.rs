//! Curves in space at the desk: a helix, a spiral, or a line through points that are clicked and dragged; and what is led along them.
use crate::app::App;
use crate::kit::{act, divider, entry, fmt};
use crate::tools::whole;
use crate::work::{Sel, Work};
use app_doc::Key;
use app_doc::steps::*;
use app_ui::el::{Mods, Side, To, key};
use app_ui::geom::Pt;
use kern_math::Vec3;

/// Formulas to begin with: the name, what it is good for, the sums, and from where to where `t` runs.
pub const LAWS: [(&str, &str, [&str; 3], [&str; 2]); 6] = [
    ("Wave", "a sine", ["t / 5", "10 * sin(2 * t)", "0"], ["0", "360"]),
    ("Coil around a ring", "a spring that closes", ["(30 + 5*cos(12*t)) * cos(t)", "(30 + 5*cos(12*t)) * sin(t)", "5 * sin(12*t)"], ["0", "360"]),
    ("Tooth flank", "the involute of a circle", ["20 * (cos(t) + t*pi/180 * sin(t))", "20 * (sin(t) - t*pi/180 * cos(t))", "0"], ["0", "60"]),
    ("Rolling wheel", "a cycloid", ["10 * (t*pi/180 - sin(t))", "10 * (1 - cos(t))", "0"], ["0", "360"]),
    ("Mirror dish", "a parabola", ["t", "t^2 / 40", "0"], ["-30", "30"]),
    ("Hanging chain", "a catenary", ["t", "20 * (cosh(t/20) - 1)", "0"], ["-30", "30"]),
];
pub fn law_key(i: usize) -> u64 { key(("law", i)) }

/// A point of a curve, with its numbers written out.
pub fn stop(p: Vec3) -> Stop { Stop { x: whole(p.x), y: whole(p.y), z: whole(p.z) } }

impl Work {
    /// Curves in space that nothing goes along yet, the newest first.
    pub fn free_curves(&self) -> Vec<u32> { self.part.steps.iter().take(self.part.now).rev().filter(|s| matches!(s.does, Does::Curve(_)) && self.part.users(s.id).is_empty()).map(|s| s.id).collect() }
    /// Whether the line of a curve shows: until something goes along it, and whenever it matters.
    pub fn shows_curve(&self, id: u32) -> bool {
        let own = self.tool.as_ref().and_then(|t| t.step);
        self.part.users(id).is_empty() || own == Some(id) || self.hot_step == Some(id) || self.sel.iter().any(|p| matches!(p.what, Sel::Step(k) if k == id)) || own.and_then(|k| self.part.step(k)).is_some_and(|s| s.uses().contains(&id))
    }
    /// A wire that fits a curve: thin enough to stay clear of itself.
    pub fn wire_for(&self, id: u32) -> Num {
        let v = |n: &Num| self.vals.num(n).unwrap_or(0.0);
        let d = match self.part.step(id).map(|s| &s.does) {
            Some(Does::Curve(c)) => match c.how {
                Bow::Helix => (if c.counted { v(&c.h) / v(&c.n).max(1e-3) } else { v(&c.pitch) }).min(v(&c.d).min(c.d2.as_ref().map_or(f64::INFINITY, v))) * 0.4,
                Bow::Spiral => v(&c.pitch).min(v(&c.d)) * 0.4,
                Bow::Through | Bow::Formula => self.trails(id).map_or(2.0, |l| {
                    let long = l.iter().flat_map(|l| l.1.windows(2)).map(|p| p[0].dist(p[1])).sum::<f64>();
                    // and it has to get round the tightest bend. A corner is no bend.
                    let bend = |p: &[Vec3]| { let (u, v) = (p[1] - p[0], p[2] - p[1]); let w = u.angle(v); if w > 1e-6 && w < 0.5 { (u.norm() + v.norm()) / 2.0 / w } else { f64::INFINITY } };
                    l.iter().flat_map(|l| l.1.windows(3)).map(bend).fold(long / 25.0, f64::min)
                }),
            },
            _ => 2.0,
        };
        let d = d.clamp(0.1, 20.0);
        whole(if d < 1.0 { (d * 10.0).round() / 10.0 } else { (d * 2.0).round() / 2.0 })
    }
    /// The sketch of a sweep does not lie where its way begins, so it has to be put there.
    pub fn lies_off(&self, e: &Sweep) -> bool {
        if e.wire.is_some() || !e.edges.is_empty() || !matches!(self.part.step(e.along).map(|s| &s.does), Some(Does::Curve(_))) { return false; }
        let Some(b) = &self.built else { return false };
        let (Some(f), Some(p)) = (b.flats.get(&e.of), b.trails.get(&e.along).and_then(|l| l.first()).map(|l| &l.1)) else { return false };
        let (Some(a), Some(z)) = (p.first(), p.get(1)) else { return false };
        f.frame.to_local(*a).z.abs() > 1e-4 || (*z - *a).normalized().is_none_or(|d| d.dot(f.frame.z()).abs() < 0.85)
    }

    /// The points of a curve in space.
    pub fn stops(&self, c: &Curve) -> Vec<Vec3> {
        let Some(f) = self.frame(&c.on) else { return vec![] };
        let v = |n: &Num| self.vals.num(n).unwrap_or(0.0);
        c.stops.iter().map(|s| f.to_world(Vec3::new(v(&s.x), v(&s.y), v(&s.z)))).collect()
    }
    /// With nothing else to go by, the plane shows on which points are clicked.
    pub fn stops_on(&self) -> Option<On> {
        let t = self.tool.as_ref().filter(|t| t.slot == Some(crate::tools::Slot::Stops) && self.shown.is_empty())?;
        self.open_curve(t.step).map(|c| c.on.clone()).filter(|o| !matches!(o, On::Face(_)))
    }
    fn open_curve(&self, step: Option<u32>) -> Option<&Curve> { if let Does::Curve(c) = &self.part.step(step?)?.does { (c.how == Bow::Through).then_some(c) } else { None } }
    pub fn stop_near(&self, p: Pt, step: Option<u32>) -> Option<usize> {
        self.stops(self.open_curve(step)?).into_iter().enumerate().map(|(i, q)| ((self.seen_at(q) - p).len(), i)).filter(|x| x.0 < 11.0).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
    }
    /// Where the pointer means in space, as the plane of the curve sees it: a corner of the part, a place on its skin, or else level with
    /// the last point. With `of` a point that is there already moves, and stays at its height.
    pub fn stop_at(&self, p: Pt, free: bool, of: Option<usize>) -> Option<Vec3> {
        let c = self.open_curve(self.tool.as_ref()?.step)?;
        let f = self.frame(&c.on)?;
        let ends = self.shown.iter().filter(|_| !free).flat_map(|s| s.seen.mesh.edges.iter().filter(|e| e.sharp)).flat_map(|e| e.pts.first().into_iter().chain(e.pts.last()));
        let eye = self.eye();
        let corner = ends.map(|q| ((self.seen_at(*q) - p).len(), *q)).filter(|q| q.0 < 9.0 && self.scene.clear(&eye, q.1)).min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, q)) = corner { return Some(f.to_local(q)); }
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
        let all = self.stops(c);
        let z = of.and_then(|i| all.get(i)).or(all.last()).map_or(0.0, |q| f.to_local(*q).z);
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
            Bow::Through => { let Some((i, p)) = spot.and_then(|i| Some((i, *self.stops(c).get(i)?))) else { return vec![] }; [("x", f.x()), ("y", f.y()), ("z", f.z())].map(|(k, d)| (Key(k, i as u32), p, d, 1.0, None)).to_vec() }
        }
    }
}

impl App {
    /// A click with a curve through points in hand: takes one that is there, or adds the next.
    pub fn stop_click(&mut self, p: Pt, m: Mods) {
        let Some(w) = self.work() else { return };
        let near = w.stop_near(p, w.tool.as_ref().and_then(|t| t.step));
        let next = if near.is_none() { w.stop_at(p, m.alt, None) } else { None };
        // on the first point again it closes
        let n = self.tool_step().map_or(0, |s| if let Does::Curve(c) = &s.does { if c.closed { 0 } else { c.stops.len() } } else { 0 });
        if near == Some(0) && n > 2 && self.tool().and_then(|t| t.was).is_none_or(|i| i + 1 == n) { self.alter_tool(|d| if let Does::Curve(c) = d { c.closed = true; }); }
        else if let Some(q) = next { self.alter_tool(|d| if let Does::Curve(c) = d { c.stops.push(stop(q)); }); }
        let last = self.tool_step().map_or(0, |s| if let Does::Curve(c) = &s.does { c.stops.len() } else { 0 });
        if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.spot = near.or(if next.is_some() { last.checked_sub(1) } else { t.spot }); t.next = None; }
        self.dirty = true;
    }
    /// One more point, a little further on, for those who type their numbers.
    pub fn stop_more(&mut self) {
        self.alter_tool(|d| if let Does::Curve(c) = d {
            let next = c.stops.last().map_or_else(Stop::default, |s| Stop { x: Num(format!("{}+10", s.x.0)), ..s.clone() });
            let next = Stop { x: next.x.0.strip_suffix("+10").and_then(|x| x.parse::<f64>().ok()).map_or(next.x.clone(), |x| whole(x + 10.0)), ..next };
            c.stops.push(next);
        });
        let n = self.tool_step().map_or(0, |s| if let Does::Curve(c) = &s.does { c.stops.len() } else { 0 });
        if let Some(t) = self.work_mut().and_then(|w| w.tool.as_mut()) { t.spot = n.checked_sub(1); }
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
        let l = LAWS.iter().enumerate().map(|(i, l)| entry(None, l.0, act(move |a: &mut App| a.take_law(i))).value(l.1)).collect();
        self.open_menu(To::Key(key("laws")), Side::BelowEnd, l);
    }
    /// What can stand in a sum: what runs, the parameters, and what it can work out.
    pub fn law_menu(&mut self, i: usize) {
        let Some(w) = self.work() else { return };
        let put = |s: String| act(move |a: &mut App| { a.insert = Some((law_key(i), s.clone())); a.dirty = true; });
        let mut l = vec![entry(None, RUNS, put(RUNS.into())).value("runs along the curve")];
        for p in &w.part.params { l.push(entry(None, &p.id, put(p.id.clone())).value(w.vals.get(&p.id).map_or(String::new(), |v| fmt(v, 2)))); }
        l.push(divider());
        for (f, say) in [("sin", "angles in degrees"), ("cos", ""), ("sqrt", "root"), ("abs", "without its sign"), ("exp", "e to the power of"), ("ln", "natural logarithm")] { l.push(entry(None, format!("{f}( )"), put(format!("{f}("))).value(say)); }
        l.push(entry(None, "pi", put("pi".into())).value("3.1416"));
        self.open_menu(To::Key(key(("law more", i))), Side::BelowEnd, l);
    }
    /// Another kind of curve, with the numbers it had.
    pub fn bend_as(&mut self, how: Bow) {
        let q = how.clone();
        self.alter_tool(|d| if let Does::Curve(c) = d { c.how = q; });
        let t = self.t;
        if let Some(w) = self.work_mut() { if let Some(x) = &mut w.tool { x.slot = Some(if how == Bow::Through { crate::tools::Slot::Stops } else { crate::tools::Slot::On }); x.spot = None; x.next = None; } w.paint(t, false); }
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

