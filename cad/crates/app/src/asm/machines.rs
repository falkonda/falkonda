//! Machine parts that hold: shafts, bearings, bolted joints and springs. A page asks what one has to do, proposes it, puts it into the assembly
//! and keeps an eye on it. What it comes to is in `duty`, how it looks in `machines_view`.
use super::duty::{self, Thing, Told};
use super::fasten::Hold;
use super::fitting::Axis;
use super::nums::ANum;
use super::{Asm, On};
use crate::app::App;
use crate::num::Info;
use ecad_say::{Said, say, word};
use app_board::product::Press;
use app_doc::app_joint::{CompId, Connector, Kind, Place};
use app_doc::assembly::{Comp, Of};
use app_doc::machine::{AskBearing, AskBolt, AskShaft, AskSpring, Asks, Bar, Clamped, Duty, Rolls, Seat, Sits, Winds};
use app_doc::steps::{Does, Kind as Sort};
use app_doc::{Num, Part};
use kern_math::Vec3;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The four pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum What { Shaft, Bearing, Bolt, Spring }
impl What {
    pub const ALL: [What; 4] = [What::Shaft, What::Bearing, What::Bolt, What::Spring];
    pub fn of(a: &Asks) -> Self { match a { Asks::Shaft(_) => What::Shaft, Asks::Bearing(_) => What::Bearing, Asks::Bolt(_) => What::Bolt, Asks::Spring(_) => What::Spring } }
    pub fn name(self) -> Said { match self { What::Shaft => say!("Shaft"), What::Bearing => say!("Bearing"), What::Bolt => say!("Bolted joint"), What::Spring => say!("Spring") } }
    pub fn icon(self) -> &'static str { match self { What::Shaft => "shaft", What::Bearing => "n-ball", What::Bolt => "bolt", What::Spring => "spring" } }
    pub fn say(self) -> Said { match self { What::Shaft => say!("As thick as its loads need"), What::Bearing => say!("From load, speed and how long it has to last"), What::Bolt => say!("How thick, how many, and how hard to tighten"), What::Spring => say!("To push, to pull or to twist") } }
    /// The tool that opens it.
    pub fn tool(id: &str) -> Option<Self> { Some(match id { "shaft" => What::Shaft, "bearing" => What::Bearing, "boltjoint" => What::Bolt, "spring" => What::Spring, _ => return None }) }
    fn begin(self) -> Asks { match self { What::Shaft => Asks::Shaft(AskShaft::default()), What::Bearing => Asks::Bearing(AskBearing::default()), What::Bolt => Asks::Bolt(AskBolt::default()), What::Spring => Asks::Spring(AskSpring::default()) } }
}

/// The page while it is open.
pub struct Mach {
    /// Which duty of the assembly it shows. None: it is only asked so far, and then what is asked, and of which components.
    pub of: Option<u32>, pub ask: Asks, pub on: Vec<u32>,
    seen: Option<(Asks, Thing, Arc<Told>)>,
    /// The formulas show.
    pub how: bool,
    /// What is asked only now and then shows too.
    pub more: bool,
    /// The seat of a shaft that is open.
    pub seat: Option<usize>,
    /// One of those that would do too, looked at before it is put in.
    pub pick: Option<Thing>,
}
/// A moment of a simulation: who pushed whom, and where everything stood.
#[derive(Clone)]
pub struct Felt { pub time: f64, pub pushes: Vec<Press>, pub at: Vec<(CompId, Place)> }
/// So many moments are kept. When there are more, every second one goes.
const MOMENTS: usize = 800;
/// Everything an assembly remembers about its machine parts.
#[derive(Default)]
pub struct Machines {
    /** Several steps are on their way and count as one. */ pub many: bool,
    pub page: Option<Mach>,
    /// What each duty comes to, and for what that was worked out.
    pub told: BTreeMap<u32, (Asks, Thing, Arc<Told>)>,
    pub weak: BTreeSet<CompId>,
    pub felt: Vec<Felt>, pub skip: (u32, u32),
    /// A bolted joint that waits for the screws that Fasten puts in.
    pub wait: Option<AskBolt>,
}
impl Machines {
    /// Keeps a moment of what runs. A long run gets coarser and not longer.
    pub fn feel(&mut self, f: Felt) {
        if self.felt.last().is_some_and(|l| f.time < l.time) { self.felt.clear(); self.skip = (0, 0); }
        self.skip.0 += 1;
        if self.skip.0 <= self.skip.1 { return; }
        self.skip.0 = 0;
        self.felt.push(f);
        if self.felt.len() > MOMENTS { let mut i = 0; self.felt.retain(|_| { i += 1; i % 2 == 1 }); self.skip.1 = self.skip.1 * 2 + 1; }
    }
}

/// What acts on a seat in the simulation, in N and Nm.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Acts { pub across: f64, pub toward: f64, pub along: f64, pub twist: f64 }

impl Asm {
    pub fn duty(&self, k: u32) -> Option<&Duty> { self.doc.duties.get(&k) }
    /// The duty a component has, of a kind.
    pub fn duty_of(&self, c: CompId, w: Option<What>) -> Option<u32> { self.doc.duties.iter().find(|(_, d)| d.on.contains(&c.number()) && w.is_none_or(|w| What::of(&d.asks) == w)).map(|d| *d.0) }
    /// What is asked on the open page.
    pub fn asked(&self) -> Option<&Asks> { let p = self.mach.page.as_ref()?; match p.of { Some(k) => self.duty(k).map(|d| &d.asks), None => Some(&p.ask) } }
    pub fn mach_told(&self) -> Option<Arc<Told>> { let p = self.mach.page.as_ref()?; p.seen.as_ref().map(|s| s.2.clone()) }
    /// What is fixed to a component: itself, and everything that a rigid joint or a firm group holds to it.
    pub fn fixed_to(&self, c: CompId) -> BTreeSet<CompId> {
        let m = &self.doc.mech;
        let mut out = BTreeSet::from([c]);
        let mut open = vec![c];
        while let Some(c) = open.pop() {
            let mut next: Vec<CompId> = m.joints_of(c).filter(|j| j.on && j.kind == Kind::Rigid).flat_map(|j| [j.a.on, j.b.on]).collect();
            next.extend(m.held(Some(c)).filter(|_| m.component(c).is_some_and(|q| !q.flexible)).map(|q| q.id));
            if let Some(h) = m.component(c).and_then(|q| q.holder) && m.component(h).is_some_and(|q| !q.flexible) { next.push(h); }
            for n in next { if n != CompId::GROUND && m.component(n).is_some() && out.insert(n) { open.push(n); } }
        }
        out
    }
    /// How far a component reaches along the axis of a shaft, from its left end.
    fn along(&self, shaft: CompId, c: CompId) -> Option<(f64, f64)> {
        let t = self.doc.mech.world(shaft).transform().inverse();
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for p in self.pieces.iter().filter(|p| self.doc.mech.is_in(p.comp, c)) {
            let b = p.is().shown.seen.mesh.bounds;
            if b.is_empty() { continue; }
            let to = self.stands(p).then(&t);
            for q in app_stage::corners(b) { let z = to.point(q).z; lo = lo.min(z); hi = hi.max(z); }
        }
        (hi > lo).then_some((lo, hi))
    }
    /// What a shaft felt while the assembly ran: for each of its seats the most, and how fast it turned. None when it never ran, or nothing touched it.
    pub fn felt_on(&self, shaft: CompId, seats: &[Seat]) -> Option<(Vec<Acts>, f64)> {
        if self.mach.felt.is_empty() || seats.is_empty() { return None; }
        let own = self.fixed_to(shaft);
        let start = duty::begins(seats);
        let near = |z: f64| (0..seats.len()).filter(|i| seats[*i].sits != Sits::Bearing).min_by(|a, b| (seats[*a].at - start - z).abs().total_cmp(&(seats[*b].at - start - z).abs()));
        let sits: BTreeMap<CompId, usize> = own.iter().filter(|c| **c != shaft).filter_map(|c| { let (lo, hi) = self.along(shaft, *c)?; Some((*c, near((lo + hi) / 2.0)?)) }).collect();
        let mut most = vec![Acts::default(); seats.len()];
        let (mut fast, mut any) = (0.0f64, false);
        let mut last: Option<(f64, Vec3)> = None;
        for f in &self.mach.felt {
            let Some(at) = f.at.iter().find(|q| q.0 == shaft).map(|q| q.1) else { continue };
            let t = at.transform();
            let (o, z, x) = (t.point(Vec3::ZERO), t.vector(Vec3::Z), t.vector(Vec3::X));
            if let Some((when, was)) = last && f.time > when { fast = fast.max(was.cross(x).dot(z).atan2(was.dot(x)).abs() / (f.time - when) * 30.0 / std::f64::consts::PI); }
            last = Some((f.time, x));
            // across is told in directions that stand still
            let u = z.any_perp().unwrap_or(Vec3::X);
            let v = z.cross(u);
            let mut now = vec![(0.0, 0.0, 0.0, 0.0); seats.len()];
            for p in &f.pushes {
                let (a, b) = (own.contains(&p.parts[0]), own.contains(&p.parts[1]));
                if a == b { continue; }
                let (me, k) = if b { (p.parts[1], 1.0) } else { (p.parts[0], -1.0) };
                let (push, turn) = (p.push * k, (p.turn - o.cross(p.push)) * k);
                let side = push - z * push.dot(z);
                let here = side.cross(turn).dot(z) / side.dot(side).max(1e-12);
                let Some(i) = sits.get(&me).copied().or_else(|| near(here)) else { continue };
                let q = &mut now[i];
                (q.0, q.1, q.2, q.3) = (q.0 + push.dot(u), q.1 + push.dot(v), q.2 + push.dot(z), q.3 + turn.dot(z) / 1000.0);
                any = true;
            }
            for (m, (a, b, l, t)) in most.iter_mut().zip(now) {
                let r = a.hypot(b);
                if r > m.across { (m.across, m.toward) = (r, b.atan2(a).to_degrees()); }
                if l.abs() > m.along.abs() { m.along = l; }
                if t.abs() > m.twist.abs() { m.twist = t; }
            }
        }
        any.then_some((most, fast))
    }
    /// What the parts that a screw holds together push each other with while it runs: the most that pulls along it, and shoves across.
    pub fn felt_by(&self, screw: CompId) -> Option<(f64, f64)> {
        let own = self.fixed_to(screw);
        // what the head presses on and everything that hangs on it, without what is on the other side
        let (mut pull, mut shove, mut any) = (0.0f64, 0.0f64, false);
        for f in &self.mach.felt {
            let Some(at) = f.at.iter().find(|q| q.0 == screw).map(|q| q.1) else { continue };
            let z = at.transform().vector(Vec3::Z);
            let mut all = Vec3::ZERO;
            for p in &f.pushes { let (a, b) = (own.contains(&p.parts[0]), own.contains(&p.parts[1])); if a != b { all = all + p.push * if b { 1.0 } else { -1.0 }; any = true; } }
            pull = pull.max(all.dot(z).abs());
            shove = shove.max((all - z * all.dot(z)).norm());
        }
        any.then_some((pull, shove))
    }
}

/// The screws that a bolted joint is worked out for.
pub const BOLTS: [&str; 4] = ["iso4762", "iso4017", "iso7380", "iso10642"];
/// The steel of a bolted part that is nearest to a material of ours.
fn stuff_of(material: &str) -> &'static str {
    match material { "s235" | "" => "S235", "c45" => "C45", "42crmo4" | "17-4" => "42CrMo4", "steel" => "S355", "inox" | "316l" | "430" => "1.4301", "iron" => "GJL-250", "gjs400" => "GJS-400", "al7075" | "al2024" => "7075", "a380" | "zamak" | "az31" => "AlSi10Mg", "brass" | "bronze" | "copper" => "CuZn39Pb3", m => {
        use app_doc::materials::Group::*;
        match app_doc::tables::material(m).group { Aluminium => "6082", Steel | Titanium => "S355", Stainless => "1.4301", Iron => "GJL-250", Copper => "CuZn39Pb3", Plastic | Printed | Wood | Board | Glass => "POM", _ => "S235" }
    } }
}

/// A number of a page: where it is kept, what kind, the least and the most, and its name.
pub fn spot(a: &mut Asks, k: &str, i: usize) -> Option<(f64, Sort, f64, f64, Said)> { let mut r = None; with(a, k, i, |v, s, lo, hi, n| { r = Some((*v, s, lo, hi, n)); }); r }
fn with(a: &mut Asks, k: &str, i: usize, f: impl FnOnce(&mut f64, Sort, f64, f64, Said)) {
    use Sort::{Angle, Count, Length as Mm, Percent, Plain};
    const MUCH: f64 = 1e7;
    match a {
        Asks::Shaft(q) => match k {
            "speed" => f(&mut q.speed, Plain, 0.0, 200_000.0, say!("Speed in rpm")),
            "swings" => f(&mut q.swings, Plain, 0.0, 1.0, say!("How much of the twist swings")),
            "shock" => f(&mut q.shock, Plain, 1.0, 5.0, say!("Shocks")),
            "peak" => f(&mut q.peak, Plain, 1.0, 10.0, say!("The most, once in a while")),
            "rough" => f(&mut q.rough, Plain, 0.2, 200.0, say!("Roughness Rz in µm")),
            "safe" => f(&mut q.safe, Plain, 1.0, 20.0, say!("Safety")),
            "sag" => f(&mut q.sag, Count, 100.0, 100_000.0, say!("Sags at most 1/")),
            _ => { let Some(s) = q.seats.get_mut(i) else { return }; match k {
                "at" => f(&mut s.at, Mm, 0.0, 10_000.0, say!("Middle, from the left end")),
                "wide" => f(&mut s.wide, Mm, 0.5, 2_000.0, say!("Width")),
                "across" => f(&mut s.across, Plain, 0.0, MUCH, say!("Force across in N")),
                "toward" => f(&mut s.toward, Angle, -360.0, 360.0, say!("Its direction")),
                "along" => f(&mut s.along, Plain, -MUCH, MUCH, say!("Push along in N")),
                "twist" => f(&mut s.twist, Plain, -1e6, 1e6, say!("Torque in Nm")),
                "mass" => f(&mut s.mass, Plain, 0.0, 1e5, say!("Mass in kg")),
                "d" => f(&mut s.d, Mm, 0.0, 300.0, say!("Exactly ⌀, 0 for as needed")),
                _ => {}
            } }
        },
        Asks::Bearing(q) => match k {
            "hours" => f(&mut q.hours, Plain, 1.0, 1e6, say!("Lasts in hours")),
            "sure" => f(&mut q.sure, Percent, 90.0, 99.9, say!("So surely")),
            "shock" => f(&mut q.shock, Plain, 1.0, 5.0, say!("Shocks")),
            "bore" => f(&mut q.bore, Mm, 0.0, 300.0, say!("Shaft ⌀, 0 for any")),
            "outer" => f(&mut q.outer, Mm, 0.0, 1_000.0, say!("Outside at most, 0 for any")),
            "oil" => f(&mut q.oil, Plain, 2.0, 1_500.0, say!("Oil, mm²/s at 40 °C")),
            "warm" => f(&mut q.warm, Plain, -20.0, 200.0, say!("Gets as warm as, °C")),
            "worst" => if let Some(v) = q.worst.get_mut(i) { f(v, Plain, 0.0, MUCH, if i == 0 { say!("At rest across in N") } else { say!("At rest along in N") }) },
            _ => { let Some(s) = q.stretches.get_mut(i) else { return }; match k {
                "share" => f(&mut s.share, Plain, 0.0, 1e6, say!("Share of the time")),
                "speed" => f(&mut s.speed, Plain, 0.0, 200_000.0, say!("Speed in rpm")),
                "across" => f(&mut s.across, Plain, 0.0, MUCH, say!("Force across in N")),
                "along" => f(&mut s.along, Plain, 0.0, MUCH, say!("Push along in N")),
                _ => {}
            } }
        },
        Asks::Bolt(q) => match k {
            "circle" => f(&mut q.circle, Mm, 1.0, 10_000.0, say!("On a circle of ⌀")),
            "count" => { let mut n = f64::from(q.count); f(&mut n, Count, 1.0, 64.0, say!("How many")); q.count = n.round().clamp(1.0, 64.0) as u32; }
            "pull" => if let Some(v) = q.pull.get_mut(i) { f(v, Plain, -MUCH, MUCH, if i == 0 { say!("Pull at most in N") } else { say!("Pull at least in N") }) },
            "shove" => f(&mut q.shove, Plain, 0.0, MUCH, say!("Force across in N")),
            "twist" => f(&mut q.twist, Plain, 0.0, 1e6, say!("Torque in Nm")),
            "tilt" => f(&mut q.tilt, Plain, 0.0, 1e6, say!("Tilts it, in Nm")),
            "keep" => f(&mut q.keep, Plain, 0.0, MUCH, say!("Has to stay pressed, each, in N")),
            "scatter" => f(&mut q.scatter, Plain, 1.0, 4.0, say!("Tightening factor α_A")),
            "rubs" => f(&mut q.rubs, Plain, 0.03, 0.6, say!("Friction in the thread")),
            "parts rub" => f(&mut q.parts_rub, Plain, 0.03, 1.0, say!("Friction between the parts")),
            "rough" => f(&mut q.rough, Plain, 1.0, 160.0, say!("Roughness Rz in µm")),
            "enters" => f(&mut q.enters, Plain, 0.0, 1.0, say!("Where the pull enters, n")),
            "deep" => f(&mut q.deep, Mm, 0.0, 500.0, say!("Goes in by, 0 for 2·d")),
            "hotter" => if let Some(v) = q.hotter.get_mut(i) { f(v, Plain, -200.0, 500.0, if i == 0 { say!("Bolt gets warmer by, °C") } else { say!("Parts get warmer by, °C") }) },
            _ => { let Some(s) = q.layers.get_mut(i) else { return }; match k { "thick" => f(&mut s.thick, Mm, 0.1, 500.0, say!("Thickness")), "outer" => f(&mut s.outer, Mm, 1.0, 5_000.0, say!("Width around the bolt")), _ => {} } }
        },
        Asks::Spring(q) => { let nmm = q.winds == Winds::Twist; match k {
            "low" => f(&mut q.low, Plain, 0.0, MUCH, if nmm { say!("Low torque in Nmm") } else { say!("Low force in N") }),
            "high" => f(&mut q.high, Plain, 0.0, MUCH, if nmm { say!("High torque in Nmm") } else { say!("High force in N") }),
            "travel" => f(&mut q.travel, if nmm { Angle } else { Mm }, 0.0, 10_000.0, say!("Way between them")),
            "often" => f(&mut q.often, Plain, 1.0, 1e9, say!("How often")),
            "tube" => f(&mut q.tube, Mm, 0.0, 1_000.0, say!("Inside a tube of ⌀, 0 for none")),
            "rod" => f(&mut q.rod, Mm, 0.0, 1_000.0, say!("Over a rod of ⌀, 0 for none")),
            "length" => f(&mut q.length, Mm, 0.0, 5_000.0, say!("Length under the high force, 0 for any")),
            "legs" => if let Some(v) = q.legs.get_mut(i) { f(v, Mm, 0.0, 1_000.0, if i == 0 { say!("First leg") } else { say!("Second leg") }) },
            _ => {}
        } }
    }
}

impl App {
    /// The page of one kind. What is picked is looked at, otherwise something new is asked for.
    pub fn open_mach(&mut self, w: What) {
        self.close_howto();
        if self.asm().is_none() {
            // where this part already is put together with others, otherwise in a new assembly
            let own = self.work().filter(|w| w.part.is_bar().is_some() || w.part.is_coil().is_some()).map(|w| w.id);
            let at = own.and_then(|o| self.works.iter().filter_map(|w| Some((w.id, *w.asm.as_ref()?.doc.comps.iter().find(|c| c.1.of == Of::Part(o))?.0))).next());
            match at { Some((w, _)) => self.go(Some(w)), None => { let with = self.work().filter(|w| !w.shown.is_empty() || own.is_some()).map(|w| w.id); self.new_assembly(with); } }
            let c = own.and_then(|o| self.asm()?.doc.comps.iter().find(|c| c.1.of == Of::Part(o)).map(|c| *c.0));
            if let Some(c) = c { self.asm_pick(Some(On::Comp(CompId::new(c))), false); }
        }
        self.close_norms();
        self.close_fasten();
        self.asm_halt();
        (self.menu, self.ring, self.find, self.sheet) = (None, None, None, None);
        self.note_used(match w { What::Shaft => "shaft", What::Bearing => "bearing", What::Bolt => "boltjoint", What::Spring => "spring" });
        let Some(a) = self.asm() else { return };
        let c = a.comp();
        let known = c.and_then(|c| a.duty_of(c, Some(w)));
        let mut page = Mach { of: known, ask: w.begin(), on: vec![], seen: None, how: true, more: false, seat: None, pick: None };
        if known.is_none() && let Some(c) = c && let Some((ask, on)) = self.asked_by(w, c) { (page.ask, page.on) = (ask, on); }
        if known.is_none() && page.on.is_empty() && w == What::Bearing && let Some(c) = c && let Thing::Bar(b, _) = self.thing_of(c) && let Asks::Bearing(q) = &mut page.ask { q.bore = b.stages.first().map_or(0.0, |s| s.d); }
        if let Some(a) = self.asm_mut() { (a.joining, a.list, a.explode, a.apart, a.apart_to, a.run) = (None, false, false, 0.0, 0.0, None); a.mach.page = Some(page); }
        self.right = true;
        self.sized();
        self.mach_tick();
        self.dirty = true;
    }
    pub fn open_duty(&mut self, k: u32) {
        let Some((w, c)) = self.asm().and_then(|a| a.duty(k)).map(|d| (What::of(&d.asks), d.on.first().copied())) else { return };
        if let Some(c) = c { self.asm_pick(Some(On::Comp(CompId::new(c))), false); }
        self.open_mach(w);
        if let Some(p) = self.mach_page() { p.of = Some(k); }
        self.mach_tick();
    }
    pub fn close_mach(&mut self) -> bool { let is = self.asm_mut().is_some_and(|a| a.mach.page.take().is_some()); self.dirty |= is; is }
    pub fn mach_page(&mut self) -> Option<&mut Mach> { self.asm_mut()?.mach.page.as_mut() }
    /// What a component already is, as the answer to a question of that kind.
    fn asked_by(&self, w: What, c: CompId) -> Option<(Asks, Vec<u32>)> {
        let a = self.asm()?;
        let same = || a.doc.comps.iter().filter(|(_, q)| q.of == *a.doc.of(c)).map(|q| *q.0).collect::<Vec<u32>>();
        match (w, self.thing_of(c)) {
            (What::Shaft, Thing::Bar(b, _)) => {
                let l = b.long();
                let wide = |x: f64| (l * x).min(20.0);
                Some((Asks::Shaft(AskShaft { seats: vec![Seat { sits: Sits::Bearing, at: wide(0.2) / 2.0, wide: wide(0.2), fixed: true, ..Seat::default() }, Seat { at: l / 2.0, wide: wide(0.3), ..Seat::default() }, Seat { sits: Sits::Bearing, at: l - wide(0.2) / 2.0, wide: wide(0.2), ..Seat::default() }], ..AskShaft::default() }), vec![c.number()]))
            }
            (What::Spring, Thing::Coil(s, z)) => {
                // as it is: pressed to three quarters of its way
                let mut q = AskSpring { winds: s.winds.clone(), ends: s.ends.clone(), legs: s.legs, ..AskSpring::default() };
                let w = app_bear::spring::wire(&q.wire)?;
                let k = q.work();
                let rate = match s.winds { Winds::Push => s.push(&z).check(w, &k).rate, Winds::Pull => s.pull(&z).check(w, &k).rate, Winds::Twist => s.twist(&z).check(w, &k).rate };
                let way = match s.winds { Winds::Push => (z.free - s.push(&z).flat()) * 0.6, Winds::Pull => z.turns * z.d, Winds::Twist => 60.0 };
                q.travel = (way * 0.6 * 10.0).round() / 10.0;
                q.low = (s.start + rate * way * 0.3).round();
                q.high = (q.low + rate * q.travel).round().max(q.low + 1.0);
                Some((Asks::Spring(q), vec![c.number()]))
            }
            (What::Bearing, Thing::Norm(n, _)) => { let r = Rolls::of(&n.of)?; let b = app_bear::bearing::find(&n.size)?; Some((Asks::Bearing(AskBearing { rolls: r, bore: b.bore, ..AskBearing::default() }), vec![c.number()])) }
            (What::Bolt, Thing::Norm(n, long)) if BOLTS.contains(&&*n.of) => {
                let (layers, into) = self.clamped(c, long);
                let on = same();
                // on which circle they stand
                let at: Vec<Vec3> = on.iter().map(|c| a.doc.mech.world(CompId::new(*c)).at).collect();
                let mid = at.iter().fold(Vec3::ZERO, |s, p| s + *p) * (1.0 / at.len().max(1) as f64);
                let circle = 2.0 * at.iter().map(|p| p.dist(mid)).sum::<f64>() / at.len().max(1) as f64;
                let mut q = AskBolt { hex: n.of == "iso4017", size: String::new(), count: on.len().max(1) as u32, circle: if on.len() > 1 { (circle * 10.0).round() / 10.0 } else { 80.0 }, nut: into.is_none(), ..AskBolt::default() };
                if !layers.is_empty() { q.layers = layers; }
                if let Some(m) = into { q.into = m; }
                Some((Asks::Bolt(q), on))
            }
            _ => None,
        }
    }
    /// What a screw holds together, by the holes on its axis: how thick, how wide around it, of what. And what its thread sits in, if it is no nut.
    fn clamped(&self, c: CompId, long: f64) -> (Vec<Clamped>, Option<String>) {
        let Some(a) = self.asm() else { return (vec![], None) };
        let t = a.doc.mech.world(c).transform();
        let x = Axis { o: t.point(Vec3::ZERO), z: t.vector(Vec3::Z) };
        let known = self.known();
        let f = a.field(&known);
        let d = self.norm_of(c).and_then(|n| n.make()).and_then(|m| m.thread().map(|q| q.0.d)).unwrap_or(5.0);
        let mut l: Vec<(f64, f64, f64, CompId, usize)> = vec![];
        for q in f.on_axis(&x).iter().filter(|q| q.hollow && self.norm_of(q.comp).is_none()) {
            let (lo, hi) = (q.lo.max(-long), q.hi.min(0.5));
            if hi - lo < 0.2 { continue; }
            match l.iter_mut().find(|k| k.3 == q.comp) { Some(k) => { (k.0, k.1) = (k.0.min(lo), k.1.max(hi)); k.2 = k.2.min(q.dlo.min(q.dhi)); } None => l.push((lo, hi, q.dlo.min(q.dhi), q.comp, q.piece)) }
        }
        l.sort_by(|a, b| b.1.total_cmp(&a.1));
        let (mut out, mut into) = (vec![], None);
        for (lo, hi, hole, _, piece) in l {
            let p = &a.pieces[piece];
            let of = stuff_of(&p.is().material);
            if hole < 0.97 * d { into = Some(of.to_string()); continue; }
            // as wide as the part is around the screw, on its narrower side
            let b = p.is().shown.seen.mesh.bounds.size();
            let back = a.stands(p).inverse();
            let z = back.vector(x.z);
            let wide = [(b.x, z.x), (b.y, z.y), (b.z, z.z)].iter().filter(|q| q.1.abs() < 0.7).map(|q| q.0).fold(f64::INFINITY, f64::min);
            out.push(Clamped { thick: ((hi - lo) * 100.0).round() / 100.0, outer: if wide.is_finite() { (wide * 10.0).round() / 10.0 } else { 40.0 }, of: of.into() });
        }
        (out, into)
    }
    /// What stands there, worked out.
    pub fn thing_of(&self, c: CompId) -> Thing {
        let Some(Of::Part(p)) = self.asm().map(|a| a.doc.of(c)) else { return Thing::None };
        let Some(w) = self.works.iter().find(|w| w.id == *p) else { return Thing::None };
        let num = |n: &Num| w.vals.of(&n.0).or_else(|e| n.0.parse().map_err(|_| e));
        if let Some((_, b)) = w.part.is_bar() { return Thing::Bar(b.clone(), num(&b.bore).unwrap_or(0.0)); }
        if let Some((_, s)) = w.part.is_coil() { return s.sizes(&mut |n| num(n)).map_or(Thing::None, |z| Thing::Coil(s.clone(), z)); }
        if let Some((_, n)) = w.part.is_norm() { return Thing::Norm(n.clone(), num(&n.len).unwrap_or(0.0)); }
        Thing::None
    }

    // ---- what it comes to ----
    /// What is asked, with the loads of the shaft a bearing sits on.
    fn full(&self, a: &Asm, q: &Asks) -> Asks {
        let Asks::Bearing(b) = q else { return q.clone() };
        let (Some(s), Some(Asks::Shaft(of))) = (a.mach.told.get(&b.shaft), a.duty(b.shaft).map(|d| &d.asks)) else { return q.clone() };
        let Some(c) = s.2.carries.get(b.nth as usize) else { return q.clone() };
        let mut b = b.clone();
        b.stretches = vec![app_doc::machine::Stretch { share: 1.0, speed: of.speed, across: c[2], along: c[3] }];
        b.bore = c[4];
        Asks::Bearing(b)
    }
    /// Works out again what has changed since the last look.
    pub fn mach_tick(&mut self) {
        let Some(a) = self.asm() else { return };
        if a.doc.duties.is_empty() && a.mach.page.is_none() && a.mach.told.is_empty() && a.mach.wait.is_none() { return; }
        // shafts first: bearings go by them
        let mut all: Vec<u32> = a.doc.duties.keys().copied().collect();
        all.sort_by_key(|k| !matches!(a.doc.duties[k].asks, Asks::Shaft(_)));
        let mut news = false;
        for k in all {
            let Some(a) = self.asm() else { return };
            let Some(d) = a.duty(k) else { continue };
            let (ask, is) = (self.full(a, &d.asks), d.on.first().map_or(Thing::None, |c| self.thing_of(CompId::new(*c))));
            if a.mach.told.get(&k).is_some_and(|t| t.0 == ask && t.1 == is) { continue; }
            let t = Arc::new(duty::answer(&ask, &is));
            if let Some(a) = self.asm_mut() { a.mach.told.insert(k, (ask, is, t)); }
            news = true;
        }
        let Some(a) = self.asm() else { return };
        if let Some(p) = &a.mach.page {
            let gone = p.of.is_some_and(|k| a.duty(k).is_none()) || a.joining.is_some() || a.list || a.play.is_some() || a.explode || a.run.is_some() || a.howto.is_some() || a.cables.making.is_some() || self.norms.is_some() || self.fasten_on();
            if gone { self.close_mach(); } else {
                let now = match p.of { Some(k) => a.mach.told.get(&k).cloned(), None => { let (ask, is) = (self.full(a, &p.ask), p.on.first().map_or(p.pick.clone().unwrap_or(Thing::None), |c| self.thing_of(CompId::new(*c)))); if p.seen.as_ref().is_some_and(|s| s.0 == ask && s.1 == is) { p.seen.clone() } else { let t = Arc::new(duty::answer(&ask, &is)); Some((ask, is, t)) } } };
                if let Some(p) = self.mach_page() { news |= match (&p.seen, &now) { (Some(a), Some(b)) => !Arc::ptr_eq(&a.2, &b.2), (None, None) => false, _ => true }; p.seen = now; }
            }
        }
        self.mach_waits();
        let t = self.t;
        let Some(w) = self.work_mut() else { return };
        let Some(a) = &mut w.asm else { return };
        let had = a.mach.told.len();
        a.mach.told.retain(|k, _| a.doc.duties.contains_key(k));
        news |= had != a.mach.told.len();
        if news {
            a.mach.weak = a.doc.duties.iter().filter(|(k, _)| a.mach.told.get(k).is_some_and(|t| t.2.holds() == Some(false))).flat_map(|d| d.1.on.iter().map(|c| CompId::new(*c))).collect();
            w.paint_asm(t, false);
            self.dirty = true;
        }
    }
    /// Screws that Fasten has put in belong to the joint that was asked for.
    fn mach_waits(&mut self) {
        let Some(a) = self.asm() else { return };
        let Some(q) = &a.mach.wait else { return };
        let new: Vec<u32> = a.doc.mech.components().iter().map(|c| c.id).filter(|c| a.duty_of(*c, Some(What::Bolt)).is_none() && self.norm_of(*c).is_some_and(|n| BOLTS.contains(&&*n.of))).map(CompId::number).collect();
        let on = self.fasten_on();
        if new.is_empty() { if !on && let Some(a) = self.asm_mut() { a.mach.wait = None; } return; }
        let mut q = AskBolt { size: String::new(), ..q.clone() };
        // what it really goes through
        if let Some(c) = new.first().map(|c| CompId::new(*c)) && self.shapes_ready() { let long = match self.thing_of(c) { Thing::Norm(_, l) => l, _ => 0.0 }; let (l, into) = self.clamped(c, long); if !l.is_empty() { q.layers = l; q.nut = into.is_none(); if let Some(m) = into { q.into = m; } } }
        let old = a.doc.duties.iter().find(|(_, d)| matches!(&d.asks, Asks::Bolt(b) if AskBolt { layers: q.layers.clone(), nut: q.nut, into: q.into.clone(), ..b.clone() } == q)).map(|d| *d.0);
        self.asm_edit(|d| { match old.and_then(|k| d.duties.get_mut(&k)) { Some(o) => o.on.extend(new), None => { let k = free(&d.duties); d.duties.insert(k, Duty { on: new, asks: Asks::Bolt(q), ..Duty::default() }); } } Ok(()) });
    }

    // ---- what is asked ----
    /// Changes what is asked. In the assembly that is one step to undo, before that it is only a question.
    pub fn mach_ask(&mut self, f: impl FnOnce(&mut Asks)) {
        self.dirty = true;
        let Some(p) = self.mach_page() else { return };
        match p.of { Some(k) => { self.asm_edit(|d| { if let Some(d) = d.duties.get_mut(&k) { f(&mut d.asks); } Ok(()) }); } None => { p.pick = None; f(&mut p.ask); } }
        self.mach_tick();
    }
    pub fn mach_info(&self, k: &'static str, i: u8) -> Option<Info> {
        if k == "stage long" || k == "stage d" || k == "stage round" {
            let Thing::Bar(b, _) = self.mach_is()? else { return None };
            let s = b.stages.get(i as usize)?;
            let (value, min, name) = match k { "stage long" => (s.long, 0.1, say!("Length")), "stage d" => (s.d, 0.5, Said::name("⌀")), _ => (s.round, 0.0, say!("Radius to the next")) };
            return Some(Info { value, sign: "", kind: Sort::Length, min, max: 20_000.0, sum: None, drives: None, name: name.into() });
        }
        let mut a = self.asm()?.asked()?.clone();
        let (value, kind, min, max, name) = spot(&mut a, k, i as usize)?;
        Some(Info { value: app_doc::sums::round4(value), sign: "", kind, min, max, sum: None, drives: None, name: name.into() })
    }
    pub fn mach_set(&mut self, k: &'static str, i: u8, v: f64) -> Result<(), Said> {
        self.dirty = true;
        if k.starts_with("stage ") { return self.mach_part(move |p| { if let Some(Does::Shaft(b)) = p.steps.first_mut().map(|s| &mut Arc::make_mut(s).does) && let Some(s) = b.stages.get_mut(i as usize) { match k { "stage long" => s.long = v, "stage d" => s.d = v, _ => s.round = v } } }, false); }
        let Some(p) = self.mach_page() else { return Ok(()) };
        let put = |a: &mut Asks| with(a, k, i as usize, |x, _, _, _, _| *x = v);
        match p.of { Some(n) => self.asm_change(|d| { if let Some(d) = d.duties.get_mut(&n) { put(&mut d.asks); } Ok(()) })?, None => { p.pick = None; put(&mut p.ask); } }
        self.mach_tick();
        Ok(())
    }
    /// The thing on the open page, as it stands in the assembly.
    pub fn mach_is(&self) -> Option<Thing> { let a = self.asm()?; let p = a.mach.page.as_ref()?; let c = match p.of { Some(k) => a.duty(k)?.on.first(), None => p.on.first() }?; Some(self.thing_of(CompId::new(*c))) }
    /// Changes the part of the open page, in the same step as the assembly.
    fn mach_part(&mut self, f: impl FnOnce(&mut Part), done: bool) -> Result<(), Said> {
        let Some(p) = self.asm().and_then(|a| a.mach.page.as_ref()) else { return Ok(()) };
        let (k, c) = (p.of, match p.of { Some(k) => self.asm().and_then(|a| a.duty(k)).and_then(|d| d.on.first().copied()), None => p.on.first().copied() });
        let Some(c) = c else { return Ok(()) };
        self.part_with(k, c, f, done)
    }
    fn part_with(&mut self, k: Option<u32>, c: u32, f: impl FnOnce(&mut Part), done: bool) -> Result<(), Said> {
        let Some(Of::Part(id)) = self.asm().map(|a| a.doc.of(CompId::new(c)).clone()) else { return Ok(()) };
        let Some(w) = self.works.iter_mut().find(|w| w.id == id) else { return Ok(()) };
        let was = w.mark();
        w.past.begin(&was);
        f(&mut w.part);
        w.changed();
        let now = w.mark();
        w.past.end(&now);
        let with = vec![(id, w.past.depth())];
        if let Some(k) = k { self.asm_change(|d| { if let Some(d) = d.duties.get_mut(&k) { d.made += 1; } Ok(()) })?; if let Some(w) = self.work_mut() { w.ties.extend(with); } }
        if done { self.settle(); }
        self.asm_again(false);
        self.mach_tick();
        self.dirty = true;
        Ok(())
    }

    // ---- into the assembly ----
    /// Takes one of those that would do too, and what it is made of along with it.
    pub fn mach_take(&mut self, k: &duty::Pick) {
        let wide = self.wide_enough();
        let (mut k, mut thick) = (k.clone(), false);
        let had = |q: &AskShaft| q.seats.iter().filter(|s| s.d > 0.0).count();
        if let Some((q, t)) = wide && let Some(a) = self.asm() && let Some(d) = a.mach.page.as_ref().and_then(|p| p.of) {
            thick = matches!(a.asked(), Some(Asks::Shaft(o)) if had(o) != had(&q) || o.seats.iter().zip(&q.seats).any(|(a, b)| a.d != b.d));
            k.thing = t;
            self.asm_change(|a| { if let Some(d) = a.duties.get_mut(&d) { d.asks = Asks::Shaft(q); } Ok(()) }).ok();
            self.mach_tick();
        }
        let k = &k;
        let grade = k.name.english().rsplit(", ").next().unwrap_or_default().to_string();
        let wire = app_bear::spring::WIRES.iter().find(|w| w.name == k.name).map(|w| w.key);
        let there = self.asm().and_then(|a| a.mach.page.as_ref()).is_some_and(|p| p.of.is_some() || !p.on.is_empty());
        let bolt = matches!(self.asm().and_then(Asm::asked), Some(Asks::Bolt(_)));
        let of = |q: &mut Asks| match q { Asks::Bolt(q) => { q.grade = grade.clone(); if let (Thing::Norm(n, _), false) = (&k.thing, there) { q.size = n.size.clone(); } } Asks::Spring(q) => if let Some(w) = wire { q.wire = w.into(); }, Asks::Bearing(q) => if let Thing::Norm(n, _) = &k.thing && let Some(r) = Rolls::of(&n.of) { q.rolls = r; }, Asks::Shaft(_) => {} };
        let same = self.asm().and_then(Asm::asked).is_none_or(|q| { let mut n = q.clone(); of(&mut n); n == *q });
        if !same { match self.asm().and_then(|a| a.mach.page.as_ref()?.of) { Some(k) => { self.asm_change(|d| { if let Some(d) = d.duties.get_mut(&k) { of(&mut d.asks); } Ok(()) }).ok(); self.mach_tick(); } None => self.mach_ask(of) } }
        if there { if let Some(a) = self.asm_mut() { a.mach.many = true; } if !bolt || self.mach_is().is_some_and(|i| i != k.thing) { self.mach_put(Some(k.thing.clone())); } self.mach_follow(); if let Some(a) = self.asm_mut() { a.mach.many = false; } self.settle(); if thick { self.tell(say!("Thicker where a bearing sits, so that one holds there. The width stands at that place, and you can change it"), None); } return; }
        if let Some(p) = self.mach_page() { p.pick = (!bolt).then(|| k.thing.clone()); }
        self.mach_tick();
        self.dirty = true;
    }
    /// Where no bearing can do it on the shaft that is proposed: what to ask instead, with just enough width there, and the shaft that comes of it.
    fn wide_enough(&self) -> Option<(AskShaft, Thing)> {
        let a = self.asm()?;
        let k = a.mach.page.as_ref()?.of?;
        let Asks::Shaft(q) = a.asked()? else { return None };
        let mut q = q.clone();
        q.seats.sort_by(|a, b| a.at.total_cmp(&b.at));
        let mut out = None;
        for _ in 0..12 {
            let told = duty::answer(&Asks::Shaft(q.clone()), &Thing::None);
            let mut more = false;
            for (i, c) in told.carries.iter().enumerate() {
                let Some(Asks::Bearing(b)) = a.bearing_at(k, i as u32).and_then(|b| a.duty(b)).map(|d| &d.asks) else { continue };
                let on = |bore: f64| Asks::Bearing(AskBearing { stretches: vec![app_doc::machine::Stretch { share: 1.0, speed: q.speed, across: c[2], along: c[3] }], bore, ..b.clone() });
                let (d, w) = std::iter::once(c[4]).chain(app_bear::shaft::BORES.iter().copied().filter(|d| *d > c[4] + 1e-6)).find_map(|d| { let (Thing::Norm(n, _), _) = holds(&on(d))? else { return None }; Some((d, app_bear::bearing::find(&n.size)?.wide)) })?;
                let s = q.seats.iter_mut().filter(|s| s.sits == Sits::Bearing).nth(i)?;
                if d > c[4] + 1e-6 { (s.d, more) = (d, true); }
                if w > s.wide + 1e-6 { (s.wide, more) = (w, true); }
                if more { break; }
            }
            if !more { return out.zip(told.thing); }
            out = Some(q.clone());
        }
        None
    }
    /// A shaft has become another one: bearings that do not fit onto it any more, or are too weak, become the right ones of their kind, as part of the same step.
    fn mach_follow(&mut self) {
        let Some((k, n)) = self.asm().and_then(|a| { let p = a.mach.page.as_ref()?; let k = p.of?; matches!(a.asked()?, Asks::Shaft(_)).then(|| a.mach.told.get(&k).map(|t| (k, t.2.carries.clone())))? }) else { return };
        let Some(a) = self.asm_mut() else { return };
        a.mach.many = true;
        let mut none = 0;
        let mut other = None;
        for (i, c) in n.iter().enumerate() {
            let Some(a) = self.asm() else { break };
            let Some(b) = a.bearing_at(k, i as u32) else { continue };
            let Some((ask, is, told)) = a.mach.told.get(&b).cloned() else { continue };
            let fits = matches!(&is, Thing::Norm(q, _) if app_bear::bearing::find(&q.size).is_some_and(|q| (q.bore - c[4]).abs() < 1e-6));
            let to = if fits && told.holds() != Some(false) { is } else if let Some((t, r)) = holds(&ask) { if matches!(&is, Thing::Norm(q, _) if Rolls::of(&q.of) != Some(r.clone())) { other = Some(r.clone()); } t } else { none += 1; continue };
            self.open_duty(b);
            self.mach_put(Some(to));
        }
        self.open_duty(k);
        if let Some(a) = self.asm_mut() { a.mach.many = false; }
        if none > 0 { self.tell(say!("For one of its bearings nothing holds. Give it a thicker shaft or a shorter life"), None); } else if let Some(r) = other { self.tell(say!("Balls are too weak there, so this takes another kind: {}", Said::known(duty::rolls_name(&r)).inside()), None); }
    }
    /// Puts in what is proposed, or lets what is there become that. From then on it is looked after.
    pub fn mach_put(&mut self, t: Option<Thing>) {
        let Some(a) = self.asm() else { return };
        let Some(p) = &a.mach.page else { return };
        let Some(ask) = a.asked().cloned() else { return };
        let Some(thing) = t.or_else(|| p.seen.as_ref().and_then(|s| s.2.thing.clone())) else { self.tell(say!("There is nothing yet that holds"), None); return };
        let (of, mut on) = (p.of, match p.of { Some(k) => a.duty(k).map_or(vec![], |d| d.on.clone()), None => p.on.clone() });
        let mut ask = ask;
        // the grade and the wire belong to what was chosen
        if let (Asks::Bolt(q), Thing::Norm(n, _)) = (&mut ask, &thing) && on.is_empty() { q.size = n.size.clone(); self.mach_fasten(q.clone()); return; }
        if let (Asks::Bearing(q), Thing::Norm(n, _)) = (&mut ask, &thing) && let Some(r) = Rolls::of(&n.of) { q.rolls = r; }
        if let (Asks::Shaft(q), Thing::Bar(..)) = (&mut ask, &thing) { let (mut l, _) = duty::seats(&AskShaft { seats: q.seats.iter().map(|s| Seat { twist: 0.0, ..s.clone() }).collect(), ..q.clone() }); for (n, o) in l.iter_mut().zip({ let mut o = q.seats.clone(); o.sort_by(|a, b| a.at.total_cmp(&b.at)); o }) { n.twist = o.twist; } let start = duty::begins(&l); for s in &mut l { s.at -= start; } q.seats = l; }
        let first = on.first().copied();
        let (part, name) = match &thing {
            Thing::Bar(b, _) => { let Asks::Shaft(q) = &ask else { return }; (Some(Part::of_bar(word!("Shaft"), steel_of(&q.steel), b.clone())), word!("Shaft").to_string()) }
            Thing::Coil(c, _) => { let Asks::Spring(q) = &ask else { return }; (Some(Part::of_coil(c.winds.name(), if q.wire == "1.4310" { "inox" } else if q.wire == "CuSn6" { "bronze" } else { "steel" }, c.clone())), c.winds.name().to_string()) }
            Thing::Norm(n, l) => (None, n.short(Some(*l)).into()),
            Thing::None => return,
        };
        let new = match (part, first, &thing) {
            // its part changes and stays the same part
            (Some(new), Some(c), _) if !matches!(self.thing_of(CompId::new(c)), Thing::None | Thing::Norm(..)) => {
                let does = new.steps[0].does.clone();
                let material = new.material.clone();
                let r = self.part_with(of, c, |p| { if let Some(s) = p.steps.first_mut().map(Arc::make_mut) { s.does = match (does, &s.does) { (Does::Shaft(n), Does::Shaft(o)) => Does::Shaft(Bar { on: o.on.clone(), x: o.x.clone(), y: o.y.clone(), flip: o.flip, ..n }), (Does::Spring(n), Does::Spring(o)) => Does::Spring(app_doc::machine::Coil { on: o.on.clone(), x: o.x.clone(), y: o.y.clone(), flip: o.flip, left: o.left, ..n }), (n, _) => n }; } p.material = material; }, false);
                if let Err(e) = r { self.tell(&e, None); return; }
                None
            }
            (Some(new), _, _) => { let used = |n: &str| self.works.iter().any(|w| w.part.name == n); let name = (1..).map(|i| if i == 1 { new.name.clone() } else { format!("{} {i}", new.name) }).find(|n| !used(n)).unwrap_or_default(); let id = self.add_work(Part { name, ..new }); Some(id) }
            (None, _, Thing::Norm(n, _)) => Some(self.norm_part(n)),
            _ => None,
        };
        // a bearing of a shaft stands where its seat is, and turns on it
        let seat = match &ask { Asks::Bearing(q) if q.shaft > 0 => self.seat_of(q.shaft, q.nth as usize), _ => None };
        let wide = match &thing { Thing::Norm(n, _) => app_bear::bearing::find(&n.size).map(|b| b.wide), _ => None };
        let place = seat.as_ref().zip(wide).map(|((shaft, at, left), w)| { let t = Place { turn: if *left { [1.0, 0.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0, 0.0] }, at: Vec3::new(0.0, 0.0, if *left { at - w / 2.0 } else { at + w / 2.0 }) }; (*shaft, t) });
        let made = self.asm_edit(|d| {
            if let Some(id) = new {
                if on.is_empty() {
                    let at = place.as_ref().map_or(Place::HOME, |(s, t)| t.then(&d.mech.world(*s)));
                    let c = d.insert(&name, Comp { of: Of::Part(id), ..Comp::default() }, at);
                    if let Some((s, t)) = &place { let f = t.transform(); let n = d.free_joint(super::kind_name(&Kind::Turning).english()); d.mech.tie(Kind::Turning.between(Connector::new(*s, f.point(Vec3::ZERO), f.vector(Vec3::Z), f.vector(Vec3::X)), Connector::new(c, Vec3::ZERO, Vec3::Z, Vec3::X)).flip(false).start(0.0).name(n)).map_err(|e| e.why)?; }
                    on.push(c.number());
                } else { for c in &on { if let Some(q) = d.comps.get_mut(c) { q.of = Of::Part(id); } let to = d.free_name(&name); d.mech.rename(CompId::new(*c), to).ok(); } }
            }
            // another width, or another place on its shaft
            if let (Some((s, t)), Some(c)) = (&place, first) {
                let (s, c, f) = (*s, CompId::new(c), t.transform());
                let at = t.then(&d.mech.world(s));
                let l: Vec<_> = d.mech.joints_of(c).filter(|j| (j.a.on == s || j.b.on == s) && j.kind == Kind::Turning).map(|j| j.id).collect();
                if !l.is_empty() { d.mech.set_world(c, at).map_err(|e| e.why)?; }
                for j in l { d.mech.edit(j, |j| { let q = Connector::new(s, f.point(Vec3::ZERO), f.vector(Vec3::Z), f.vector(Vec3::X)); if j.a.on == s { j.a = q; } else { j.b = q; } }).map_err(|e| e.why)?; }
            }
            let k = of.unwrap_or_else(|| free(&d.duties));
            let made = d.duties.get(&k).map_or(0, |d| d.made);
            d.duties.insert(k, Duty { on: on.clone(), made, asks: ask.clone() });
            // the shaft makes room for the width of its new bearing
            if let (Asks::Bearing(q), Some(w)) = (&ask, wide) && let Some(Duty { asks: Asks::Shaft(s), .. }) = d.duties.get_mut(&q.shaft) && let Some(x) = s.seats.iter_mut().filter(|x| x.sits == Sits::Bearing).nth(q.nth as usize) { x.wide = w; }
            Ok((k, on.clone()))
        });
        let Some((k, on)) = made else { return };
        if let Some(a) = self.asm_mut() { if let Some(p) = &mut a.mach.page { (p.of, p.seen) = (Some(k), None); } if new.is_some() && place.is_none() && first.is_none() && a.doc.mech.components().len() > 1 { a.mach_fresh(&on); } }
        if let Some(w) = self.work_mut() { w.own_view = true; }
        self.asm_again(true);
        if let Some(c) = on.first() { self.asm_pick(Some(On::Comp(CompId::new(*c))), false); }
        self.mach_tick();
    }
    /// The bearings of a shaft one after the other: the smallest for each, put onto it.
    pub fn mach_bearings(&mut self, rolls: Rolls) {
        let Some((k, n)) = self.asm().and_then(|a| { let k = a.mach.page.as_ref()?.of?; Some((k, a.mach.told.get(&k)?.2.carries.len())) }) else { return };
        let mut none = 0;
        let mut other = None;
        // all of them are one step back
        if let Some(a) = self.asm_mut() { a.mach.many = true; }
        for i in 0..n {
            if self.asm().is_some_and(|a| a.bearing_at(k, i as u32).is_some()) { continue; }
            let Some(Asks::Shaft(s)) = self.asm().and_then(|a| a.duty(k)).map(|d| d.asks.clone()) else { break };
            let mut ask = AskBearing { rolls: rolls.clone(), shaft: k, nth: i as u32, shock: s.shock, ..AskBearing::default() };
            if let Some((_, r)) = self.asm().map(|a| self.full(a, &Asks::Bearing(ask.clone()))).as_ref().and_then(holds) { if r != rolls { other = Some(r.clone()); } ask.rolls = r; }
            if let Some(p) = self.mach_page() { (p.of, p.on, p.ask, p.seen, p.pick) = (None, vec![], Asks::Bearing(ask), None, None); }
            self.mach_tick();
            if self.asm().and_then(Asm::mach_told).is_some_and(|t| t.holds() == Some(true)) { self.mach_put(None); } else { none += 1; }
        }
        self.mach_turns(k);
        if let Some(a) = self.asm_mut() { a.mach.many = false; }
        self.settle();
        self.open_duty(k);
        if none > 0 { self.tell(if none == 1 { say!("For one of them nothing holds. Try a thicker shaft") } else { say!("Nothing holds on it. Try a thicker shaft") }, None); } else if let Some(r) = other { self.tell(say!("Balls are too weak there, so this takes another kind: {}", Said::known(duty::rolls_name(&r)).inside()), None); }
    }
    /// A shaft that stands on the ground only because it came first turns in its bearings from now on, and those stand still.
    fn mach_turns(&mut self, k: u32) {
        let Some(a) = self.asm() else { return };
        let Some(c) = a.duty(k).and_then(|d| d.on.first()).map(|c| CompId::new(*c)) else { return };
        let rings: Vec<CompId> = a.doc.duties.values().filter(|d| matches!(&d.asks, Asks::Bearing(b) if b.shaft == k)).flat_map(|d| d.on.iter().map(|c| CompId::new(*c))).collect();
        let m = &a.doc.mech;
        if rings.len() < 2 || m.component(c).is_none_or(|q| !q.ground) || m.components().len() != rings.len() + 1 { return; }
        self.asm_edit(|d| { d.mech.set_ground(c, false).map_err(|e| e.why)?; for r in &rings { d.mech.set_ground(*r, true).map_err(|e| e.why)?; } Ok(()) });
    }
    /// The page for one bearing of a shaft.
    pub fn mach_bearing(&mut self, k: u32, i: u32) {
        if let Some(b) = self.asm().and_then(|a| a.bearing_at(k, i)) { self.open_duty(b); return; }
        self.asm_pick(None, false);
        self.open_mach(What::Bearing);
        if let Some(p) = self.mach_page() { p.ask = Asks::Bearing(AskBearing { shaft: k, nth: i, ..AskBearing::default() }); }
        self.mach_tick();
    }
    /// The shaft, the place of its n-th bearing from its left end, and whether that is the left side.
    fn seat_of(&self, k: u32, n: usize) -> Option<(CompId, f64, bool)> {
        let d = self.asm()?.duty(k)?;
        let Asks::Shaft(q) = &d.asks else { return None };
        let (l, _) = duty::seats(q);
        let at = l.iter().filter(|s| s.sits == Sits::Bearing).nth(n)?.at - duty::begins(&l);
        Some((CompId::new(*d.on.first()?), at, n == 0))
    }
    /// Lets Fasten put the screws in, in the size that was proposed.
    fn mach_fasten(&mut self, q: AskBolt) {
        let Some(size) = app_doc::tables::screw(&q.size).map(|s| s.name) else { return };
        if self.asm().is_none_or(|a| a.pieces.is_empty()) { self.tell(say!("There is nothing to screw together yet. Insert the parts first, then this finds its holes"), None); return; }
        self.close_mach();
        self.open_fasten();
        let (hex, nut) = (q.hex, q.nut);
        self.last.fasten.style.head = if hex { "iso4017" } else { "iso4762" };
        (self.last.fasten.ask.size, self.last.fasten.ask.hold) = (Some(size), if nut { Hold::Nut } else { Hold::Thread });
        if let Some(a) = self.asm_mut() { a.mach.wait = Some(q); a.fast.again(); }
        self.tell(say!("Click where the parts touch. {size} is set, and what you put in is looked after"), None);
    }
    /// What is asked is not looked after any more. The part stays.
    pub fn mach_forget(&mut self) {
        let Some(k) = self.asm().and_then(|a| a.mach.page.as_ref()?.of) else { return };
        self.close_mach();
        self.asm_edit(|d| { d.duties.remove(&k); Ok(()) });
        self.mach_tick();
    }
    /// The places and weights of what sits on a shaft, as it stands in the assembly.
    pub fn mach_read(&mut self) {
        let Some(a) = self.asm() else { return };
        let Some(p) = &a.mach.page else { return };
        let (Some(c), Some(Asks::Shaft(q))) = (match p.of { Some(k) => a.duty(k).and_then(|d| d.on.first().copied()), None => p.on.first().copied() }, a.asked()) else { return };
        let c = CompId::new(c);
        let mut l = q.seats.clone();
        let start = duty::begins(&l);
        for s in &mut l { s.at -= start; }
        let mut n = 0;
        for o in a.fixed_to(c).into_iter().filter(|o| *o != c && a.pieces.iter().any(|p| p.comp == *o)) {
            // rings and keys carry nothing
            if self.norm_of(o).is_some_and(|n| !n.family().is_some_and(|f| f.rolls().is_some())) { continue; }
            let Some((lo, hi)) = a.along(c, o) else { continue };
            let (at, wide, mass) = ((lo + hi) / 2.0, hi - lo, a.mass(Some(o)).1 / 1000.0);
            n += 1;
            match l.iter_mut().filter(|s| s.sits != Sits::Bearing && (s.at - at).abs() < (s.wide + wide) / 2.0).min_by(|x, y| (x.at - at).abs().total_cmp(&(y.at - at).abs())) { Some(s) => (s.at, s.wide, s.mass) = (at, wide, mass), None => l.push(Seat { at, wide, mass, ..Seat::default() }) }
        }
        if n == 0 { self.tell(say!("Nothing is fixed to this shaft yet. Join something to it with a rigid joint"), None); return; }
        for s in &mut l { for v in [&mut s.at, &mut s.wide, &mut s.mass] { *v = (*v * 1000.0).round() / 1000.0; } }
        self.mach_ask(|q| if let Asks::Shaft(q) = q { q.seats = l; });
        self.tell_done(say!("{n} part on this shaft read|{n} parts on this shaft read"));
    }
    /// The loads that the last run of Simulate showed.
    pub fn mach_loads(&mut self) {
        let Some(a) = self.asm() else { return };
        let Some(p) = &a.mach.page else { return };
        let c = match p.of { Some(k) => a.duty(k).and_then(|d| d.on.first().copied()), None => p.on.first().copied() };
        let (Some(c), Some(ask)) = (c.map(CompId::new), a.asked()) else { self.tell(say!("Put it into the assembly first, then let it run"), None); return };
        let round = |v: f64| (v * 100.0).round() / 100.0;
        let new = match ask {
            Asks::Shaft(q) => a.felt_on(c, &q.seats).map(|(l, speed)| { let mut q = q.clone(); for (s, f) in q.seats.iter_mut().zip(l) { if s.sits != Sits::Bearing { (s.across, s.toward, s.along, s.twist) = (round(f.across), round(f.toward), round(f.along), round(f.twist)); } } if speed > 1.0 { q.speed = speed.round(); } Asks::Shaft(q) }),
            Asks::Bolt(q) => a.felt_by(c).map(|(pull, shove)| Asks::Bolt(AskBolt { pull: [round(pull), 0.0], shove: round(shove), ..q.clone() })),
            _ => None,
        };
        let Some(new) = new else { self.tell(if a.mach.felt.is_empty() { say!("Let it run with Simulate first. What pushes it there is taken over") } else { say!("Nothing touched it while it ran, so there is no load to take over") }, None); return };
        self.mach_ask(|q| *q = new);
        self.tell_done(say!("The most that acted on it in the last run is taken over"));
    }
    /// Whether there is a run of which loads can be taken.
    pub fn mach_ran(&self) -> bool { self.asm().is_some_and(|a| !a.mach.felt.is_empty() && matches!(a.asked(), Some(Asks::Shaft(_) | Asks::Bolt(_)))) }
    /// Gives the shaft grooves for the rings that keep its bearings in place.
    pub fn mach_rings(&mut self) {
        let Some(Asks::Shaft(q)) = self.asm().and_then(Asm::asked).cloned() else { return };
        let (l, _) = duty::seats(&q);
        let mut n = 0;
        let r = self.mach_part(|p| if let Some(Does::Shaft(b)) = p.steps.first_mut().map(|s| &mut Arc::make_mut(s).does) { let was = b.grooves.len(); b.grooves.clear(); *b = duty::with_rings(b, &l); n = b.grooves.len(); if n == 0 && was > 0 { n = 0; } }, true);
        if let Err(e) = r { self.tell(&e, None); return; }
        if n == 0 { self.tell(say!("There is no room for a ring beside the bearings. Let the shaft reach further out"), None); }
    }
}
impl Asm {
    /// The duty of the bearing that sits on a seat of a shaft.
    pub fn bearing_at(&self, shaft: u32, nth: u32) -> Option<u32> { self.doc.duties.iter().find(|(_, d)| matches!(&d.asks, Asks::Bearing(b) if b.shaft == shaft && b.nth == nth)).map(|d| *d.0) }
    fn mach_fresh(&mut self, on: &[u32]) { self.fresh.extend(on.iter().map(|c| CompId::new(*c))); }
}
/// The smallest bearing that does it: of the kind that is asked for, else with rollers, which bear more.
fn holds(ask: &Asks) -> Option<(Thing, Rolls)> {
    let Asks::Bearing(q) = ask else { return None };
    [q.rolls.clone(), Rolls::Roller, Rolls::Taper].into_iter().find_map(|r| { let t = duty::answer(&Asks::Bearing(AskBearing { rolls: r.clone(), ..q.clone() }), &Thing::None); (t.holds() == Some(true)).then_some(())?; Some((t.thing?, r)) })
}
fn free(l: &BTreeMap<u32, Duty>) -> u32 { l.keys().next_back().map_or(1, |k| k + 1) }
/// Our material that is nearest to a steel for shafts.
fn steel_of(key: &str) -> &'static str { match key { "S235" => "s235", "C45" | "E335" => "c45", "42CrMo4" | "34CrNiMo6" | "30CrNiMo8" | "16MnCr5" | "18CrNiMo7-6" => "42crmo4", "1.4301" | "1.4305" | "1.4057" => "inox", _ => "steel" } }
pub fn num(k: &'static str, i: usize) -> ANum { ANum::Duty(k, i as u8) }
/// One division of the scale of a number that can be a force of a few or of a hundred thousand N: about a hundredth of it.
pub fn step(v: f64) -> f64 { let a = v.abs(); if a < 0.5 { 0.01 } else if a < 2.0 { 0.05 } else if a < 20.0 { 0.5 } else { 10f64.powf((a / 20.0).log10().floor()) } }

// ---- a shaft as a step of a part ----
/// The numbers of its pieces.
pub const PIECES: [[&str; 3]; 12] = [["bar d 0", "bar long 0", "bar round 0"], ["bar d 1", "bar long 1", "bar round 1"], ["bar d 2", "bar long 2", "bar round 2"], ["bar d 3", "bar long 3", "bar round 3"], ["bar d 4", "bar long 4", "bar round 4"], ["bar d 5", "bar long 5", "bar round 5"], ["bar d 6", "bar long 6", "bar round 6"], ["bar d 7", "bar long 7", "bar round 7"], ["bar d 8", "bar long 8", "bar round 8"], ["bar d 9", "bar long 9", "bar round 9"], ["bar d 10", "bar long 10", "bar round 10"], ["bar d 11", "bar long 11", "bar round 11"]];
fn piece(k: &str) -> Option<(&str, usize)> { let (a, i) = k.strip_prefix("bar ")?.split_once(' ')?; Some((a, i.parse().ok()?)) }
impl App {
    pub fn bar_info(&self, k: &str) -> Option<Info> {
        let Does::Shaft(b) = &self.tool_step()?.does else { return None };
        if k == "bar bevel" { return Some(Info { value: b.bevel, sign: "", kind: Sort::Length, min: 0.0, max: 50.0, sum: None, drives: None, name: say!("Bevel at its ends") }); }
        let (a, i) = piece(k)?;
        let s = b.stages.get(i)?;
        let (value, min, name) = match a { "d" => (s.d, 0.5, Said::name("⌀")), "long" => (s.long, 0.1, say!("Length")), _ => (s.round, 0.0, say!("Radius at the step")) };
        Some(Info { value, sign: "", kind: Sort::Length, min, max: 20_000.0, sum: None, drives: None, name: say!("{name} of piece {}", i + 1) })
    }
    pub fn bar_set(&mut self, k: &str, v: f64) {
        self.alter_tool(|d| if let Does::Shaft(b) = d { if k == "bar bevel" { b.bevel = v; } else if let Some((a, i)) = piece(k) && let Some(s) = b.stages.get_mut(i) { match a { "d" => s.d = v, "long" => s.long = v, _ => s.round = v } } });
    }
}
