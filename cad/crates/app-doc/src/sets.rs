//! Sets of gears in an assembly: what was asked for, the numbers that came out of it, and which components, joints and links belong to it.
//! Every number can be changed afterwards, and `Plan` says what then stands where: the distance of the axes, the pins that carry the wheels,
//! the joints and the ratio all follow. What the numbers mean and whether they hold is in `app-cog`.
use ecad_say::{Said, say, word};
use crate::assembly::{Assembly, Comp, Of};
use crate::gears::{Form, Gear, Peg};
use crate::{choice, record};
use app_cog::plan::{Ask, Kind as Sort, Set};
use app_cog::worm;
use app_joint::{Frame, CompId, Connector, Couple, How, JointId, Kind, LinkId, Place, Vec3};
use std::f64::consts::{PI, TAU};

choice! {
    #[derive(Copy, Eq)]
    pub enum Style { Pair = "pair", Planets = "planets", Worm = "worm" }
}
impl Style {
    pub const ALL: [Self; 3] = [Self::Pair, Self::Planets, Self::Worm];
    pub fn name(&self) -> Said { match self { Self::Pair => say!("Gear pair"), Self::Planets => say!("Planetary set"), Self::Worm => say!("Worm and wheel") } }
    pub fn sort(&self) -> Sort { match self { Self::Pair => Sort::Pair, Self::Planets => Sort::Planets, Self::Worm => Sort::Worm } }
}
record! {
    pub struct GearSet {
        pub style: Style = Style::Pair,
        // ---- what was asked for ----
        /// On the one that drives, in Nm and 1/min.
        pub torque: f64 = 2.0,
        pub speed: f64 = 1000.0,
        pub ratio: f64 = 3.0,
        pub hours: f64 = 5000.0,
        /// How rough motor and machine run (KA).
        pub rough: f64 = 1.25,
        /// Materials by their names in `app-cog`: of the one that drives, and of the other one. In a planetary set sun with planets, and ring.
        pub of: [String; 2] = ["16MnCr5".into(), "16MnCr5".into()],
        /// How often roots and flanks have to hold at least.
        pub root: f64 = 1.4,
        pub flank: f64 = 1.1,
        /// A distance of the axes that was typed, and a number of planets.
        pub apart: Option<f64> = None,
        pub few: u32 = 0,
        // ---- what it is ----
        pub m: f64 = 1.0,
        pub z: [u32; 3] = [20, 60, 0],
        pub lean: f64 = 0.0,
        pub shift: [f64; 2] = [0.0; 2],
        pub wide: [f64; 3] = [10.0; 3],
        pub play: f64 = 0.1,
        pub q: f64 = 10.0,
        pub planets: u32 = 0,
        /// The holes for shafts and pins: of each of the wheels.
        pub bore: [f64; 3] = [5.0; 3],
        // ---- what belongs to it ----
        /// The plate or the ring that carries the others first, then as `Plan` lists them.
        pub comps: Vec<u32> = vec![],
        pub joints: Vec<u32> = vec![],
        pub links: Vec<u32> = vec![],
    }
}
/// One component of a set: what it is, and where it stands seen from the first one.
#[derive(Clone, Debug, PartialEq)]
pub struct Member { pub name: &'static str, pub gear: Gear, /** Key of its material in `app-cog`. */ pub of: String, pub at: Place }
/// A joint between two members: where it is on both, with its axis and the direction that counts as 0°.
#[derive(Clone, Debug, PartialEq)]
pub struct Axle { pub name: &'static str, pub on: [usize; 2], pub at: [[Vec3; 3]; 2] }
#[derive(Clone, Debug, PartialEq)]
pub struct Tie { pub name: &'static str, pub from: usize, pub to: usize, pub ratio: f64, pub how: How, pub with: Option<(usize, f64)> }
/// Everything a set puts into an assembly.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan { pub parts: Vec<Member>, pub joints: Vec<Axle>, pub links: Vec<Tie> }

fn n(v: f64) -> crate::steps::Num { ((v * 1e6).round() / 1e6).into() }
const GAP: f64 = 1.0;
fn stand(at: Vec3, turn: f64) -> Place { Frame::new(at, Vec3::Z, Vec3::new(turn.cos(), turn.sin(), 0.0)).map_or(Place::HOME, |f| Place::from_frame(&f)) }
/// A hole that a shaft for this torque fits into, in mm: steel at 30 N/mm² of shear, which leaves room for bending.
fn shaft(torque: f64) -> f64 { let d = (16_000.0 * torque.max(0.0) / (PI * 30.0)).cbrt(); [3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 15.0, 17.0, 20.0, 25.0, 30.0, 35.0, 40.0, 45.0, 50.0, 60.0, 70.0, 80.0, 100.0, 120.0, 150.0].into_iter().find(|s| *s >= d).unwrap_or(200.0) }

/// The names that parts, joints and links of a set get by themselves, for showing them in another language.
pub fn words() -> [Said; 21] { [say!("Gear plate"), say!("Gear 1"), say!("Gear 2"), say!("Gear 1 turns"), say!("Gear 2 turns"), say!("Teeth of gear 1 and gear 2"), say!("Ring gear"), say!("Sun gear"), say!("Planet carrier"), say!("Planet gear"), say!("Sun turns"), say!("Carrier turns"), say!("Planet turns"), say!("Teeth of sun and planet"), say!("Teeth of ring and planet"), say!("Worm plate"), say!("Worm"), say!("Worm wheel"), say!("Worm turns"), say!("Worm wheel turns"), say!("Teeth of worm and wheel")] }

impl GearSet {
    pub fn ask(&self) -> Result<Ask, Said> {
        let find = |k: &str| worm::find(k).ok_or_else(|| say!("Nobody knows a material \"{k}\" for gears"));
        Ok(Ask { kind: self.style.sort(), torque: self.torque, speed: self.speed, ratio: self.ratio, hours: self.hours, rough: self.rough, of: [find(&self.of[0])?, find(&self.of[1])?], lean: if self.style == Style::Worm { 0.0 } else { self.lean }, planets: self.few, apart: self.apart, root: self.root, flank: self.flank })
    }
    pub fn set(&self) -> Set { Set { kind: self.style.sort(), m: self.m, z: self.z, lean: self.lean, shift: self.shift, wide: self.wide, play: self.play, q: self.q, planets: self.planets } }
    /// Takes over the numbers of a proposal, with holes that suit its torques.
    pub fn take(&mut self, s: &Set) { (self.m, self.z, self.lean, self.shift, self.wide, self.play, self.q, self.planets) = (s.m, s.z, s.lean, s.shift, s.wide, s.play, s.q, s.planets); self.holes(); }
    /// Takes up the numbers that somebody usually leaves alone for these materials.
    pub fn usual(&mut self) { if let Ok(q) = self.ask() { let q = Ask::new(q.kind, q.torque, q.speed, q.ratio, q.hours, q.of); (self.root, self.flank) = (q.root, q.flank); } }
    /// The largest hole that leaves enough under the teeth.
    pub fn most_bore(&self, i: usize) -> f64 {
        let s = self.set();
        let root = match (self.style, i) { (Style::Worm, 0) => s.worm().root(), (Style::Worm, _) => s.worm().root2(), _ => s.meshes().map_or(0.0, |g| if i == 0 { g[0].a.df() } else { g[0].b.df() }) };
        ((root - if self.style == Style::Worm && i == 0 { 1.0 } else { 2.5 } * self.m) * 2.0).floor() / 2.0
    }
    pub fn holes(&mut self) {
        let t = [self.torque, self.torque * self.set().ratio()];
        let fit = |s: &Self, i: usize, d: f64| { let most = s.most_bore(i); if most < 1.0 { 0.0 } else { d.min(most) } };
        // a planet turns on a pin that carries the push of both sides
        let pin = self.set().pulls(self.torque).ok().and_then(|p| p.iter().find(|p| p.name == "Planet").map(|p| (p.around.hypot(p.away) * self.wide[1] * 4.0 / (PI * 80.0)).cbrt())).unwrap_or(0.0);
        self.bore = match self.style { Style::Planets => [fit(self, 0, shaft(t[0])), fit(self, 1, pin.max(3.0).ceil()), shaft(t[1])], _ => [fit(self, 0, shaft(t[0])), fit(self, 1, shaft(t[1])), 0.0] };
    }

    /// What stands where.
    pub fn plan(&self) -> Result<Plan, Said> {
        let s = self.set();
        let gear = |form: Form, i: usize, lean: f64, shift: f64, short: f64| Gear { form, m: n(self.m), z: n(self.z[i].into()), wide: n(self.wide[i]), bore: n(self.bore[i]), lean: n(lean), shift: n(shift), short: (short * 1e6).round() / 1e6, thin: s.play / 2.0 * lean.to_radians().cos(), ..Gear::default() };
        let part = |name, gear, i: usize, at| Member { name, gear, of: self.of[i].clone(), at };
        let plate = |name, pegs: Vec<Peg>, wide: f64, rim: f64, bore: f64| Member { name, gear: Gear { form: Form::Plate, pegs, wide: n(wide), rim: n(rim), bore: n(bore), ..Gear::default() }, of: self.of[0].clone(), at: Place::HOME };
        // pins are a little thinner than the holes that turn on them
        let peg = |at: [f64; 3], bore: f64, l: f64| Peg { at, d: (bore - 0.1).max(0.5), l, along: false };
        // on both sides the same direction counts as 0°: seen from the first one, and turned back for the other
        let axle = |name, a: usize, b: usize, at: Vec3, z0: f64, turn: f64| Axle { name, on: [a, b], at: [[at, Vec3::Z, Vec3::X], [Vec3::new(0.0, 0.0, z0), Vec3::Z, Vec3::new(turn.cos(), -turn.sin(), 0.0)]] };
        let teeth = |a: u32, b: u32, inside| How::Gears { a: a.into(), b: b.into(), teeth: true, inside };
        let z = self.z.map(f64::from);
        let thick = |d: f64| (d * 0.6).max(2.0 * self.m).clamp(3.0, 30.0).ceil();
        match self.style {
            Style::Pair => {
                let g = s.meshes()?[0];
                let a = g.apart;
                let turn = PI - TAU / (2.0 * z[1]);
                let (p, q) = (Vec3::new(0.0, 0.0, GAP), Vec3::new(a, 0.0, GAP));
                let big = self.bore[0].max(self.bore[1]);
                Ok(Plan {
                    parts: vec![
                        plate(word!("Gear plate"), vec![peg([0.0; 3], self.bore[0], GAP + self.wide[0]), peg([a, 0.0, 0.0], self.bore[1], GAP + self.wide[1])], thick(big), (big * 0.5).max(3.0).ceil(), 0.0),
                        part(word!("Gear 1"), gear(Form::Wheel, 0, self.lean, self.shift[0], g.a.short), 0, stand(p, 0.0)),
                        part(word!("Gear 2"), gear(Form::Wheel, 1, -self.lean, self.shift[1], g.b.short), 1, stand(q, turn)),
                    ],
                    joints: vec![axle(word!("Gear 1 turns"), 0, 1, p, 0.0, 0.0), axle(word!("Gear 2 turns"), 0, 2, q, 0.0, turn)],
                    links: vec![Tie { name: word!("Teeth of gear 1 and gear 2"), from: 0, to: 1, ratio: -z[0] / z[1], how: teeth(self.z[0], self.z[1], false), with: None }],
                })
            }
            Style::Planets => {
                let g = s.meshes()?;
                let (a, k) = (g[0].apart, self.planets.max(1));
                let first = PI - TAU / (2.0 * z[1]);
                // the ring stands still as it is, so everything else is turned until the first planet's teeth find its gaps
                let off = first.rem_euclid(TAU / z[1]) * z[1] / z[2] + TAU / (2.0 * z[2]);
                let arm = -off;
                let rim = (self.m * 3.0).max(3.0).ceil();
                let ring = Gear { form: Form::Ring, rim: n(rim), ..gear(Form::Ring, 2, -self.lean, -g[1].b.x, g[1].b.short) };
                let pins = (0..k).map(|i| { let t = TAU * f64::from(i) / f64::from(k); peg([a * t.cos(), a * t.sin(), 0.0], self.bore[1], GAP + self.wide[1]) }).collect();
                let mut out = Plan { parts: vec![
                    Member { of: self.of[1].clone(), ..part(word!("Ring gear"), Gear { bore: n(0.0), ..ring }, 1, Place::HOME) },
                    part(word!("Sun gear"), gear(Form::Wheel, 0, self.lean, self.shift[0], g[0].a.short), 0, stand(Vec3::ZERO, arm)),
                    Member { at: stand(Vec3::new(0.0, 0.0, -GAP), arm), ..plate(word!("Planet carrier"), pins, thick(self.bore[1]), (self.bore[1] * 0.4).max(2.0).ceil(), if self.bore[2] < 2.0 * a - self.bore[1] - 4.0 { self.bore[2] } else { 0.0 }) },
                ], joints: vec![axle(word!("Sun turns"), 0, 1, Vec3::ZERO, 0.0, arm), axle(word!("Carrier turns"), 0, 2, Vec3::new(0.0, 0.0, -GAP), 0.0, arm)], links: vec![] };
                for i in 0..k {
                    let t = TAU * f64::from(i) / f64::from(k);
                    let turn = first + t + t * z[0] / z[1];
                    let on = Vec3::new(a * t.cos(), a * t.sin(), GAP);
                    let world = stand(Vec3::new(0.0, 0.0, -GAP), arm);
                    let at = world.point(on);
                    out.parts.push(part(word!("Planet gear"), gear(Form::Wheel, 1, -self.lean, self.shift[1], g[1].a.short), 0, stand(at, arm + turn)));
                    out.joints.push(axle(word!("Planet turns"), 2, 3 + i as usize, on, 0.0, turn));
                    let j = 2 + i as usize;
                    out.links.push(Tie { name: word!("Teeth of sun and planet"), from: 0, to: j, ratio: -z[0] / z[1], how: teeth(self.z[0], self.z[1], false), with: Some((1, z[0] / z[1])) });
                    out.links.push(Tie { name: word!("Teeth of ring and planet"), from: 1, to: j, ratio: -z[2] / z[1], how: teeth(self.z[2], self.z[1], true), with: None });
                }
                Ok(out)
            }
            Style::Worm => {
                let w = s.worm();
                let (a, half) = (w.apart(), self.wide[1] / 2.0);
                let high = (w.tip() / 2.0).max(half) + 2.0 * GAP;
                let reach = self.wide[0] / 2.0;
                let (p, q) = (Vec3::new(0.0, a, high), Vec3::new(0.0, 0.0, high));
                // the worm lies along x, and the direction of its 0° looks at the wheel
                let lie = Frame::new(p, Vec3::X, -Vec3::Y).map_or(Place::HOME, |f| Place::from_frame(&f));
                let rim = (self.bore[0] * 0.5).max(3.0).ceil();
                let low = Peg { at: [0.0; 3], d: self.bore[1] + 3.0_f64.max(self.bore[1] * 0.3), l: high - half - 0.1, along: false };
                // the block that holds the worm stands clear of the wheel
                let (far, side) = (w.outer() / 2.0 + 2.0 * GAP, a - self.bore[0] / 2.0 - rim);
                let clear = (reach + GAP).max((far * far - side * side).max(0.0).sqrt());
                let pegs = vec![low, peg([0.0; 3], self.bore[1], high + half), Peg { at: [-clear - rim, a, high], d: (self.bore[0] - 0.1).max(0.5), l: reach + clear + rim, along: true }];
                Ok(Plan {
                    parts: vec![
                        plate(word!("Worm plate"), pegs, thick(self.bore[0].max(self.bore[1])), rim, 0.0),
                        part(word!("Worm"), Gear { q: n(self.q), with: self.z[1], thin: self.play / 2.0, ..gear(Form::Worm, 0, 0.0, 0.0, 0.0) }, 0, lie),
                        part(word!("Worm wheel"), Gear { q: n(self.q), with: self.z[0], thin: self.play / 2.0, ..gear(Form::Hollow, 1, 0.0, self.shift[1], 0.0) }, 1, stand(q, PI / 2.0)),
                    ],
                    joints: vec![
                        Axle { name: word!("Worm turns"), on: [0, 1], at: [[p, Vec3::X, -Vec3::Y], [Vec3::ZERO, Vec3::Z, Vec3::X]] },
                        axle(word!("Worm wheel turns"), 0, 2, q, 0.0, PI / 2.0),
                    ],
                    links: vec![Tie { name: word!("Teeth of worm and wheel"), from: 0, to: 1, ratio: z[0] / z[1], how: teeth(self.z[0], self.z[1], false), with: None }],
                })
            }
        }
    }
}

impl Assembly {
    /// The set a component belongs to.
    pub fn gear_set(&self, c: CompId) -> Option<u32> { self.gears.iter().find(|(_, g)| g.comps.contains(&c.number())).map(|g| *g.0) }
    /// Puts a set in, or brings one that is there to its new numbers. `parts`: which part of the project each member of the plan is.
    /// Whatever somebody tied to its components and joints stays.
    pub fn lay_gears(&mut self, id: Option<u32>, mut g: GearSet, plan: &Plan, parts: &[u32]) -> Result<u32, Said> {
        let here = |a: &Self, c: u32| a.mech.component(CompId::new(c)).is_some();
        let home = match g.comps.first().filter(|c| here(self, **c)) { Some(c) => self.mech.world(CompId::new(*c)), None => self.free_spot() };
        let holder = g.comps.first().and_then(|c| self.mech.component(CompId::new(*c))).and_then(|c| c.holder);
        // what is too many goes first: a planet less
        let gone: Vec<CompId> = g.comps.iter().skip(plan.parts.len()).map(|c| CompId::new(*c)).collect();
        for c in gone { self.mech.remove(c); }
        g.comps.truncate(plan.parts.len());
        for l in g.links.iter().skip(plan.links.len()) { self.mech.remove_link(LinkId::new(*l)); }
        g.joints.truncate(plan.joints.len());
        let mut ids = vec![];
        for (i, (m, of)) in plan.parts.iter().zip(parts).enumerate() {
            let c = match g.comps.get(i).filter(|c| here(self, **c)) {
                Some(c) => { if let Some(q) = self.comps.get_mut(c) { q.of = Of::Part(*of); } CompId::new(*c) }
                None => { let c = self.insert(m.name, Comp { of: Of::Part(*of), ..Comp::default() }, Place::HOME); if holder.is_some() { self.mech.nest(c, holder).map_err(|e| e.why)?; } c }
            };
            self.mech.set_world(c, m.at.then(&home)).map_err(|e| e.why)?;
            ids.push(c);
        }
        let mut joints = vec![];
        for (i, x) in plan.joints.iter().enumerate() {
            let side = |k: usize| { let [at, z, x1] = x.at[k]; Connector::new(ids[x.on[k]], at, z, x1) };
            let (a, b) = (side(0), side(1));
            let j = match g.joints.get(i).map(|j| JointId::new(*j)).filter(|j| self.mech.joint(*j).is_some()) {
                Some(j) => { self.mech.edit(j, |j| { (j.a, j.b, j.flip, j.start, j.offset) = (a, b, false, 0.0, 0.0); }).map_err(|e| e.why)?; self.mech.count_anew(j); j }
                None => { let name = self.free_joint(x.name); self.mech.tie(Kind::Turning.between(a, b).flip(false).start(0.0).name(name)).map_err(|e| e.why)? }
            };
            joints.push(j);
        }
        let mut links = vec![];
        for (i, t) in plan.links.iter().enumerate() {
            let mut c = Couple::new(joints[t.from], joints[t.to], t.ratio).offset(0.0).how(t.how.clone()).name(t.name);
            if let Some((v, r)) = t.with { c = c.with(joints[v], r); }
            // a link that is there keeps its number and its name: what refers to it stays right
            let old = g.links.get(i).map(|l| LinkId::new(*l)).filter(|l| self.mech.link_of(*l).is_some());
            if let Some(l) = old {
                let new = c.clone();
                if self.mech.edit_link(l, |q| { let name = std::mem::take(&mut q.name); *q = new; q.name = name; }).is_ok() { links.push(l.number()); continue; }
                self.mech.remove_link(l);
            }
            links.push(self.mech.couple(c).map_err(|e| e.why)?.number());
        }
        (g.comps, g.joints, g.links) = (ids.iter().map(|c| c.number()).collect(), joints.iter().map(|j| j.number()).collect(), links);
        let id = id.unwrap_or_else(|| self.gears.keys().max().map_or(1, |k| k + 1));
        self.gears.insert(id, g);
        self.sweep();
        Ok(id)
    }
    /// Beside everything that is there already. Without the sizes of the parts only their places count.
    fn free_spot(&self) -> Place { Place::HOME }
    pub(crate) fn sweep_gears(&mut self) {
        let mech = &self.mech;
        self.gears.retain(|_, g| g.comps.iter().all(|c| mech.component(CompId::new(*c)).is_some()) && g.joints.iter().all(|j| mech.joint(JointId::new(*j)).is_some()));
    }
}

impl crate::Project {
    /// Brings the parts, places and ratios of a set to its numbers, in a project without a window. A part that shows elsewhere too gets a copy.
    pub fn follow_gears(&mut self, item: u32, id: u32) -> Result<(), Said> {
        let gone = || say!("This is not there any more");
        let a = self.item(item).and_then(|i| i.assembly()).ok_or_else(gone)?;
        let g = a.gears.get(&id).cloned().ok_or_else(gone)?;
        let plan = g.plan()?;
        let of = |a: &Assembly, c: u32| match a.of(CompId::new(c)) { Of::Part(p) => Some(*p), _ => None };
        let was: Vec<Option<u32>> = (0..plan.parts.len()).map(|i| g.comps.get(i).and_then(|c| of(a, *c))).collect();
        let shown = |p: &Self, part: u32| p.items.iter().filter_map(|i| Some((i.id, i.assembly()?))).any(|(n, a)| a.comps.iter().any(|(c, q)| q.of == Of::Part(part) && !(n == item && g.comps.contains(c))));
        let (mut done, mut parts): (Vec<(u32, Gear)>, Vec<u32>) = (vec![], vec![]);
        for (m, w) in plan.parts.iter().zip(was) {
            let old = w.and_then(|w| self.item(w)?.part()).and_then(|p| p.steps.iter().find_map(|s| if let crate::steps::Does::Gear(q) = &s.does { Some((s.id, q.clone())) } else { None }));
            let new = old.as_ref().map_or_else(|| m.gear.clone(), |(_, o)| Gear { on: o.on.clone(), x: o.x.clone(), y: o.y.clone(), flip: o.flip, ..m.gear.clone() });
            if let Some(q) = done.iter().find(|q| q.1 == new) { parts.push(q.0); continue; }
            let part = match (w, old) {
                (Some(w), Some((_, o))) if o == new => w,
                (Some(w), Some((s, _))) => {
                    let w = if shown(self, w) || done.iter().any(|q| q.0 == w) { let p = self.item(w).and_then(|i| i.part()).cloned().ok_or_else(gone)?; self.add(crate::What::Part(p)) } else { w };
                    if let Some(s) = self.item_mut(w).and_then(|i| i.part_mut()).and_then(|p| p.step_mut(s)) { s.does = crate::steps::Does::Gear(new.clone()); }
                    w
                }
                _ => self.add(crate::What::Part(crate::Part::of_gear(m.name, "", new.clone()))),
            };
            done.push((part, new));
            parts.push(part);
        }
        let a = self.item_mut(item).and_then(|i| if let crate::What::Assembly(a) = &mut i.what { Some(a) } else { None }).ok_or_else(gone)?;
        a.lay_gears(Some(id), g, &plan, &parts)?;
        a.mech.solve();
        Ok(())
    }
}
