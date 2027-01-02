//! The page that asks whether a part can be made: printed, milled, bent from a sheet or moulded. It looks at the part as it is now, tells what
//! stands in the way and why, shows it in colours, and mends what it can with a step of the part. Nothing of the page is saved.
use ecad_say::{Said, say};
use crate::app::App;
use crate::kit::{fmt, wide};
use crate::trial::Mood;
use crate::work::{Sel, Work};
use app_doc::names::{Body as Name, Face};
use app_doc::steps::{Does, Draft, Num, On, Round, Shell};
use app_doc::tables::{Group, material};
use app_make::{Fix, Grade, Look, Point, RESINS, Reached, Resin, See, Shown, Stuff, Verdict, Way, mill, mould, print, resin, see, sheet};
use app_stage::Mode;
use app_ui::el::{Phase, Raw};
use app_ui::geom::{Color, Pt};
use kern_math::Vec3;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// What was found out about one shape. It stays while the page is open.
struct Seen { mesh: u64, look: Arc<Look> }
struct Run { /** None: the shape itself is looked at. */ way: Option<Way>, key: String, stop: Arc<AtomicBool> }
/// A repair that was just made: the step that is new or was changed, and what is said once it works.
struct Mended { step: u32, say: Said }

pub struct Page {
    pub work: u32,
    /// The way that is looked at, if one was chosen, and which body.
    way: Option<Way>, pub body: Option<Name>,
    /// Which point of the list is shown, and which colours.
    pub pick: Option<usize>, pub see: See,
    pub resin: Option<&'static str>, /** Along which axis the mould opens, if that was chosen. */ pub pull: Option<Vec3>,
    seen: Option<Seen>, said: Vec<(Way, String, Arc<Verdict>)>, no: Option<Said>,
    run: Option<Run>, mended: Option<Mended>,
    /// What the stage shows, and for what.
    pub on: Option<Arc<Shown>>, on_key: String,
    /// The words for what is under the pointer.
    pub read: Option<Said>,
}
impl Page {
    pub fn verdict(&self, way: Way) -> Option<&Arc<Verdict>> { self.said.iter().find(|s| s.0 == way).map(|s| &s.2) }
    pub fn look(&self) -> Option<&Arc<Look>> { self.seen.as_ref().map(|s| &s.look) }
    pub fn fault(&self) -> Option<&Said> { self.no.as_ref() }
    pub fn point(&self, way: Way) -> Option<&Point> { self.verdict(way)?.points.get(self.pick?) }
    pub fn chosen(&self) -> bool { self.way.is_some() }
}
pub fn mood(g: Grade) -> Mood { match g { Grade::Bad => Mood::Bad, Grade::Warn => Mood::Warn, Grade::Good => Mood::Good } }

/// What stands for all that decides about a way of making it.
struct Asks { body: Name, at: usize, mesh: u64, group: Group, metal: Option<app_engine::metal::Metal>, resin: &'static Resin, pull: Option<Vec3>, printer: &'static app_print::Printer, filament: &'static app_print::Filament, set: app_print::Settings }
impl Asks {
    fn key(&self, way: Way) -> String {
        match way {
            Way::Mill => format!("{} {}", self.mesh, self.stuff().name()),
            Way::Sheet => format!("{} {:?} {:?}", self.mesh, self.group, self.metal),
            Way::Mould => format!("{} {} {:?}", self.mesh, self.resin.id, self.pull),
            Way::Print => format!("{} {} {} {:?}", self.mesh, self.printer.id, self.filament.id, self.set),
        }
    }
    fn stuff(&self) -> Stuff { if self.group.metal() { Stuff::Metal } else { Stuff::Plastic } }
}
/// The plastic for a mould that is the same as the material of the part.
fn resin_of(m: &str) -> &'static Resin {
    resin(match m { "pp" => "pp", "pc" | "pcm" => "pc", "pa6" | "pa12" => "pa", "pom" => "pom", "hdpe" => "pe", "pmma" => "pmma", _ => "abs" })
}
fn asks(a: &App, w: &Work, p: &Page) -> Option<Asks> {
    let solid = |i: &usize| !w.shown[*i].solid.body.sheet && w.shown[*i].solid.body.mesh().is_none() && !w.part.look(w.shown[*i].solid.id).hide;
    let size = |i: usize| { let s = w.shown[i].seen.mesh.bounds.size(); s.x * s.y * s.z };
    let at = p.body.and_then(|b| (0..w.shown.len()).find(|i| w.shown[*i].solid.id == b)).filter(solid).or_else(|| (0..w.shown.len()).filter(solid).max_by(|a, b| size(*a).total_cmp(&size(*b))))?;
    let s = &w.shown[at];
    let m = material(w.part.material_of(s.solid.id));
    let (printer, filament) = (a.printer(), a.filament());
    Some(Asks { body: s.solid.id, at, mesh: s.seen.mesh.id, group: m.group, metal: w.metal_of(s.solid.id), resin: p.resin.map_or_else(|| resin_of(m.id), resin), pull: p.pull, printer, filament, set: crate::print::settings(&w.part.print, printer, filament) })
}
fn judge(way: Way, q: &Asks, body: &kern_occt::Body, whole: &app_stage::Mesh, look: &Look, stop: &Arc<AtomicBool>) -> Option<Verdict> {
    match way {
        Way::Mill => Some(mill(&mut look.clone(), q.stuff())),
        Way::Mould => Some(mould(&mut look.clone(), q.resin, q.pull)),
        Way::Sheet => Some(sheet(body, look, q.group.metal().then_some(q.group), q.metal.clone())),
        Way::Print => print(look, whole, q.printer, q.filament, &q.set, &app_print::Watch { stop: stop.clone(), ..Default::default() }),
    }
}

/// The button of a repair and what it does to the part, or nothing if there is no number for it here.
pub enum Mend { Step(Does, Said), Number(u32, &'static str, f64), Print(app_print::Fix) }
/// How a repair is done in this part.
pub fn mend(w: &Work, body: Name, f: &Fix) -> Option<(Said, Mend)> {
    let s = w.shown.iter().find(|s| s.solid.id == body)?;
    let face = |i: usize| s.solid.faces.get(i).copied();
    let plain = |n: &Num| n.0.trim().parse::<f64>().is_ok();
    let step = |i: usize| w.part.step(face(i)?.step);
    let mm = app_make::mm;
    Some(match f {
        Fix::Fillet { edges, r } => {
            let at: Vec<_> = edges.iter().filter_map(|e| app_engine::pick_edge(&s.solid, *e)).collect();
            if at.is_empty() { return None; }
            (if at.len() == 1 { say!("Fillet it with {}", mm(*r)) } else { say!("Fillet them with {}", mm(*r)) }, Mend::Step(Does::Round(Round { at, r: (*r).into(), ..Default::default() }), say!("The corners are filleted")))
        }
        Fix::Draft { faces, deg, from, .. } => {
            // the flat face looks away from the pull, so what gets narrower along the pull gets wider along the face
            let [along, against] = faces;
            let l: Vec<Face> = along.iter().filter_map(|i| face(*i)).collect();
            let other: Vec<Face> = against.iter().filter_map(|i| face(*i)).collect();
            let from = On::Face(face(*from)?);
            // the larger half first, the page then offers the rest
            let (faces, angle) = if l.is_empty() { (other, *deg) } else { (l, -*deg) };
            if faces.is_empty() { return None; }
            (if along.len() + against.len() == 1 { say!("Lean it by {}°", fmt(*deg, 1)) } else { say!("Lean them by {}°", fmt(*deg, 1)) }, Mend::Step(Does::Draft(Draft { faces, from, angle: angle.into() }), say!("The sides lean now")))
        }
        Fix::Shell { open, t } => (say!("Hollow it out, walls of {}", mm(*t)), Mend::Step(Does::Shell(Shell { open: vec![face(*open)?], t: (*t).into() }), say!("It is hollow now"))),
        Fix::Wall { faces, t } => {
            let (id, k) = faces.iter().find_map(|i| { let s = step(*i)?; match &s.does { Does::Shell(q) if plain(&q.t) => Some((s.id, "t")), Does::Thicken(q) if plain(&q.t) => Some((s.id, "t")), Does::Rib(q) if plain(&q.t) => Some((s.id, "t")), _ => None } })?;
            (say!("Make it {} thick", mm(*t)), Mend::Number(id, k, *t))
        }
        Fix::Radius { faces, r } => {
            let id = faces.iter().find_map(|i| { let s = step(*i)?; matches!(&s.does, Does::Round(q) if plain(&q.r)).then_some(s.id) });
            let id = id.or_else(|| w.rule_of(body).filter(|id| w.part.step(*id).is_some_and(|s| matches!(&s.does, Does::Plate(q) if plain(&q.rule.r)))))?;
            (say!("Make the radius {}", mm(*r)), Mend::Number(id, "r", *r))
        }
        Fix::Print(f) => (f.say(), Mend::Print(f.clone())),
    })
}
/// The second half of a draft, for the sides that lean the other way.
fn other_half(w: &Work, body: Name, f: &Fix) -> Option<Does> {
    let Fix::Draft { faces: [a, b], deg, from, .. } = f else { return None };
    if a.is_empty() || b.is_empty() { return None; }
    let s = w.shown.iter().find(|s| s.solid.id == body)?;
    let face = |i: &usize| s.solid.faces.get(*i).copied();
    Some(Does::Draft(Draft { faces: b.iter().filter_map(face).collect(), from: On::Face(face(from)?), angle: (*deg).into() }))
}

/// Everything the page says, as text.
pub fn report(a: &App) -> Result<String, String> {
    let w = a.work().ok_or(ecad_say::code("no part is open"))?;
    let p = fresh(w.id, None);
    let q = asks(a, w, &p).ok_or(ecad_say::code("there is nothing solid in it"))?;
    let s = &w.shown[q.at];
    let stop = Arc::new(AtomicBool::new(false));
    let look = Look::new(&s.solid.body, &[], &stop)?.ok_or("stopped")?;
    let mut out = vec![numbers(&look).iter().map(|(k, v)| format!("{}: {}", k.english(), v.english())).collect::<Vec<_>>().join("\n")];
    for way in Way::ALL {
        let Some(v) = judge(way, &q, &s.solid.body, &s.seen.mesh, &look, &stop) else { continue };
        let mut t = format!("{}: {}", way.name(), v.sum().english());
        for (k, s) in &v.facts { t += &format!("\n  {}: {}", k.english(), s.english()); }
        for p in &v.points { t += &format!("\n  {} {}{}{}", match p.grade { Grade::Bad => "no:  ", Grade::Warn => "look:", Grade::Good => "good:" }, p.say.english(), p.at.filter(|_| p.grade != Grade::Good).map_or(String::new(), |p| ecad_say::plain!(" (at {}, {}, {})", fmt(p.x, 1), fmt(p.y, 1), fmt(p.z, 1))), if p.why.is_empty() { String::new() } else { format!(". {}", p.why.english()) }); }
        out.push(t);
    }
    Ok(out.join("\n\n"))
}
/// What was measured on the shape, whichever way it is made.
pub fn numbers(l: &Look) -> Vec<(Said, Said)> {
    let mut v = vec![];
    if let Some(t) = &l.thin { v.push((say!("Thinnest wall"), Said::measure(app_make::mm(t.t)))); }
    if let Some(r) = l.nooks.iter().map(|n| n.r).reduce(f64::min) { v.push((say!("Smallest inner fillet"), Said::measure(app_make::mm(r)))); }
    if let Some(r) = l.bores.iter().map(|n| n.r).reduce(f64::min) { v.push((say!("Smallest hole"), Said::measure(app_make::mm(2.0 * r)))); }
    v.push((say!("Surface area"), Said::measure(format!("{} cm²", wide(l.whole / 100.0)))));
    v
}
fn fresh(work: u32, body: Option<Name>) -> Page { Page { work, way: None, body, pick: None, see: See::Points, resin: None, pull: None, seen: None, said: vec![], no: None, run: None, mended: None, on: None, on_key: String::new(), read: None } }

impl App {
    /// The page, if it is open for the part that shows.
    pub fn makes(&self) -> Option<&Page> { self.make.as_ref().filter(|p| self.here == Some(p.work)) }
    /// The way that is looked at: the chosen one, else the one that goes with the material and the shape.
    pub fn make_way(&self) -> Way {
        let (Some(p), Some(w)) = (self.makes(), self.work()) else { return Way::Print };
        if let Some(q) = p.way { return q; }
        let Some(q) = asks(self, w, p) else { return Way::Print };
        if q.metal.is_some() { return Way::Sheet; }
        if q.group == Group::Plastic { return Way::Mould; }
        if !q.group.metal() { return Way::Print; }
        // a metal plate is cut out of a sheet, everything else is milled
        if p.verdict(Way::Sheet).is_some_and(|v| v.grade() != Grade::Bad) { Way::Sheet } else { Way::Mill }
    }
    /// Which body the page is about.
    pub fn make_body(&self) -> Option<Name> { Some(asks(self, self.work()?, self.makes()?)?.body) }
    pub fn make_resin(&self) -> &'static Resin { self.work().zip(self.makes()).and_then(|(w, p)| asks(self, w, p)).map_or(&RESINS[0], |q| q.resin) }

    pub fn open_make(&mut self) {
        if self.makes().is_some() { self.close_make(); return; }
        self.leave_open();
        if self.tool().is_some() { self.leave_tool(true); }
        (self.menu, self.ring, self.find, self.sheet, self.export) = (None, None, None, None, None);
        self.dirty = true;
        if self.work().is_none() { self.tell(say!("Open a part first"), None); return; }
        if self.work().is_some_and(|w| w.asm.is_some()) { self.tell(say!("Open one of its parts first: this looks at one part at a time"), None); return; }
        self.show_table(false);
        self.close_picture();
        self.close_paper();
        self.close_flat();
        self.close_print();
        self.close_mill();
        self.close_nest();
        self.close_differ();
        self.close_trial();
        self.close_make();
        self.close_norms();
        self.close_wear();
        self.close_stock();
        let t = self.t;
        let Some(w) = self.work_mut() else { return };
        if w.shown.iter().all(|s| w.part.look(s.solid.id).hide || s.solid.body.sheet) { self.tell(say!("There is nothing solid to look at yet"), None); return; }
        w.film = None;
        let body = w.one().and_then(|p| w.body_of(&p.what));
        w.sel.clear();
        w.scene.mode = Mode::Normal;
        w.paint(t, true);
        self.make = Some(fresh(w.id, body));
        (self.left, self.right) = (true, true);
        self.sized();
        self.make_tick();
    }
    pub fn close_make(&mut self) {
        // whoever closes this one wants the part itself
        self.close_cloth();
        let Some(p) = self.make.take() else { return };
        if let Some(r) = &p.run { r.stop.store(true, Ordering::Relaxed); }
        self.dirty = true;
        let t = self.t;
        if let Some(w) = self.works.iter_mut().find(|w| w.id == p.work) { w.sel.clear(); w.marks.clear(); w.dress(t); w.paint(t, true); w.moved = true; }
    }

    // ---- choosing ----
    pub fn make_as(&mut self, way: Way) { if let Some(p) = &mut self.make { (p.way, p.pick, p.read) = (Some(way), None, None); if p.see == See::Reach && way == Way::Sheet { p.see = See::Points; } } self.make_marks(); }
    pub fn make_of(&mut self, id: &'static str) { if let Some(p) = &mut self.make { (p.resin, p.pick) = (Some(id), None); } self.make_marks(); }
    pub fn make_pull(&mut self, d: Option<Vec3>) { if let Some(p) = &mut self.make { (p.pull, p.pick) = (d, None); } self.make_marks(); }
    pub fn make_which(&mut self, b: Name) { if let Some(p) = &mut self.make { (p.body, p.pick) = (Some(b), None); } self.make_marks(); }
    pub fn make_see(&mut self, s: See) { if let Some(p) = &mut self.make { (p.see, p.read) = (s, None); } self.make_marks(); }
    /// Shows one of the points on the part, or none.
    pub fn make_point(&mut self, i: Option<usize>) {
        let way = self.make_way();
        let Some(p) = &mut self.make else { return };
        p.pick = i;
        let spot = p.point(way).and_then(|q| { let at = q.at?; let l = p.look()?; let t = (0..l.mid.len()).min_by(|a, b| l.mid[*a].dist(at).total_cmp(&l.mid[*b].dist(at)))?; Some((at, l.out[t], l.clone(), q.faces.clone())) });
        if i.is_some() { p.see = See::Points; }
        self.make_marks();
        let Some((at, out, look, faces)) = spot else { return };
        let (now, ms) = (self.clock, self.flight());
        let Some(w) = self.work_mut() else { return };
        // close enough to see it, and as much of the part around it as is needed to know where it is
        let far = look.of(&faces).map(|t| look.mid[t].dist(at)).fold(0.0, f64::max).max(look.long() * 0.12);
        let c = w.scene.cam;
        let d = look.sight(at, out, c.eye(1.0, 1.0, w.bounds()).z);
        let (yaw, pitch) = c.facing(d);
        let mut to = w.best(yaw, pitch, c.fov);
        (to.t, to.h) = (at, to.h.min(far * 3.2));
        w.fly(to, now, ms);
        w.own_view = false;
    }
    /// Mends a point with a step of the part. If the shape does not take it, the part is put back.
    pub fn make_mend(&mut self, i: usize) {
        let way = self.make_way();
        let Some((f, body)) = self.makes().and_then(|p| p.verdict(way)?.points.get(i)?.fix.clone()).zip(self.make_body()) else { return };
        let Some(w) = self.work() else { return };
        let Some((_, m)) = mend(w, body, &f) else { return };
        let more = other_half(w, body, &f);
        let done = match m {
            Mend::Print(f) => { self.print_fix(f); if let Some(p) = &mut self.make { p.pick = None; } self.tell_done(say!("Done. The page for printing uses it too")); return; }
            Mend::Step(does, say) => self.edit(|p| { let id = p.add(does); let id = if let Some(q) = more { p.add(q) } else { id }; Ok(id) }).map(|step| Mended { step, say }),
            Mend::Number(id, k, v) => self.edit(|p| {
                let s = p.step_mut(id).ok_or(say!("The step is gone"))?;
                match &mut s.does { Does::Shell(q) => q.t = v.into(), Does::Thicken(q) => q.t = v.into(), Does::Rib(q) => q.t = v.into(), Does::Round(q) => q.r = v.into(), Does::Plate(q) => if k == "r" { q.rule.r = v.into() }, _ => {} }
                Ok(Mended { step: id, say: say!("{} is {} now", s.name, app_make::mm(v)) })
            }),
        };
        match done { Ok(m) => if let Some(p) = &mut self.make { (p.mended, p.pick) = (Some(m), None); }, Err(e) => self.tell(&e, None) }
        self.make_marks();
    }

    // ---- the pointer and the keys ----
    /// Clicks on the part. True if nothing else may happen with it.
    pub fn make_on_stage(&mut self, r: &Raw) -> bool {
        if self.makes().is_none() || self.tool().is_some() { return false; }
        match r {
            Raw::Move(p, _) => { self.make_hover(*p); true }
            Raw::Up(d) if d.phase != Phase::Stop && self.grab.is_some_and(|g| !g.moved && !g.tool) => {
                self.grab = None;
                if d.button != 0 { self.still = true; return true; }
                let way = self.make_way();
                let on = self.work().and_then(|w| w.under(d.at, false, false)).and_then(|u| Some((u.body, u.face?)));
                let mine = self.work().zip(self.makes()).and_then(|(w, p)| asks(self, w, p)).map(|q| q.at);
                if let (Some((b, _)), Some(m)) = (on, mine) && b != m { if let Some(id) = self.work().map(|w| w.shown[b].solid.id) { self.make_which(id); } return true; }
                // a click on what has a point tells about it, one more goes to the next one
                let Some(p) = self.makes() else { return true };
                let l: Vec<usize> = on.zip(p.verdict(way)).map_or(vec![], |((_, f), v)| v.points.iter().enumerate().filter(|(_, q)| q.grade != Grade::Good && (q.faces.contains(&f) || q.edges.iter().any(|e| p.look().is_some_and(|l| l.edges[*e].faces.contains(&f))))).map(|q| q.0).collect());
                let next = match p.pick.and_then(|i| l.iter().position(|k| *k == i)) { Some(k) if k + 1 < l.len() => Some(l[k + 1]), Some(_) => None, None => l.first().copied() };
                if let Some(p) = &mut self.make { p.pick = next; if next.is_some() { p.see = See::Points; } }
                self.make_marks();
                true
            }
            _ => false,
        }
    }
    fn make_hover(&mut self, at: Pt) {
        self.at = Some(at);
        self.still = true;
        let (t, way) = (self.t, self.make_way());
        let mine = self.work().zip(self.makes()).and_then(|(w, p)| asks(self, w, p)).map(|q| q.at);
        let Some(w) = self.work_mut() else { return };
        if w.flight.is_some() { return; }
        let now = w.under(at, false, false);
        let key = |u: &Option<crate::work::Under>| u.as_ref().map(|u| (u.body, u.face));
        let other = key(&w.hot) != key(&now);
        let spot = now.as_ref().filter(|u| Some(u.body) == mine).and_then(|u| Some((u.at, u.face?)));
        w.hot = now;
        if other { w.paint(t, false); }
        let Some(p) = &mut self.make else { return };
        let read = spot.and_then(|(q, f)| {
            let (s, l) = (p.on.as_ref()?, &p.seen.as_ref()?.look);
            let i = s.under(l, f, q)?;
            match p.see {
                See::Points => { let v = p.said.iter().find(|s| s.0 == way)?; v.2.points.iter().find(|q| q.grade != Grade::Good && q.faces.contains(&f)).map(|q| q.say.clone()) }
                See::Walls => s.mm[i].map(|v| say!("{} thick", app_make::mm(v))),
                See::Rounds => s.mm[i].map(|v| say!("Radius {}", app_make::mm(v))),
                See::Reach => Some(Said::known(s.reached[i].name(way))),
            }
        });
        if other || read != p.read { p.read = read; self.still = false; }
    }
    /// Keys on this page. `None`: it is a key as everywhere.
    pub fn make_key(&mut self, k: &str) -> Option<bool> {
        let (pick, n) = { let p = self.makes()?; (p.pick, p.verdict(self.make_way()).map_or(0, |v| v.points.iter().filter(|p| p.grade != Grade::Good).count())) };
        if self.tool().is_some() { return None; }
        Some(match k {
            "W" | "Down" if n > 0 => { self.make_point(Some(pick.map_or(0, |i| (i + 1) % n))); true }
            "Up" if n > 0 => { self.make_point(Some(pick.map_or(n - 1, |i| (i + n - 1) % n))); true }
            "Enter" if pick.is_some() => { self.make_mend(pick?); true }
            "X" => { self.start("section"); true }
            "F6" | "Home" | "0" | "?" | "F1" | "Tab" | "N" => return None,
            _ => false,
        })
    }
    /// Lets go of one thing after another, at last of the page.
    pub fn make_escape(&mut self) -> bool {
        let Some(p) = self.makes() else { return false };
        if self.tool().is_some() { return false; }
        if p.pick.is_some() { self.make_point(None); return true; }
        self.close_make();
        true
    }

    // ---- the work ----
    /// Looks at what is not known yet and puts what is known on the stage.
    pub fn make_tick(&mut self) -> bool {
        if self.makes().is_none() { return false; }
        let ready = self.work().is_some_and(|w| w.have == w.no && !w.quick && !w.pale) && !self.worker.building();
        if !ready { if let Some(r) = self.make.as_mut().and_then(|p| p.run.take()) { r.stop.store(true, Ordering::Relaxed); } return false; }
        self.make_check();
        let q = { let (Some(w), Some(p)) = (self.work(), self.makes()) else { return false }; asks(self, w, p) };
        let first = self.make_way();
        let Some(q) = q else { if let Some(p) = &mut self.make { (p.seen, p.on) = (None, None); p.said.clear(); } return false };
        let (at, mesh) = (q.at, q.mesh);
        let body = self.work().map(|w| (w.shown[q.at].solid.body.clone(), w.shown[q.at].seen.mesh.clone()));
        let (Some(p), Some((body, whole))) = (&mut self.make, body) else { return false };
        // the shape is another one: what was said about the old one stays to be read until the new answer comes
        if p.seen.as_ref().is_some_and(|s| s.mesh != q.mesh) { (p.seen, p.no) = (None, None); self.dirty = true; }
        let want: Option<(Option<Way>, String)> = if p.no.is_some() { None } else if p.seen.is_none() { Some((None, q.mesh.to_string())) } else {
            // slicing takes longest, so it comes last unless it is what is looked at
            let mut l = vec![first, Way::Sheet, Way::Mill, Way::Mould, Way::Print];
            l.dedup();
            l.into_iter().map(|w| (w, q.key(w))).find(|(w, k)| !p.said.iter().any(|s| s.0 == *w && s.1 == *k)).map(|(w, k)| (Some(w), k))
        };
        if let Some(r) = &p.run && want.as_ref().is_none_or(|f| (f.0, &f.1) != (r.way, &r.key)) { r.stop.store(true, Ordering::Relaxed); p.run = None; }
        if p.run.is_none() && let Some((way, key)) = want {
            let stop = Arc::new(AtomicBool::new(false));
            p.run = Some(Run { way, key: key.clone(), stop: stop.clone() });
            let (work, look) = (p.work, p.seen.as_ref().map(|s| s.look.clone()));
            self.worker.quiet(move || {
                enum Got { Look(Result<Option<Look>, String>), Said(Way, Option<Verdict>) }
                let got = match (way, look) { (Some(w), Some(l)) => Got::Said(w, judge(w, &q, &body, &whole, &l, &stop)), _ => Got::Look(Look::new(&body, &[], &stop)) };
                move |a: &mut App| {
                    let Some(p) = a.make.as_mut().filter(|p| p.work == work) else { return };
                    if p.run.as_ref().is_some_and(|r| Arc::ptr_eq(&r.stop, &stop)) { p.run = None; }
                    if stop.load(Ordering::Relaxed) { return; }
                    match got {
                        Got::Look(Ok(Some(l))) => p.seen = Some(Seen { mesh: q.mesh, look: Arc::new(l) }),
                        Got::Look(Ok(None)) | Got::Said(_, None) => {}
                        Got::Look(Err(e)) => p.no = Some(Said::known(e)),
                        Got::Said(w, Some(v)) => { p.said.retain(|s| s.0 != w); p.said.push((w, key, Arc::new(v))); if p.pick.is_some_and(|i| w == first && p.verdict(w).is_none_or(|v| i >= v.points.len())) { p.pick = None; } }
                    }
                    a.dirty = true;
                    a.make_marks();
                }
            });
        }
        self.make_show(at, mesh, first);
        false
    }
    /// A repair that did not work out is taken back, the part never stays broken.
    fn make_check(&mut self) {
        let Some(m) = self.make.as_mut().and_then(|p| p.mended.take()) else { return };
        let fails = self.work().and_then(|w| w.built.as_ref()).is_none_or(|b| b.steps.iter().any(|s| matches!(s.is, app_engine::Is::Fails(_)) && s.id >= m.step.saturating_sub(1)));
        if fails { self.go_back(true); self.tell(say!("That does not work out on this shape, so it was taken back. Change it by hand here"), None); } else { self.tell_done(&m.say); }
    }
    /// Whether an answer is still to come.
    pub fn make_busy(&self) -> bool { !self.stuck() && self.makes().is_some_and(|p| p.run.is_some() || p.mended.is_some() || p.no.is_none() && p.said.len() < 4 && self.make_body().is_some()) }
    /// The next look while something is worked out.
    pub fn make_wake(&self) -> Option<f64> { self.makes()?.run.as_ref().map(|_| self.clock + 60.0) }
    /// A thickness that nobody has to think about, for the scale of the colours.
    fn make_top(&self, way: Way) -> f64 {
        let q = self.work().zip(self.makes()).and_then(|(w, p)| asks(self, w, p));
        match (way, q) { (Way::Mould, Some(q)) => (4.0 * q.resin.min).ceil(), (Way::Mill, Some(q)) => 4.0 * q.stuff().walls().0, (Way::Sheet, Some(q)) => q.metal.map_or(4.0, |m| 2.0 * m.t), _ => 3.2 }
    }
    fn make_show(&mut self, at: usize, mesh: u64, way: Way) {
        let top = self.make_top(way);
        let t = self.t;
        let (Some(w), Some(p)) = (self.here.and_then(|id| self.works.iter_mut().find(|w| w.id == id)), self.make.as_mut()) else { return };
        let v = p.said.iter().find(|s| s.0 == way).filter(|s| p.seen.as_ref().is_some_and(|l| l.mesh == mesh) && s.1.starts_with(&format!("{mesh} ")));
        match (v, &p.seen) {
            (Some(v), Some(s)) => { let key = format!("{:?} {:?} {top} {}", p.see, way, v.1); if p.on_key != key || p.on.is_none() { p.on = Some(Arc::new(see(&s.look, &v.2, p.see, top))); p.on_key = key; w.moved = true; self.dirty = true; } }
            _ => if p.on.take().is_some() { w.moved = true; self.dirty = true; },
        }
        let mut again = false;
        for b in 0..w.shown.len().min(w.scene.items.len()) {
            let d = p.on.as_ref().filter(|_| b == at);
            let mesh = d.map_or(&w.shown[b].seen.mesh, |d| &d.mesh).clone();
            let i = &mut w.scene.items[b];
            if i.mesh.id != mesh.id { i.set_mesh(mesh); again = true; }
            let mode = if d.is_some() { Mode::Values } else { Mode::Normal };
            if i.bent.as_ref().map(|b| b.id) != d.map(|d| d.bent.id) || i.mode != mode || i.faint != (b != at) { i.bent = d.map(|d| d.bent.clone()); (i.mode, i.swell, i.low, i.top) = (mode, 0.0, 0.0, 1.0); i.faint = b != at; w.moved = true; self.dirty = true; }
        }
        if again { w.paint(t, true); }
    }
    /// What the points are about gets lines around it: sharp corners always, faces when their point is picked.
    fn make_marks(&mut self) {
        self.dirty = true;
        let (t, way, body) = (self.t, self.make_way(), self.make_body());
        let (Some(w), Some(p)) = (self.here.and_then(|id| self.works.iter_mut().find(|w| w.id == id)), self.make.as_ref()) else { return };
        let mut l: Vec<(Sel, Color, f32, f32)> = vec![];
        if let (Some(b), Some(v)) = (w.shown.iter().position(|s| Some(s.solid.id) == body), p.verdict(way)) {
            let edge = |e: usize| w.edge_name(b, e).map(Sel::Edge);
            match p.see {
                See::Points => for (i, q) in v.points.iter().enumerate().filter(|q| q.1.grade != Grade::Good) {
                    let on = p.pick == Some(i);
                    let c = if on { t.blue } else if q.grade == Grade::Bad { t.red } else { t.orange };
                    l.extend(q.edges.iter().filter_map(|e| edge(*e)).map(|e| (e, c, 1.0, 1.0)));
                    if on { l.extend(q.faces.iter().filter_map(|f| w.shown[b].solid.faces.get(*f)).map(|f| (Sel::Face(*f), t.blue, 0.0, 1.0))); }
                },
                // a corner without any radius is the smallest there is
                See::Rounds => if let Some(s) = p.look() { l.extend(s.edges.iter().enumerate().filter(|(_, e)| e.bend == kern_script::kernel::Bend::Concave && e.faces[0] != e.faces[1]).filter_map(|(i, _)| edge(i)).map(|e| (e, t.red, 1.0, 1.0))); },
                See::Walls | See::Reach => {}
            }
        }
        w.marks = l;
        w.paint(t, false);
    }
}
/// The place of the picked point, for the words beside it.
pub fn spot(p: &Page, way: Way) -> Option<(Vec3, Said)> { let q = p.point(way)?; Some((q.at?, q.say.clone())) }
/// The answer in one sentence, and what there is to look at in another.
pub fn sum(v: &Verdict) -> (Said, Option<Said>) {
    let many = |g: Grade| v.points.iter().filter(|p| p.grade == g).count();
    match (many(Grade::Bad), many(Grade::Warn)) {
        (0, 0) => (say!("Can be made as it is"), None),
        (0, n) => (say!("Can be made."), Some(say!("{n} thing to look at.|{n} things to look at."))),
        (n, _) => (say!("Not like this."), Some(say!("{n} thing stands in the way.|{n} things stand in the way."))),
    }
}
/// What is known about one way of making it, each with what it is.
pub fn facts(v: &Verdict) -> Vec<(Said, Said)> { v.facts.clone() }
/// The colours of what can be got at, in the order of the scale.
pub fn reached(way: Way) -> &'static [Reached] { Reached::all(way) }
