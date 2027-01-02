//! Gears that carry their load. Somebody says torque, speed, ratio and life, and gets a pair, a planetary set or a worm with everything that
//! holds it: wheels, pins, joints and the ratio between them. What was chosen says why, every number can be changed, before and afterwards,
//! and the distance of the axes follows. How well it holds stands beside it. The sums are in `app-cog`, what stands where in `app_doc::sets`.
use ecad_say::{Said, say};
use super::{Asm, On};
use crate::app::App;
use crate::kit::*;
use crate::num::{How, Info, N, doc};
use crate::theme::*;
use crate::view::V;
use crate::view::right::{frame, title};
use app_cog::plan::{Ask, Judged, propose};
use app_cog::stuff::{ALL, Stuff};
use app_cog::worm::{BRONZES, find, limits};
use app_doc::app_joint::{CompId, JointId};
use app_doc::assembly::Of;
use app_doc::gears::{Form, Gear, material_for};
use app_doc::sets::{GearSet, Member, Style};
use app_doc::steps::{Does, Key, Kind};
use app_doc::{Part, Step};
use app_ui::el::{Put, Side, To, col, draw, row, text};
use app_ui::geom::pt;
use kern_math::Vec3;

/// The sheet of gears while it is open.
pub struct Gears {
    /// The tab it belongs to.
    work: u32,
    pub now: GearSet,
    /// A set that is there is changed, instead of making a new one.
    pub edit: Option<u32>,
    why: Vec<Said>,
    /// How well it holds, or why it can't be.
    pub found: Result<Judged, Said>,
    drawn: Drawn,
    /// Somebody chose the numbers: a changed wish does not throw them away.
    pub hand: bool,
    /// Shows all numbers, and all reasons.
    open: bool, tell: bool,
    /// What was moved waits until the hand rests: the wish, or a number of the set.
    late: Option<bool>,
}

impl Gears { pub fn why(&self) -> &[Said] { &self.why } }

/// The wishes and the numbers of a set by the names of their fields, with unit, smallest and largest.
const WISHES: [(&str, Said, &str, f64, f64, Said); 4] = [
    ("gear torque", say!("Torque"), "Nm", 0.001, 100_000.0, say!("How hard the motor turns the first gear. It stands on the motor's data sheet.")),
    ("gear speed", say!("Speed"), "1/min", 0.1, 60_000.0, say!("How fast the first gear turns.")),
    ("gear ratio", say!("Ratio"), "", 0.1, 100.0, say!("So many turns of the first gear make one turn of the other. 3 makes it three times slower and three times stronger. Below 1 it gets faster.")),
    ("gear hours", say!("Life"), "h", 1.0, 200_000.0, say!("How many hours it runs until it may be worn out. 8 hours each day are about 2000 in a year.")),
];

/// The set seen along its axes, in mm, as a drawing beside the sheet: what it will look like before it is put in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawn { /** With what each line is: 0 what is turned by the motor, 1 another gear, 2 a hole. */ pub lines: Vec<(u8, Vec<[f32; 2]>)>, pub lo: [f32; 2], pub hi: [f32; 2], pub thick: f64 }
impl Drawn {
    pub fn of(s: &GearSet) -> Option<Drawn> {
        let mut d = Drawn { lo: [f32::MAX; 2], hi: [f32::MIN; 2], ..Drawn::default() };
        let plan = s.plan().ok()?;
        for (i, m) in plan.parts.iter().enumerate() {
            if m.gear.form == Form::Plate { continue; }
            let z = m.gear.sizes(&mut |k| k.0.parse::<f64>().map_err(|e| e.to_string())).ok()?;
            let kind = u8::from(i != 1);
            let mut put = |k: u8, l: &mut dyn Iterator<Item = [f64; 3]>| { let l: Vec<[f32; 2]> = l.map(|p| { let p = m.at.point(Vec3::new(p[0], p[1], p[2])); [p.x as f32, p.y as f32] }).collect(); for p in &l { for i in 0..2 { d.lo[i] = d.lo[i].min(p[i]); d.hi[i] = d.hi[i].max(p[i]); } } d.lines.push((k, l)); };
            let circle = |r: f64| (0..=72).map(move |i| { let a = f64::from(i) / 72.0 * std::f64::consts::TAU; [r * a.cos(), r * a.sin(), 0.0] });
            d.thick = d.thick.max(z.wide);
            if m.gear.form == Form::Worm {
                // from the side: its thread as lines across
                let (r, l, px) = (z.m * (z.q / 2.0 + 1.0), z.wide / 2.0, std::f64::consts::PI * z.m);
                put(kind, &mut [[r, 0.0, -l], [r, 0.0, l], [-r, 0.0, l], [-r, 0.0, -l], [r, 0.0, -l]].into_iter());
                let n = (l / px).floor() as i32;
                let lift = px * z.z / 2.0;
                for i in -n..=n { let at = f64::from(i) * px; if at.abs() + lift / 2.0 < l { put(kind, &mut [[r, 0.0, at - lift / 2.0], [-r, 0.0, at + lift / 2.0]].into_iter()); } }
                continue;
            }
            let wheel = if m.gear.form == Form::Hollow { app_cog::tooth::Wheel::new(z.z, z.m, 20.0, 0.0, z.shift, z.wide) } else { m.gear.wheel(&z) };
            let mut round = wheel.around(3, 5);
            round.push(*round.first()?);
            put(kind, &mut round.into_iter().map(|p| [p[1], -p[0], 0.0]));
            if m.gear.form == Form::Ring { put(1, &mut circle(wheel.df().abs() / 2.0 + z.rim)); } else if z.bore > 0.0 { put(2, &mut circle(z.bore / 2.0)); }
        }
        Some(d)
    }
}
/// The drawing on the stage while the numbers are chosen: large in an empty assembly, else in its corner.
pub fn drawing(v: &V<'_>) -> Option<El> {
    let (t, g) = (v.t, v.a.gears.as_ref()?);
    if g.drawn.lines.is_empty() || v.a.here != Some(g.work) { return None; }
    let empty = v.a.asm()?.doc.mech.components().is_empty();
    let d = g.drawn.clone();
    let size = [f64::from(d.hi[0] - d.lo[0]), f64::from(d.hi[1] - d.lo[1]), d.thick];
    let (w, h) = if empty { (480.0, 360.0) } else { (260.0, 190.0) };
    let pic = draw(move |b, n| {
        let k = ((n.r.w - 8.0) / (d.hi[0] - d.lo[0]).max(1e-3)).min((n.r.h - 8.0) / (d.hi[1] - d.lo[1]).max(1e-3));
        let (m, c) = (n.r.mid(), [(d.lo[0] + d.hi[0]) / 2.0, (d.lo[1] + d.hi[1]) / 2.0]);
        for (q, l) in &d.lines { let l: Vec<_> = l.iter().map(|p| pt(m.x + (p[0] - c[0]) * k, m.y - (p[1] - c[1]) * k)).collect(); b.lines(&l, if *q == 2 { 1.0 } else { 1.5 }, match q { 0 => t.blue, 1 => t.ink, _ => t.ink3 }); }
    }).size(w, h);
    let words = Said::measure(ecad_say::plain!("{} × {} × {} mm", fmt(size[0], 0), fmt(size[1], 0), fmt(size[2], 0)));
    let e = col().align(Put::Center).gap(8.0).through().kid(pic).kid(line(words, body(), t.ink2));
    Some(if empty { row().cover().justify(Put::Center).align(Put::Center).through().kid(e.kid(line(say!("A drawing. The button on the right makes the real parts"), small(), t.ink3))) } else { row().abs(Some(16.0), None, None, Some(16.0)).through().kid(e.pad(14.0, 12.0).round(R3).floats(t).solid()) })
}

fn stuffs(style: Style, second: bool) -> Vec<&'static Stuff> {
    let all: Vec<&'static Stuff> = if style == Style::Worm && second { BRONZES.iter().chain(ALL).filter(|s| limits(s).is_some()).collect() } else { ALL.iter().collect() };
    all
}
/// A material without what stands behind the comma.
fn short(s: &Stuff) -> &'static str { s.name.split(',').next().unwrap_or(s.name) }

impl App {
    /// The tool: a whole set in an assembly, or a single gear as a step of a part.
    pub fn start_gears(&mut self) {
        match self.work() {
            Some(w) if w.asm.is_none() && !w.part.steps.is_empty() => { self.gear_step(); }
            Some(w) if w.asm.is_some() => self.open_gears(None),
            _ => { self.new_assembly(None); self.open_gears(None); }
        }
    }
    pub fn open_gears(&mut self, edit: Option<u32>) {
        let Some(work) = self.here.filter(|_| self.asm().is_some()) else { return };
        self.close_howto();
        self.close_norms();
        self.close_fasten();
        (self.menu, self.ring, self.find, self.sheet) = (None, None, None, None);
        self.close_picture();
        self.close_paper();
        self.close_trial();
        self.close_make();
        self.close_wear();
        self.close_stock();
        self.asm_halt();
        if let Some(a) = self.asm_mut() { (a.joining, a.list, a.apart, a.apart_to, a.explode) = (None, false, 0.0, 0.0, false); }
        self.note_used("gear");
        let old = edit.and_then(|k| self.asm()?.doc.gears.get(&k).cloned());
        let edit = edit.filter(|_| old.is_some());
        let now = old.unwrap_or_else(|| self.last.gears.clone().unwrap_or_default());
        self.gears = Some(Gears { work, now, edit, why: vec![], found: Err(Said::default()), drawn: Drawn::default(), hand: edit.is_some(), open: edit.is_some(), tell: false, late: None });
        self.right = true;
        self.sized();
        if edit.is_some() { self.gears_weigh(); } else { self.gears_propose(); }
    }
    pub fn close_gears(&mut self) -> bool {
        self.gears_late();
        let Some(g) = self.gears.take() else { return false };
        // the next set begins with the same wishes
        if g.edit.is_none() { self.last.gears = Some(GearSet { comps: vec![], joints: vec![], links: vec![], ..g.now }); }
        self.dirty = true;
        true
    }
    pub fn gears_tick(&mut self) {
        let Some(g) = &self.gears else { return };
        let gone = self.work().is_none_or(|w| w.id != g.work || w.tool.as_ref().is_some_and(|t| t.id != "section") || w.asm.as_ref().is_none_or(|a| a.joining.is_some() || a.list || a.play.is_some() || a.explode || a.run.is_some() || a.howto.is_some()));
        let lost = g.edit.is_some_and(|k| !self.asm().is_some_and(|a| a.doc.gears.contains_key(&k)));
        if gone || lost || self.norms.is_some() || self.fasten.is_some() || self.stock.is_some() || self.wearing.is_some() || self.test().is_some() || self.page().is_some() || self.paper().is_some() { self.gears = None; self.dirty = true; return; }
        if g.late.is_some() && self.live.as_ref().is_none_or(|l| !l.moving) && self.typing.is_none() { self.gears_late(); return; }
        // a step back changes the set behind the sheet
        if let Some(k) = g.edit && g.late.is_none() && let Some(s) = self.asm().and_then(|a| a.doc.gears.get(&k)) && *s != g.now { let s = s.clone(); if let Some(g) = &mut self.gears { g.now = s; } self.gears_weigh(); }
    }
    fn gears_late(&mut self) {
        let Some(wish) = self.gears.as_mut().and_then(|g| g.late.take()) else { return };
        if wish && !self.gears.as_ref().is_some_and(|g| g.hand) { self.gears_propose(); } else { self.gears_weigh(); self.gears_lay(); }
    }
    /// How well what stands there holds.
    fn gears_weigh(&mut self) {
        let Some(g) = &mut self.gears else { return };
        g.found = g.now.ask().and_then(|q| g.now.set().judge(&q));
        g.drawn = if g.edit.is_none() && g.found.is_ok() { Drawn::of(&g.now).unwrap_or_default() } else { Drawn::default() };
        self.dirty = true;
    }
    /// Looks for the smallest set that holds.
    pub fn gears_propose(&mut self) {
        let Some(g) = &mut self.gears else { return };
        self.dirty = true;
        match g.now.ask().and_then(|q| propose(&q)) {
            Ok((s, why)) => { g.now.take(&s); g.why = why; g.hand = false; self.gears_weigh(); self.gears_lay(); }
            Err(e) => { g.why = vec![]; g.found = Err(e); g.drawn = Drawn::default(); }
        }
    }
    /// Changes a wish. `f` may turn down what makes no sense.
    fn gears_wish(&mut self, f: impl FnOnce(&mut GearSet)) {
        let Some(g) = &mut self.gears else { return };
        f(&mut g.now);
        g.late = Some(true);
        self.gears_late();
    }
    pub fn gears_style(&mut self, s: Style) {
        let Some(g) = &mut self.gears else { return };
        if g.now.style == s { return; }
        g.now.style = s;
        (g.now.apart, g.now.few, g.hand) = (None, 0, false);
        // a ratio that this kind can do, and a wheel that a worm may rub on
        let (lo, hi, usual) = match s { Style::Pair => (0.1, 10.0, 3.0), Style::Planets => (2.4, 13.0, 5.0), Style::Worm => (4.5, 100.0, 30.0) };
        if !(lo..=hi).contains(&g.now.ratio) { g.now.ratio = usual; }
        let printed = find(&g.now.of[0]).is_some_and(|s| s.kind.is_plastic());
        if s == Style::Worm && !printed { g.now.of[1] = "CuSn12Ni".into(); } else if find(&g.now.of[1]).is_some_and(|s| BRONZES.iter().any(|b| b.key == s.key)) { g.now.of[1] = g.now.of[0].clone(); }
        g.now.usual();
        self.gears_propose();
    }

    pub fn gears_info(&self, k: &str) -> Option<Info> {
        let g = &self.gears.as_ref()?.now;
        let info = |value: f64, kind: Kind, min: f64, max: f64, name: Said| Some(Info { value, sign: "", kind, min, max, sum: None, drives: None, name });
        if let Some(w) = WISHES.iter().find(|w| w.0 == k) { let v = match k { "gear torque" => g.torque, "gear speed" => g.speed, "gear ratio" => g.ratio, _ => g.hours }; return info(v, Kind::Plain, w.3, w.4, w.1.clone()); }
        let second = if g.style == Style::Planets { say!("Teeth of a planet") } else { say!("Teeth of gear 2") };
        match k {
            "gear m" => info(g.m, Kind::Plain, 0.2, 25.0, say!("Module")),
            "gear z1" => info(g.z[0].into(), Kind::Count, if g.style == Style::Worm { 1.0 } else { 6.0 }, if g.style == Style::Worm { 6.0 } else { 300.0 }, if g.style == Style::Worm { say!("Threads of the worm") } else { say!("Teeth") }),
            "gear z2" => info(g.z[1].into(), Kind::Count, 8.0, 400.0, second),
            "gear z3" => info(g.z[2].into(), Kind::Count, 20.0, 600.0, say!("Teeth of the ring")),
            "gear lean" => info(g.lean, Kind::Angle, -45.0, 45.0, say!("Lean of the teeth")),
            "gear x1" => info(g.shift[0], Kind::Plain, -0.8, 1.2, say!("Shift")),
            "gear x2" => info(g.shift[1], Kind::Plain, -0.8, 1.2, say!("Shift")),
            "gear wide" => info(g.wide[if g.style == Style::Worm { 1 } else { 0 }], Kind::Length, 1.0, 1000.0, say!("Width")),
            "gear long" => info(g.wide[0], Kind::Length, 2.0, 2000.0, say!("Length of the worm")),
            "gear play" => info(g.play, Kind::Length, 0.0, 3.0, say!("Play")),
            "gear q" => info(g.q, Kind::Plain, 5.0, 30.0, say!("Thickness of the worm")),
            "gear apart" => info(g.set().apart().ok()?, Kind::Length, 1.0, 5000.0, say!("Distance of the axes")),
            "gear bore1" => info(g.bore[0], Kind::Length, 0.0, g.most_bore(0).max(0.0), say!("Hole")),
            "gear bore2" => info(g.bore[1], Kind::Length, 0.0, g.most_bore(1).max(0.0), say!("Hole")),
            _ => None,
        }
    }
    pub fn gears_step(&self, k: &str) -> Option<f64> {
        let v = self.gears_info(k)?.value.abs();
        match k { "gear torque" | "gear speed" | "gear hours" | "gear ratio" => Some(10f64.powf(v.max(1e-3).log10().floor() - 1.0).max(0.001)), "gear m" => Some(0.25), "gear x1" | "gear x2" | "gear play" => Some(0.01), "gear q" | "gear wide" | "gear long" | "gear bore1" | "gear bore2" | "gear apart" => Some(0.5), _ => None }
    }
    pub fn gears_number(&mut self, k: &str, v: f64) {
        let Some(g) = &mut self.gears else { return };
        self.dirty = true;
        let s = &mut g.now;
        let wish = WISHES.iter().any(|w| w.0 == k);
        let all = s.shift[0] + s.shift[1];
        let whole = v.round().max(1.0) as u32;
        match k {
            "gear torque" => s.torque = v, "gear speed" => s.speed = v, "gear ratio" => s.ratio = v, "gear hours" => s.hours = v,
            // what was wide enough stays so many modules wide
            "gear m" => s.m = v,
            "gear z1" | "gear z2" => {
                s.z[usize::from(k == "gear z2")] = whole;
                match s.style {
                    Style::Pair => s.shift = app_cog::plan::share(all, s.z[0].into(), s.z[1].into(), s.lean),
                    // the ring goes around the planets
                    Style::Planets => { s.z[2] = s.z[0] + 2 * s.z[1]; s.shift = app_cog::plan::share(0.0, s.z[0].into(), s.z[1].into(), s.lean); }
                    Style::Worm => {}
                }
            }
            "gear z3" => s.z[2] = whole,
            "gear lean" => s.lean = v,
            "gear x1" => s.shift[0] = v, "gear x2" => s.shift[1] = v,
            "gear wide" => if s.style == Style::Worm { s.wide[1] = v } else { s.wide = [v; 3] },
            "gear long" => s.wide[0] = v,
            "gear play" => s.play = v,
            "gear q" => s.q = v,
            "gear apart" => { let mut q = s.set(); match q.bring(v) { Ok(()) => s.shift = q.shift, Err(e) => { self.tell(&e, None); return; } } }
            "gear bore1" => s.bore[0] = v, "gear bore2" => s.bore[1] = v,
            _ => return,
        }
        if !wish { g.hand = true; for i in 0..2 { let most = g.now.most_bore(i).max(0.0); g.now.bore[i] = g.now.bore[i].min(most); } }
        let was = g.late.unwrap_or(true);
        g.late = Some(wish && was);
        // how well it holds follows the hand
        self.gears_weigh();
    }

    /// The part of the project for a member of a set. One that somebody has worked on keeps what was added, and only its gear changes.
    fn gear_part(&mut self, m: &Member, was: Option<u32>, with: &mut Vec<(u32, usize)>) -> u32 {
        let stuff = material_for(&m.of);
        if let Some(w) = was.and_then(|id| self.works.iter_mut().find(|w| w.id == id)) && w.part.is_gear().is_none() && let Some((id, old)) = w.part.steps.iter().find_map(|s| if let Does::Gear(g) = &s.does { Some((s.id, g.clone())) } else { None }) {
            let new = Gear { on: old.on.clone(), x: old.x.clone(), y: old.y.clone(), flip: old.flip, ..m.gear.clone() };
            if new != old {
                w.past.begin(&w.mark());
                if let Some(s) = w.part.step_mut(id) { s.does = Does::Gear(new); }
                w.changed();
                let now = w.mark();
                w.past.end(&now);
                if !with.iter().any(|q| q.0 == w.id) { with.push((w.id, w.past.depth())); }
            }
            return w.id;
        }
        if let Some(w) = self.works.iter().find(|w| w.asm.is_none() && w.part.is_gear().is_some_and(|(_, g)| *g == m.gear) && w.part.material == stuff && w.part.bodies.is_empty()) { return w.id; }
        let n = |k: &app_doc::Num| k.0.parse::<f64>().map_err(|e| e.to_string());
        let name = m.gear.sizes(&mut |k| n(k)).map_or_else(|_| m.name.to_string(), |s| m.gear.says(&s));
        let id = self.add_work(Part::of_gear(&name, &stuff, m.gear.clone()));
        if let Some(w) = self.works.last_mut() { w.spare = true; }
        id
    }
    /// Puts the set in, or brings the one that is there to its numbers. A new one waits for the button.
    fn gears_lay(&mut self) { if self.gears.as_ref().is_some_and(|g| g.edit.is_some()) { self.gears_put(); } }
    pub fn gears_put(&mut self) {
        let Some(g) = &self.gears else { return };
        let (set, edit) = (g.now.clone(), g.edit);
        if edit.is_some_and(|k| self.asm().is_some_and(|a| a.doc.gears.get(&k) == Some(&set))) { return; }
        let plan = match set.plan() { Ok(p) => p, Err(e) => { self.tell(&e, None); return; } };
        let was: Vec<Option<u32>> = (0..plan.parts.len()).map(|i| { let a = self.asm()?; match a.doc.of(CompId::new(*set.comps.get(i)?)) { Of::Part(p) => Some(*p), _ => None } }).collect();
        let mut with = vec![];
        let parts: Vec<u32> = plan.parts.iter().zip(was).map(|(m, w)| self.gear_part(m, w, &mut with)).collect();
        let Some(id) = self.asm_edit(|d| d.lay_gears(edit, set, &plan, &parts)) else { self.links_back(&with, true); return };
        if !with.is_empty() && let Some(w) = self.work_mut() { let d = w.past.depth(); w.links.insert(d, with); }
        let now = self.asm().and_then(|a| a.doc.gears.get(&id).cloned());
        if let (Some(g), Some(now)) = (&mut self.gears, now) { g.now = now; }
        if edit.is_none() {
            let first = self.gears.as_ref().and_then(|g| g.now.joints.first().copied());
            if let Some(g) = &mut self.gears { self.last.gears = Some(GearSet { comps: vec![], joints: vec![], links: vec![], ..g.now.clone() }); }
            self.gears = None;
            // its first joint is in the hand: a pull at its number, and everything turns
            if let Some(j) = first { self.asm_pick(Some(On::Joint(JointId::new(j))), false); }
            self.tell_done(say!("In. Slide the angle on the right, and all gears turn"));
        }
    }
    /// The set that a component belongs to, opened for a change.
    pub fn gears_edit(&mut self, c: CompId) -> bool { let Some(k) = self.asm().and_then(|a| a.doc.gear_set(c)) else { return false }; self.open_gears(Some(k)); true }

    // ---- a single gear as a step of a part ----
    fn gear_step(&mut self) {
        let on = self.work().and_then(|w| if let [p] = &w.sel[..] { Some(p.what.clone()) } else { None });
        self.open_step("gear", Does::Gear(Gear::default()), Some(crate::tools::Slot::On));
        if let Some(crate::work::Sel::Face(f)) = on { self.alter_tool(|d| if let Does::Gear(g) = d { g.on = app_doc::steps::On::Face(f); }); }
    }
    /// From the card of a single gear to a whole set in an assembly of its own.
    fn gears_instead(&mut self) { self.leave_tool(false); self.new_assembly(None); self.open_gears(None); }
}

fn unit(t: T, e: El, u: &str) -> El { if u.is_empty() { e } else { row().gap(5.0).kid(e).kid(text(u.to_string(), body()).ink(t.ink3)) } }
fn times(v: f64) -> Said { if v >= 9.95 { say!("over 10×") } else { Said::measure(format!("{}×", fmt(v, 1))) } }

/// What the card of the tool shows for a single gear.
pub fn fields(v: &V<'_>, s: &Step, g: &Gear, slot: El) -> El {
    let t = v.t;
    let num = |name: Said, k: &'static str, u: &str| kv(t, name.clone(), unit(t, v.a.num(doc(s.id, Key::new(k)), "tool", How::Plain), u));
    let to = |f: Form| crate::view::tool::set(move |d| if let Does::Gear(g) = d && g.form != f { g.form = f.clone(); match f { Form::Ring => g.z = 60.0.into(), Form::Worm => { g.z = 1.0.into(); g.wide = 40.0.into(); g.with = 40; } Form::Hollow => { g.z = 40.0.into(); g.with = 1; g.wide = 14.0.into(); } _ => g.z = 20.0.into() } });
    let kinds = if g.form == Form::Plate { row() } else { seg(t, "gear form", true, [(Form::Wheel, say!("Gear")), (Form::Ring, say!("Ring")), (Form::Worm, say!("Worm")), (Form::Hollow, say!("Worm wheel"))].map(|(f, n)| (None, n, g.form == f, to(f))).into()) };
    let worm = matches!(g.form, Form::Worm | Form::Hollow);
    let mut e = section(t, true).kid(kinds);
    if g.form.toothed() {
        e = e.kid(num(if g.form == Form::Worm { say!("Threads") } else { say!("Teeth") }, "z", "")).kid(num(say!("Module"), "m", "mm").tip(say!("Module"), "", say!("The size of the teeth. Two gears only fit together with the same module.")));
    }
    e = e.kid(num(if g.form == Form::Worm { say!("Length") } else { say!("Width") }, "wide", "mm"));
    if g.form != Form::Ring { e = e.kid(num(say!("Hole"), "bore", "mm")); }
    if !worm && g.form.toothed() { e = e.kid(num(say!("Lean of the teeth"), "lean", "")).kid(num(say!("Shift"), "shift", "").tip(say!("Shift"), "", say!("Moves the teeth outward, in modules. It makes the roots of small gears thicker."))); }
    if worm { e = e.kid(num(say!("Thickness in modules"), "q", "")); }
    if matches!(g.form, Form::Ring | Form::Plate) { e = e.kid(num(say!("Rim"), "rim", "mm")); }
    let pair = section(t, false).kid(para(say!("Two gears that fit each other, with their strength worked out, go into an assembly."), size(14.0), t.ink3)).kid(row().margin(6.0, 0.0, 0.0, 0.0).kid(chip(t, Some("gear"), say!("Make a set of gears"), act(App::gears_instead))));
    col().kid(e).kid(section(t, false).kid(slot)).kid(pair)
}

pub fn sheet(v: &V<'_>) -> Option<El> {
    let (a, t) = (v.a, v.t);
    let g = a.gears.as_ref()?;
    if a.here != Some(g.work) { return None; }
    let s = &g.now;
    let worm = s.style == Style::Worm;
    let ring = s.style == Style::Planets;
    let style = |q: Style, n: Said| (None, n, s.style == q, act(move |a: &mut App| a.gears_style(q)));
    let num = |k: &'static str| a.num(N::Own(k), "gears", How::Plain);

    // what it has to do
    let mut e = section(t, true).kid(if g.edit.is_none() { seg(t, "gear style", true, vec![style(Style::Pair, say!("Pair")), style(Style::Planets, say!("Planetary")), style(Style::Worm, say!("Worm"))]).margin(0.0, 0.0, 6.0, 0.0) } else { head(t, say!("What they have to do")) });
    for (k, name, u, _, _, say) in WISHES { e = e.kid(kv(t, name.clone(), unit(t, num(k), u)).tip(name, "", say)); }
    for i in 0..2 {
        let name = match (s.style, i) { (Style::Planets, 0) => say!("Sun and planets"), (Style::Planets, _) => say!("Ring"), (Style::Worm, 0) => say!("Worm"), (Style::Worm, _) => say!("Worm wheel"), (_, 0) => say!("Gear 1"), _ => say!("Gear 2") };
        let (style, now) = (s.style, s.of[i].clone());
        let id = if i == 0 { "gear of 1" } else { "gear of 2" };
        e = e.kid(row().min_h(36.0).gap(8.0).justify(Put::Between).kid(line(name, body(), t.ink2)).kid(select(t, id, None, find(&s.of[i]).map_or("", short), 30.0, move |a, k| {
            let l = stuffs(style, i == 1).into_iter().map(|m| entry(None, m.name, act(move |a: &mut App| a.gears_wish(|g| { let both = g.of[0] == g.of[1] && g.style != Style::Worm && i == 0; g.of[i] = m.key.into(); if both { g.of[1] = m.key.into(); } g.usual(); }))).on(m.key == now)).collect();
            a.open_menu(To::Key(k), Side::BelowEnd, l);
        }).max_w(196.0)));
    }
    if !worm {
        let lean = s.lean != 0.0;
        let set = |to: f64| act(move |a: &mut App| { let hand = a.gears.as_ref().is_some_and(|g| g.hand); a.gears_wish(|g| g.lean = to); if hand { a.gears_propose(); } });
        e = e.kid(row().margin(8.0, 0.0, 0.0, 0.0).kid(seg(t, "gear lean", true, vec![(None, say!("Straight teeth"), !lean, set(0.0)), (None, say!("Leaning teeth"), lean, set(15.0))]))).tip(say!("Leaning teeth"), "", say!("They run quieter and carry more, but push along the shaft. A 3D printer makes both as easily."));
    }
    if ring && g.edit.is_none() {
        let few = s.few;
        e = e.kid(label(t, say!("Planets"))).kid(seg(t, "gear few", true, [(0, say!("Auto")), (3, Said::measure("3")), (4, Said::measure("4")), (5, Said::measure("5"))].map(|(n, w)| (None, w, few == n, act(move |a: &mut App| a.gears_wish(|g| g.few = n)))).into()));
    }
    let mut l = vec![title(t, Some("gear"), if g.edit.is_some() { s.style.name() } else { say!("Gears") }, Some(para(if g.edit.is_some() { say!("Change a number, and everything follows") } else { say!("Say what they have to do") }, body(), t.ink2)))];
    // whoever changes a set looks at its numbers and at what they do to it, and not first at what was asked
    let (mut asked, mut holds) = (vec![e], vec![]);
    if g.edit.is_none() { l.append(&mut asked); }

    // what comes out
    match &g.found {
        Err(e) => l.push(section(t, false).kid(note(t, Mood::Bad, if e.is_empty() { Said::measure("…") } else { e.clone() }, if g.hand { vec![chip(t, None, say!("Propose anew"), act(App::gears_propose))] } else { vec![] }).margin(10.0, 0.0, 0.0, 0.0))),
        Ok(j) => {
            let what = match s.style {
                Style::Pair => say!("{} and {} teeth, module {}, {} mm wide", s.z[0], s.z[1], fmt(s.m, 3), fmt(s.wide[0], 1)),
                Style::Planets => say!("Sun {}, {} planets with {}, ring {}, module {}, {} mm wide", s.z[0], s.planets, s.z[1], s.z[2], fmt(s.m, 3), fmt(s.wide[0], 1)),
                Style::Worm => say!("{n} thread and {z} teeth, module {m}, wheel {w} mm wide|{n} threads and {z} teeth, module {m}, wheel {w} mm wide", n = s.z[0], z = s.z[1], m = fmt(s.m, 3), w = fmt(s.wide[1], 1)),
            };
            let mut r = section(t, false).kid(head(t, if g.hand { say!("Your numbers") } else { say!("Proposed") })).kid(para(what, mid(), t.ink))
                .kid(kv(t, if ring { say!("Carrier gets") } else if worm { say!("Wheel gets") } else { say!("Gear 2 gets") }, value(t, say!("{} Nm at {} /min", fmt(j.torque, if j.torque < 10.0 { 2 } else { 1 }), fmt(j.speed, 1)))))
                .kid(kv(t, say!("Distance of the axes"), value(t, Said::measure(ecad_say::plain!("{} mm", fmt(j.apart, 2))))));
            let mut more = section(t, false).kid(head(t, say!("How it runs"))).kid(kv(t, say!("Turns"), value(t, Said::measure(format!("{} : 1", fmt(j.ratio, 3))))))
                .kid(kv(t, say!("Power that arrives"), value(t, Said::measure(format!("{} %", fmt(j.gets * 100.0, 1))))));
            if let Some(m) = j.meets.first() { if !worm { more = more.kid(kv(t, say!("Teeth that carry at once"), value(t, Said::measure(fmt(m.contact + m.overlap, 2)))).tip(say!("Contact ratio"), "", say!("On average so many teeth touch. Below 1 there are moments without any, above 1.2 it runs well."))); } more = more.kid(kv(t, say!("Play between the teeth"), value(t, Said::measure(ecad_say::plain!("{} mm", fmt(m.play, 2))))).tip(say!("Backlash"), "", say!("Room for oil, warmth and rough teeth. So far one gear can be turned while the other stands still."))); }
            if !g.why.is_empty() && !g.hand {
                let on = g.tell;
                r = r.kid(row().min_h(34.0).kid(link(t, if on { say!("Hide the reasons") } else { say!("Why these numbers?") }, act(move |a| { if let Some(g) = &mut a.gears { g.tell = !on; } a.dirty = true; }))));
                if on { for q in &g.why { r = r.kid(check(t, Mood::Plain, q.clone(), None)); } }
            }
            if g.edit.is_some() { asked.push(r); } else { holds.push(r); }
            // how well it holds
            let q = s.ask().ok();
            let (root, flank) = q.as_ref().map_or((1.4, 1.1), |q: &Ask| (q.root, q.flank));
            let mut h = section(t, false).kid(head(t, say!("How well it holds")));
            let mut seen: Vec<(&str, f64, f64)> = vec![];
            for m in &j.meets { for i in 0..2 { match seen.iter_mut().find(|q| q.0 == m.names[i]) { Some(q) => { q.1 = q.1.min(m.root[i]); q.2 = q.2.min(m.flank[i]); } None => seen.push((m.names[i], m.root[i], m.flank[i])) } } }
            for (n, r, f) in seen {
                let mood = if r < 1.0 || f < 1.0 { Mood::Bad } else if r < root - 0.005 || f < flank - 0.005 { Mood::Warn } else { Mood::Good };
                let words = if worm && n == "Worm" { say!("Bending {}", times(r)) } else { say!("Roots {}, flanks {}", times(r), times(f)) };
                h = h.kid(row().min_h(32.0).gap(8.0).kid(sign(t, mood)).kid(line(if n == "Worm wheel" { say!("Wheel") } else { Said::known(n) }, body(), t.ink2).grow(1.0)).kid(value(t, words)).tip(Said::known(n), "", say!("So many times more than what is asked would it stand, by the sums of the norm: its teeth at the root, where they break, and on the flank, where they wear. Below 1 it does not last.")));
            }
            for w in &j.wrong { h = h.kid(note(t, Mood::Bad, w, vec![]).margin(6.0, 0.0, 0.0, 0.0)); }
            for w in &j.beware { h = h.kid(note(t, Mood::Warn, w, vec![]).margin(6.0, 0.0, 0.0, 0.0)); }
            let norm = if worm { say!("Worked out the way of ISO/TR 14521 (DIN 3996)") } else if q.is_some_and(|q| q.of.iter().any(|s| s.kind.is_plastic())) { say!("Worked out after ISO 6336 with the strength of plastic, which is rough") } else { say!("Worked out after ISO 6336, edition 2006") };
            h = h.kid(para(say!("{norm}. It helps to choose and promises nothing: try what people's safety hangs on."), small(), t.ink3).margin(8.0, 0.0, 0.0, 0.0));
            if g.hand { h = h.kid(row().margin(8.0, 0.0, 0.0, 0.0).kid(chip(t, Some("gear"), say!("Propose the smallest that holds"), act(App::gears_propose)))); }
            holds.push(h);
            asked.push(more);
        }
    }
    let on = g.open;
    let mut n = section(t, false).kid(row().min_h(34.0).kid(link(t, if on { say!("Hide the numbers") } else { say!("Change the numbers") }, act(move |a| { if let Some(g) = &mut a.gears { g.open = !on; } a.dirty = true; }))));
    if on {
        let ask = |name: Said, k: &'static str, u: &str, say: Said| kv(t, name.clone(), unit(t, num(k), u)).tip(name, "", say);
        n = n.kid(ask(say!("Module"), "gear m", "mm", say!("The size of the teeth. Both gears have the same.")))
            .kid(ask(if worm { say!("Threads of the worm") } else if ring { say!("Teeth of the sun") } else { say!("Teeth of gear 1") }, "gear z1", "", say!("More teeth make it larger and change the ratio.")))
            .kid(ask(if worm { say!("Teeth of the wheel") } else if ring { say!("Teeth of a planet") } else { say!("Teeth of gear 2") }, "gear z2", "", say!("More teeth make it larger and change the ratio.")));
        if ring { n = n.kid(ask(say!("Teeth of the ring"), "gear z3", "", say!("About as many as the sun and two planets together. It follows them."))); }
        n = n.kid(ask(if worm { say!("Width of the wheel") } else { say!("Width") }, "gear wide", "mm", say!("Twice as wide carries about twice as much.")));
        if worm { n = n.kid(ask(say!("Length of the worm"), "gear long", "mm", say!("As long as its teeth reach the wheel."))).kid(ask(say!("Thickness in modules"), "gear q", "", say!("A thicker worm bends less, and wastes more."))); }
        else { n = n.kid(ask(say!("Lean of the teeth"), "gear lean", "", say!("In degrees. Above zero like the thread of a usual screw."))).kid(ask(if ring { say!("Shift of the sun") } else { say!("Shift of gear 1") }, "gear x1", "", say!("In modules. Above zero its teeth stand further out and their roots get thicker."))); }
        n = n.kid(ask(if worm { say!("Shift of the wheel") } else if ring { say!("Shift of a planet") } else { say!("Shift of gear 2") }, "gear x2", "", say!("In modules. It moves the axes apart.")))
            .kid(ask(say!("Distance of the axes"), "gear apart", "mm", say!("Type the distance you have. The shape of the teeth is shifted to fit it, and the number of teeth stays.")))
            .kid(ask(say!("Play"), "gear play", "mm", say!("How far one gear can turn while the other stands still.")))
            .kid(ask(if worm { say!("Hole in the worm") } else if ring { say!("Hole in the sun") } else { say!("Hole in gear 1") }, "gear bore1", "mm", say!("For its shaft.")))
            .kid(ask(if worm { say!("Hole in the wheel") } else if ring { say!("Hole in a planet") } else { say!("Hole in gear 2") }, "gear bore2", "mm", say!("For its shaft or its pin.")));
    }
    // new: what is asked, what comes out, how it runs, the numbers. Changed: how well it holds, the numbers, what is asked, what comes out
    l.append(&mut holds);
    if g.edit.is_some() { l.push(n); l.append(&mut asked); } else { l.append(&mut asked); l.push(n); }
    let bad = g.found.is_err();
    let foot = if g.edit.is_some() { row().kid(btn(t, None, say!("Done"), Look::Main, act(|a| { a.close_gears(); })).grow(1.0)) }
        else { row().kid(off(btn(t, Some("insert"), say!("Put it in"), Look::Main, act(App::gears_put)).grow(1.0), bad)).kid(btn(t, None, say!("Close"), Look::Plain, act(|a| { a.close_gears(); }))) };
    Some(frame(t, ("gears", g.edit), l, Some(foot)))
}

/// On the panel of a component: what set it belongs to.
pub fn part_of(v: &V<'_>, a: &Asm, c: CompId) -> Option<El> {
    let t = v.t;
    let s = a.doc.gears.get(&a.doc.gear_set(c)?)?;
    Some(section(t, true).kid(line(match s.style { Style::Pair => say!("Belongs to a gear pair"), Style::Planets => say!("Belongs to a planetary set"), Style::Worm => say!("Belongs to a worm and wheel") }, body(), t.ink2)).kid(btn(t, Some("gear"), say!("Change the gears"), Look::Plain, act(move |a| { a.gears_edit(c); })).margin(6.0, 0.0, 4.0, 0.0)))
}
