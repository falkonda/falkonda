//! The assembly runs: parts fall, swing and push each other. With a circuit board in it its program works, its motors turn the joints, and those press its switches.
//! The panel on the right first ties the two together, and then shows what goes on.
use ecad_say::{Said, say};
use super::nums::ANum;
use super::Asm;
use crate::app::App;
use crate::kit::*;
use crate::theme::*;
use crate::view::V;
use crate::view::right::{frame, title};
use app_board::live::{Desk, Kit, Touch, Turns};
use app_board::product::{self, Making, Shot, Skin};
use app_board::runner::{Order, Runner};
use app_doc::app_joint::{self as joint, CompId, JointId, Unit};
use app_doc::runs::{At, Down, Runs};
use app_run::Weight;
use app_ui::el::{Cursor, Drag, Phase, Put, Side, To, col, draw, row, text};
use app_ui::geom::{Pt, rect};
use kern_math::Vec3;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

/// The page for it, while it is open.
#[derive(Default)]
pub struct Running {
    /// What is on the board, once somebody has looked at it.
    pub kit: Option<Arc<Kit>>,
    /// The board and its programs as they were looked at, and whether that still goes on.
    of: Option<(Option<PathBuf>, BTreeMap<String, String>)>,
    looks: bool,
    pub why: Option<Said>,
    pub going: Option<Going>,
}
/// While it runs.
pub struct Going {
    runner: Runner,
    /// Where everything stood before. It stands there again when it stops.
    was: joint::Assembly,
    pub shot: Shot, pub pace: f64, pub still: bool, /** Something has been seen of it already. */ pub seen: bool,
    /// How fast each motor turned, for a line that shows it.
    pub past: Vec<Vec<f32>>,
    /// The component in the hand, and how far away from the eye.
    hold: Option<(CompId, Vec3, Vec3)>,
}
/// So many looks back the line of a motor goes.
const PAST: usize = 180;

impl Asm {
    /// The file of the circuit board in it, if there is one. A board that is not where it was is looked for beside the project, so that both can move together.
    pub fn board_file(&self, works: &[crate::work::Work], home: Option<&std::path::Path>) -> Option<PathBuf> {
        let f = self.pieces.iter().find_map(|p| works.iter().find(|w| w.id == p.which.0)?.part.circuits().next().map(|c| PathBuf::from(&c.1.board.file)))?;
        if f.is_file() { return Some(f); }
        let near = home.and_then(|h| Some(h.parent()?.join(f.file_name()?))).filter(|n| n.is_file());
        Some(near.unwrap_or(f))
    }
    /// What each component weighs, and how many bodies weigh nothing because nobody said what they are made of.
    pub fn weights(&self) -> (Vec<(CompId, Weight)>, usize) {
        let mut all: BTreeMap<CompId, Weight> = BTreeMap::new();
        let mut open = 0;
        // a robot out of a file weighs what the file says
        for (c, l) in &self.doc.robot.limbs { if let Some(h) = &l.heft { all.insert(CompId::new(*c), Weight { grams: h.grams, middle: Vec3::new(h.middle[0], h.middle[1], h.middle[2]), about: h.about }); } }
        for p in &self.pieces {
            if self.doc.robot.heft(p.comp.number()).is_some() { continue; }
            let f = p.is();
            if f.grams <= 0.0 { open += usize::from(f.open()); continue; }
            let m = &f.shown.seen.mesh;
            let at = |i: usize| { let v = &m.v[m.tri[i / 3][i % 3] as usize]; p.local.point(Vec3::new(f64::from(v[0]), f64::from(v[1]), f64::from(v[2]))) };
            let w = Weight::solid((0..m.tri.len()).map(|t| [at(3 * t), at(3 * t + 1), at(3 * t + 2)]), f.grams).unwrap_or_else(|| Weight::point(f.grams, p.local.point(f.middle)));
            all.entry(p.comp).and_modify(|q| *q = q.plus(&w)).or_insert(w);
        }
        (all.into_iter().collect(), open)
    }
    /// What each component looks like from outside, for what it touches. Equal ones share their surface.
    fn skins(&self) -> Vec<(CompId, Arc<Skin>)> {
        let mut known: HashMap<(usize, usize, [u64; 6]), Arc<Skin>> = HashMap::new();
        self.pieces.iter().filter_map(|p| {
            let f = p.is();
            // a surface has no inside that anything could run into
            if f.hide || f.shown.solid.body.sheet { return None; }
            let (o, x, y) = (p.local.point(Vec3::ZERO), p.local.point(Vec3::X), p.local.point(Vec3::Y));
            let q = (x - o) + (y - o) * 3.0;
            let key = (Arc::as_ptr(&p.form) as usize, p.body, [o.x, o.y, o.z, q.x, q.y, q.z].map(f64::to_bits));
            let s = known.entry(key).or_insert_with(|| {
                let m = &f.shown.seen.mesh;
                let corners = m.v.iter().map(|v| { let q = p.local.point(Vec3::new(f64::from(v[0]), f64::from(v[1]), f64::from(v[2]))); [q.x, q.y, q.z] }).collect();
                Arc::new(Skin { corners, faces: m.tri.clone() })
            });
            Some((p.comp, s.clone()))
        }).collect()
    }
    /// The components that nothing holds: neither the ground, nor a joint to something that stands still.
    pub fn unheld(&self) -> Vec<CompId> { let l = self.kept_now(|k| k.unheld.clone()); l.unwrap_or_else(|| { let l = std::sync::Arc::new(self.find_unheld()); self.kept_now(|k| k.unheld = Some(l.clone())); l }).to_vec() }
    fn find_unheld(&self) -> Vec<CompId> {
        let doc = self.doc.without();
        let m = &doc.mech;
        let firm = |c: CompId| { let mut c = Some(c); let mut n = 0; while let Some(i) = c { let Some(q) = m.component(i) else { return i == CompId::GROUND }; if q.ground { return true; } n += 1; if n > 64 { break; } c = q.holder; } false };
        let mut held: HashSet<CompId> = m.components().iter().map(|c| c.id).filter(|c| firm(*c)).collect();
        let mut beside: HashMap<CompId, Vec<CompId>> = HashMap::new();
        for j in m.joints().iter().filter(|j| j.on) { for (a, b) in [(j.a.on, j.b.on), (j.b.on, j.a.on)] { if b != CompId::GROUND { beside.entry(a).or_default().push(b); } } }
        let mut open: Vec<CompId> = held.iter().copied().collect();
        while let Some(c) = open.pop() { for b in beside.get(&c).into_iter().flatten() { if held.insert(*b) { open.push(*b); } } }
        for j in m.joints().iter().filter(|j| j.on && [j.a.on, j.b.on].contains(&CompId::GROUND)) { for c in [j.a.on, j.b.on] { if c != CompId::GROUND { held.insert(c); } } }
        let mut seen = HashSet::new();
        let mut l: Vec<CompId> = vec![];
        for p in &self.pieces { if !held.contains(&p.comp) && seen.insert(p.comp) { l.push(p.comp); } }
        l
    }
    /// The name of a component, or of what stands for the ground here.
    fn who(&self, c: CompId) -> Said { if c == CompId::GROUND { say!("the floor") } else { self.name(c) } }
    /// Where the origin of a component is.
    fn origin(&self, c: u32) -> Option<Vec3> { let c = CompId::new(c); self.doc.mech.component(c)?; Some(self.doc.mech.world(c).at) }
    /// What is strange about the parts that touch, in words.
    fn odd(&self, g: &Going) -> Vec<Said> {
        let t = &g.shot.told;
        let meant = |p: &[CompId; 2]| { let (a, b) = (p[0].number(), p[1].number()); self.doc.meant.contains(&(a.min(b), a.max(b))) };
        let mut l: Vec<Said> = t.fast.iter().map(|c| if self.unheld().contains(c) { say!("{} weighs nothing, so it does not fall. Give it a material", self.name(*c)) } else { say!("{} is held by a joint, so it does not fall", self.name(*c)) }).collect();
        let mut clash: Vec<[CompId; 2]> = t.clash.iter().filter(|p| !meant(p)).map(|p| [p[0].min(p[1]), p[0].max(p[1])]).collect();
        clash.sort_unstable();
        clash.dedup();
        l.extend(clash.iter().take(3).map(|p| say!("{} and {} stood in each other at the start, so they go through each other", self.name(p[0]), self.name(p[1]))));
        if clash.len() > 3 { l.push(say!("So do {} more pairs", clash.len() - 3)); }
        l
    }
    pub fn runs(&self) -> bool { self.run.as_ref().is_some_and(|r| r.going.is_some()) }
    /// As the joints stood before it ran.
    pub fn before_run(&self) -> Option<&joint::Assembly> { self.run.as_ref()?.going.as_ref().map(|g| &g.was) }
    fn at_name(&self, a: At) -> Said {
        let j = JointId::new(a.0);
        let many = self.doc.mech.joint(j).map_or(0, |j| j.values().len());
        let n = self.joint_name(j);
        if many > 1 { Said::join([n, self.doc.mech.joint(j).and_then(|j| j.kind.values().get(a.1 as usize)).map_or(Said::default(), |v| Said::known(v.1))], ", ") } else { n }
    }
}

impl App {
    /// Whether there is something to run: a joint that moves, or a part that can fall on another.
    pub fn can_run(&self) -> bool { self.asm().is_some_and(|a| a.doc.mech.joints().iter().any(|j| j.on && j.kind.free() > 0) || a.doc.mech.components().len() > 1 && !a.unheld().is_empty()) }
    pub fn open_run(&mut self) {
        self.close_howto();
        self.close_stack();
        self.close_trial();
        if self.asm().is_none() { self.tell(say!("Open an assembly first"), None); return; }
        if !self.can_run() { self.tell(say!("This needs a joint that moves, or a part that is loose"), None); return; }
        self.asm_halt();
        self.close_norms();
        self.close_fasten();
        self.asm_pick(None, false);
        if let Some(a) = self.asm_mut() { (a.joining, a.list, a.explode, a.apart, a.apart_to) = (None, false, false, 0.0, 0.0); if a.run.is_none() { a.run = Some(Running::default()); } }
        self.right = true;
        self.sized();
        self.dirty = true;
        self.run_look();
    }
    pub fn close_run(&mut self) -> bool {
        self.run_stop();
        let is = self.asm_mut().is_some_and(|a| a.run.take().is_some());
        self.dirty |= is;
        is
    }
    /// Reads what is on the board, beside the window.
    fn run_look(&mut self) {
        let Some(a) = self.asm() else { return };
        let file = a.board_file(&self.works, self.file.path.as_deref());
        let runs = a.doc.runs.clone();
        let Some(r) = &a.run else { return };
        if r.looks || r.of.as_ref().is_some_and(|o| o.0 == file && o.1 == runs.programs) { return; }
        let id = self.here;
        let Some(path) = file.clone() else {
            // nothing to look at
            if let Some(r) = self.asm_mut().and_then(|a| a.run.as_mut()) { (r.of, r.why, r.kit) = (Some((None, runs.programs)), None, Some(Arc::default())); }
            return;
        };
        if let Some(r) = self.asm_mut().and_then(|a| a.run.as_mut()) { (r.looks, r.of, r.why) = (true, Some((file.clone(), runs.programs.clone())), None); }
        self.worker.later(move |_| {
            let r = Desk::look(&path, &product::programs(&path, &runs));
            move |a: &mut App| {
                let Some(w) = a.works.iter_mut().find(|w| Some(w.id) == id) else { return };
                let Some(q) = w.asm.as_mut().and_then(|q| q.run.as_mut()) else { return };
                q.looks = false;
                match r { Ok(k) => { q.kit = Some(Arc::new(k)); if a.here == id { a.run_suggest(); } } Err(e) => q.why = Some(e) }
                a.dirty = true;
                a.run_look();
            }
        });
    }
    /// What clearly belongs together is tied without a question. It is one step to undo.
    fn run_suggest(&mut self) {
        let Some(a) = self.asm() else { return };
        let Some(kit) = a.run.as_ref().and_then(|r| r.kit.clone()) else { return };
        if !a.doc.runs.leads.is_empty() { return; }
        let mut runs = a.doc.runs.clone();
        if product::suggest(&a.doc.mech, &kit, &mut runs) == 0 { return; }
        let say = Said::join(runs.leads.iter().map(|l| say!("{} moves the joint {}", l.motor, a.at_name(l.joint))), ", ");
        self.run_edit(move |r, _| *r = runs);
        self.tell_done(say);
    }
    fn run_edit(&mut self, f: impl FnOnce(&mut Runs, &joint::Assembly)) { self.asm_edit(|d| { let mut r = std::mem::take(&mut d.runs); f(&mut r, &d.mech); d.runs = r; Ok(()) }); self.run_look(); }

    pub fn run_start(&mut self) {
        if !self.shapes_ready() { self.tell(say!("The parts are still being built"), None); return; }
        self.asm_halt();
        self.stop_typing();
        self.settle();
        // what was said before would lie over it
        self.say = None;
        let Some(a) = self.asm() else { return };
        if !self.can_run() { return; }
        let board = a.board_file(&self.works, self.file.path.as_deref());
        if a.run.is_none() { self.open_run(); }
        let Some(a) = self.asm() else { return };
        let there = a.doc.without();
        let making = Making { board, mech: a.doc.mech_idle().into_owned(), runs: there.runs.clone(), weights: a.weights().0, skins: if a.doc.runs.touch { a.skins() } else { vec![] } };
        let (was, n) = (a.doc.mech.clone(), a.doc.runs.leads.len());
        match Runner::start(making, self.worker.ringer()) {
            Ok(runner) => if let Some(a) = self.asm_mut() {
                (a.glide, a.apart, a.apart_to, a.explode) = (None, 0.0, 0.0, false);
                if let Some(r) = &mut a.run { r.why = None; r.going = Some(Going { runner, was, shot: Shot::default(), pace: 0.0, still: false, seen: false, past: vec![vec![]; n], hold: None }); }
            },
            Err(e) => self.tell(&e, None),
        }
        self.dirty = true;
    }
    /// Stops it, and everything goes back to where it stood.
    pub fn run_stop(&mut self) -> bool {
        let Some(a) = self.asm_mut() else { return false };
        let Some(g) = a.run.as_mut().and_then(|r| r.going.take()) else { return false };
        a.doc.mech = g.was;
        self.grab = None;
        self.asm_again(false);
        true
    }
    pub fn run_toggle(&mut self) { if !self.run_stop() { self.run_start(); } }
    pub fn run_tell(&mut self, o: Order) { if let Some(g) = self.asm().and_then(|a| a.run.as_ref()?.going.as_ref()) { g.runner.tell(o); } }
    pub fn run_pause(&mut self) { let Some(g) = self.asm_mut().and_then(|a| a.run.as_mut()?.going.as_mut()) else { return }; g.still = !g.still; g.runner.tell(Order::Pause(g.still)); self.dirty = true; }

    /// Takes the newest look at what runs. The thread that runs it rings when there is one, so nothing has to be asked for again and again.
    pub fn run_tick(&mut self) {
        // a page that nobody looks at does not run on
        let here = self.here;
        for w in self.works.iter_mut().filter(|w| Some(w.id) != here) { if let Some(a) = &mut w.asm && let Some(g) = a.run.as_mut().and_then(|r| r.going.take()) { a.doc.mech = g.was; } }
        let Some(w) = self.work_mut() else { return };
        let Some(a) = &mut w.asm else { return };
        let Some(r) = &mut a.run else { return };
        let Some(g) = &mut r.going else { return };
        if let Some(why) = g.runner.over() { r.why = Some(why); self.run_stop(); self.dirty = true; return; }
        let Some(f) = g.runner.take() else { return };
        a.doc.mech = f.mech;
        if !g.still { a.mach.feel(super::machines::Felt { time: f.shot.time, pushes: f.shot.pushes.clone(), at: a.doc.mech.components().iter().map(|c| (c.id, a.doc.mech.world(c.id))).collect() }); }
        g.past.resize(a.doc.runs.leads.len(), vec![]);
        for (p, l) in g.past.iter_mut().zip(&a.doc.runs.leads) { if g.still { break; } p.push(f.shot.seen.motors.iter().find(|m| m.id == l.motor).map_or(0.0, |m| m.speed as f32)); if p.len() > PAST { p.remove(0); } }
        (g.shot, g.pace, g.seen) = (f.shot, f.pace, true);
        if r.kit.as_deref() != Some(&f.kit) { r.kit = Some(Arc::new(f.kit)); }
        w.stand();
        self.dirty = true;
        self.check_soon();
    }
    /// The time of the product, and whether anything has been seen of it. None when it does not run.
    pub fn run_time(&self) -> Option<(f64, bool)> { let g = self.asm()?.run.as_ref()?.going.as_ref()?; Some((g.shot.time, g.seen)) }
    /// Why it does not run.
    pub fn run_why(&self) -> Said { self.asm().and_then(|a| a.run.as_ref()?.why.clone()).or_else(|| self.say.as_ref().map(|s| s.text.clone())).unwrap_or_else(|| say!("It does not run")) }
    /// How it is now, as lines.
    pub fn run_told(&self) -> Option<String> {
        let a = self.asm()?;
        let g = a.run.as_ref()?.going.as_ref()?;
        // for the terminal, so in English
        let who = |c: CompId| String::from(a.who(c));
        let mut l = vec![ecad_say::plain!("After {:.2} s", g.shot.time)];
        for (at, v) in &g.shot.joints { l.push(ecad_say::plain!("  {}  {v:.2}{}", a.at_name(*at).english(), if unit(a, *at) == Unit::Mm { " mm" } else { "°" })); }
        for c in &a.doc.runs.loose { if let Some(p) = a.origin(*c) { l.push(ecad_say::plain!("  {}  at {:.1} {:.1} {:.1}", who(CompId::new(*c)), p.x, p.y, p.z)); } }
        for p in &g.shot.pushes { l.push(ecad_say::plain!("  {} and {} push each other with {:.2} N", who(p.parts[1]), who(p.parts[0]), p.force)); }
        l.extend(a.odd(g).into_iter().map(|w| ecad_say::plain!("  {}", w.english())));
        for m in &g.shot.seen.motors { l.push(ecad_say::plain!("  {}  {:.1}{}  {:.0} mA{}", m.id, m.speed, if m.servo { "°" } else { ecad_say::code(" turns a minute") }, m.amps * 1e3, if m.stuck { ecad_say::code("  stuck") } else { "" })); }
        l.extend(g.shot.seen.lights.iter().map(|q| ecad_say::plain!("  {}  on", q.0)));
        l.extend(g.shot.seen.trouble.iter().map(|q| ecad_say::plain!("  {}", q.english())));
        if !g.shot.seen.said.is_empty() { l.push(ecad_say::code("It said:").into()); l.extend(g.shot.seen.said.lines().map(|q| ecad_say::plain!("  {q}"))); }
        Some(l.join("\n"))
    }

    // ---- the hand ----
    /// Takes hold of what is under the pointer while it runs. `false` where nothing is that can move.
    pub fn run_take(&mut self, p: Pt) -> bool {
        let Some(w) = self.work() else { return false };
        let Some((c, at, _)) = w.comp_under(p) else { return false };
        let Some(a) = &w.asm else { return false };
        if a.doc.mech.component(c).is_none_or(|c| c.ground) { return false; }
        let inside = a.doc.mech.world(c).transform().inverse().point(at);
        let Some(g) = self.asm_mut().and_then(|a| a.run.as_mut()?.going.as_mut()) else { return false };
        g.hold = Some((c, inside, at));
        g.runner.tell(Order::Grab(Some((c, inside, at))));
        true
    }
    pub fn run_holds(&self) -> bool { self.asm().and_then(|a| a.run.as_ref()?.going.as_ref()).is_some_and(|g| g.hold.is_some()) }
    /// Pulls it to where the pointer is, as far from the eye as it was taken.
    pub fn run_pull(&mut self, p: Pt) {
        let Some(w) = self.work_mut() else { return };
        let (x, y) = w.local(p);
        let (ray, way) = (w.eye().ray(x, y), w.eye().ray(f64::from(w.room.w) / 2.0, f64::from(w.room.h) / 2.0).d);
        let Some(g) = w.asm.as_mut().and_then(|a| a.run.as_mut()?.going.as_mut()) else { return };
        let Some((c, inside, at)) = g.hold else { return };
        let k = ray.d.dot(way);
        if k.abs() < 1e-9 { return; }
        let to = ray.o + ray.d * ((at - ray.o).dot(way) / k);
        g.runner.tell(Order::Grab(Some((c, inside, to))));
        self.dirty = true;
    }
    pub fn run_let_go(&mut self) { if let Some(g) = self.asm_mut().and_then(|a| a.run.as_mut()?.going.as_mut()) { g.hold = None; g.runner.tell(Order::Grab(None)); } self.dirty = true; }

    // ---- what is tied to what ----
    fn run_lead(&mut self, motor: String, to: Option<At>) {
        let servo = self.asm().and_then(|a| a.run.as_ref()?.kit.as_ref()?.motors.iter().find(|m| m.id == motor).map(|m| m.servo)).unwrap_or(false);
        self.run_edit(move |r, m| {
            let at = r.leads.iter().position(|l| l.motor == motor);
            let Some(j) = to else { if let Some(i) = at { r.leads.remove(i); } return };
            // a joint has one motor
            r.leads.retain(|l| l.joint != j || l.motor == motor);
            let new = product::lead(m, &motor, servo, j);
            match r.leads.iter().position(|l| l.motor == motor) { Some(i) => r.leads[i] = new, None => r.leads.push(new) }
        });
    }
    fn run_feel(&mut self, i: Option<usize>, to: String, joint: Option<At>) {
        let Some(kit) = self.asm().and_then(|a| a.run.as_ref()?.kit.clone()) else { return };
        self.run_edit(move |r, m| {
            let Some(j) = joint.or_else(|| i.and_then(|i| r.feels.get(i).map(|f| f.joint))).or_else(|| r.leads.first().map(|l| l.joint)).or_else(|| product::movable(m).first().copied()) else { return };
            let new = product::feels(m, &kit, &to, j);
            match i.and_then(|i| r.feels.get_mut(i)) { Some(f) => *f = new, None => r.feels.push(new) }
        });
    }
    fn run_program(&mut self, chip: String) {
        let from = self.asm().and_then(|a| a.board_file(&self.works, self.file.path.as_deref())).and_then(|f| f.parent().map(PathBuf::from));
        let base = from.clone();
        crate::dialog::program(self, &chip.clone(), from, move |a, p| {
            // beside the board only its name is kept, so that the folder can move
            let short = base.as_deref().and_then(|b| p.strip_prefix(b).ok()).unwrap_or(&p).to_string_lossy().into_owned();
            a.run_edit(move |r, _| { r.programs.insert(chip, short); });
        });
    }
}

fn sort(t: Touch) -> Said { match t { Touch::Button => say!("Button"), Touch::Switch => say!("Switch"), Touch::Choice => say!("Switch"), Touch::Knob => say!("Knob"), Touch::Plug => say!("Plug") } }
fn unit(a: &Asm, at: At) -> Unit { a.doc.mech.joint(JointId::new(at.0)).and_then(|j| j.kind.values().get(at.1 as usize).map(|v| v.0)).unwrap_or(Unit::Degrees) }
fn small_para(t: T, s: impl ecad_say::Say) -> El { para(s, small(), t.ink3).margin(0.0, 0.0, 6.0, 0.0) }

pub fn panel(v: &V<'_>, a: &Asm) -> El {
    let Some(r) = &a.run else { return row() };
    match &r.going { Some(g) => runs(v, a, r, g), None => ties(v, a, r) }
}

/// Before it runs: what turns what, and what presses what.
fn ties(v: &V<'_>, a: &Asm, r: &Running) -> El {
    let (t, app) = (v.t, v.a);
    let d = &a.doc.runs;
    let mut l = vec![title(t, Some("motor"), say!("Simulate"), Some(para(if a.board_file(&app.works, app.file.path.as_deref()).is_some() { say!("The program on the board works, and its motors move the joints") } else { say!("Parts fall, swing and push each other. With a circuit board in the assembly, its program moves the joints") }, body(), t.ink2)))];
    if let Some(why) = &r.why { l.push(section(t, true).kid(note(t, Mood::Bad, why, vec![]))); }
    let foot = |ok: bool| Some(row().gap(8.0).kid(btn(t, None, say!("Close"), Look::Plain, act(|a| { a.close_run(); })).even()).kid(off(btn(t, Some("play"), say!("Run"), Look::Main, act(|a| a.run_start())).id("run-go").even(), !ok)));
    let Some(kit) = &r.kit else {
        if r.why.is_none() { l.push(section(t, true).kid(check(t, Mood::Plain, say!("Looking at the board"), None))); }
        return frame(t, "right-run", l, foot(false));
    };
    let joints = product::movable(&a.doc.mech);
    let pick = |key: String, now: Said, none: Said, list: Vec<(At, Said)>, does: Arc<dyn Fn(&mut App, Option<At>)>| {
        let t = v.t;
        select(t, "run-joint", None, &now, 30.0, move |a, k| {
            let mut l: Vec<Entry> = vec![];
            for (at, n) in &list { let (does, at) = (does.clone(), *at); l.push(entry(Some("joint"), n.clone(), act(move |a| does(a, Some(at))))); }
            if !none.is_empty() { let does = does.clone(); l.push(divider()); l.push(entry(None, none.clone(), act(move |a| does(a, None)))); }
            a.open_menu(To::Key(k), Side::BelowEnd, l);
        }).id(("run-joint", key)).max_w(180.0)
    };
    let named = || joints.iter().map(|j| (*j, a.at_name(*j))).collect::<Vec<_>>();

    let board = a.board_file(&app.works, app.file.path.as_deref()).is_some();
    let mut e = section(t, true).kid(head(t, say!("Motors")));
    if kit.motors.is_empty() { e = e.kid(small_para(t, say!("The board has no motor yet. In the ECAD, put one in the schematic, or a plug at the outputs of a motor driver."))); }
    for m in &kit.motors {
        let at = d.leads.iter().position(|l| l.motor == m.id);
        let id = m.id.clone();
        let now = at.map_or(say!("Nothing"), |i| a.at_name(d.leads[i].joint));
        e = e.kid(row().min_h(36.0).gap(8.0).justify(Put::Between).kid(line(say!("{} moves", m.id), mid(), t.ink)).kid(pick(m.id.clone(), now, say!("Nothing"), named(), Arc::new(move |a, j| a.run_lead(id.clone(), j)))));
        if !m.value.is_empty() { e = e.kid(small_para(t, m.value.clone())); }
        let Some(i) = at else { continue };
        let i = i as u16;
        let mm = unit(a, d.leads[i as usize].joint) == Unit::Mm;
        e = e.kid(kv(t, if mm { say!("One turn moves it, mm") } else { say!("One turn moves it") }, app.anum(ANum::RunPer(i), "panel")).tip(say!("One turn of the motor"), "", say!("With a gear of 1:50 in between, one turn moves the joint by 7.2°. Below zero it goes the other way")))
            .kid(kv(t, if mm { say!("Friction, N") } else { say!("Friction, Nm") }, app.anum(ANum::RunRubs(i), "panel")).tip(say!("Friction"), "", say!("What gears and bearings brake, felt at the joint")));
        if m.servo { e = e.kid(kv(t, say!("Where it stands at 0°"), app.anum(ANum::RunZero(i), "panel"))); }
    }
    if board { l.push(e); }

    let mut e = section(t, false).kid(head(t, say!("Switches and sensors the joints reach")));
    if d.feels.is_empty() { e = e.kid(small_para(t, say!("None yet. An end switch, a knob or a sensor of the board can follow a joint."))); }
    for (i, f) in d.feels.iter().enumerate() {
        let hand = kit.hands.iter().find(|h| h.id == f.to);
        let what = hand.map_or_else(|| kit.feels.iter().find(|q| q.id == f.to).map_or(Said::default(), |q| Said::known(q.name.clone())), |h| sort(h.touch));
        let to = f.to.clone();
        e = e.kid(row().min_h(36.0).gap(8.0).justify(Put::Between).kid(line(say!("{} by", f.to), mid(), t.ink)).kid(row().gap(4.0).kid(pick(ecad_say::plain!("feel {i}"), a.at_name(f.joint), Said::default(), named(), Arc::new(move |a, j| a.run_feel(Some(i), to.clone(), j)))).kid(ib_small(t, "close", false, act(move |a| a.run_edit(move |r, _| if i < r.feels.len() { r.feels.remove(i); }))).id(("run-feel-off", i)).tip(say!("Leave it out"), "", ""))));
        let i = i as u16;
        let to = f.to.clone();
        e = e.kid(row().min_h(32.0).gap(8.0).kid(line(if f.gives.is_some() { say!("{what} goes from") } else { say!("Pressed from") }, body(), t.ink2).grow(1.0)).kid(app.anum(ANum::RunFrom(i), "panel")).kid(line(say!("to"), body(), t.ink2)).kid(app.anum(ANum::RunTill(i), "panel")))
            .kid(row().margin(0.0, 0.0, 6.0, 0.0).kid(link(t, if f.gives.is_some() { say!("Over its whole way") } else { say!("Use where it is now") }, act(move |a| a.run_feel(Some(i as usize), to.clone(), None)))));
    }
    let free: Vec<(String, Said)> = kit.hands.iter().filter(|h| h.touch != Touch::Plug).map(|h| (h.id.clone(), Said::join([sort(h.touch), Said::name(h.value.clone())], ", "))).chain(kit.feels.iter().map(|f| (f.id.clone(), say!("Sensor for {}", Said::known(f.name.clone()))))).filter(|q| !d.feels.iter().any(|f| f.to == q.0)).collect();
    if !free.is_empty() && !joints.is_empty() {
        e = e.kid(select(t, "run-feel-add", None, say!("Add one"), 30.0, move |a, k| {
            let l = free.iter().map(|(id, say)| { let to = id.clone(); entry(None, Said::name(id.clone()), act(move |a| a.run_feel(None, to.clone(), None))).hint(say.clone()) }).collect();
            a.open_menu(To::Key(k), Side::Below, l);
        }).own(Put::Start));
    }
    if board { l.push(e); }
    l.push(touching(v, a));

    if !kit.chips.is_empty() {
        let mut e = section(t, false).kid(head(t, say!("Program")));
        for c in &kit.chips {
            let id = c.id.clone();
            let name = c.program.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
            e = e.kid(kv(t, Said::name(ecad_say::plain!("{} {}", c.id, c.name)), link(t, name.map_or(say!("Choose a file"), Said::name), act(move |a| a.run_program(id.clone())))));
            if c.program.is_none() { e = e.kid(check(t, Mood::Warn, say!("It has no program, so it does nothing"), None)); }
        }
        l.push(e);
    }
    let down = |d: &Down| match d { Down::Below => say!("Down"), Down::Above => say!("Up"), Down::Front => say!("To the front"), Down::Back => say!("To the back"), Down::Left => say!("To the left"), Down::Right => say!("To the right"), Down::Nowhere => say!("Nowhere") };
    let is = d.down.clone();
    let open = a.weights().1;
    let mut e = section(t, false).kid(head(t, say!("Weight"))).kid(row().min_h(36.0).gap(8.0).justify(Put::Between).kid(line(say!("Things fall"), body(), t.ink2)).kid(select(t, "run-down", None, down(&is), 30.0, move |a, k| {
        let l = Down::ALL.iter().map(|q| { let to = q.clone(); entry(None, down(q), act(move |a| { let to = to.clone(); a.run_edit(move |r, _| r.down = to); })).on(*q == is) }).collect();
        a.open_menu(To::Key(k), Side::BelowEnd, l);
    }).max_w(180.0)));
    if open > 0 { e = e.kid(check(t, Mood::Warn, if open == 1 { say!("One body has no material, and so no weight") } else { say!("{open} bodies have no material, and so no weight") }, Some(link(t, say!("Which"), act(|a| { a.close_run(); a.show_list(true); }))))); }
    l.push(e);
    // why it cannot run stands where one looks first
    let lost = product::lost(kit, d);
    if !lost.is_empty() { l.insert(1, section(t, false).kids(lost.iter().map(|w| check(t, Mood::Bad, w.clone(), None)))); }
    let tied = !d.leads.is_empty() || !d.feels.is_empty();
    let falls = d.touch && !d.loose.is_empty();
    let swings = !board && !joints.is_empty();
    if !(tied || falls || swings) { l.insert(1, section(t, false).kid(check(t, Mood::Plain, if board && !joints.is_empty() { say!("Say first which joint a motor moves, or which parts are loose") } else { say!("Say first which parts are loose") }, None))); }
    frame(t, "right-run", l, foot((tied || falls || swings) && lost.is_empty() && v.a.shapes_busy() == 0))
}

/// Which parts push each other, and how.
fn touching(v: &V<'_>, a: &Asm) -> El {
    let (t, app) = (v.t, v.a);
    let d = &a.doc.runs;
    let mut e = section(t, false).kid(head(t, say!("Contact"))).kid(switch(t, say!("Parts push each other"), d.touch, act(|a| a.run_edit(|r, _| r.touch = !r.touch))).id("run-touch"));
    if !d.touch { return e; }
    e = e.kid(kv(t, say!("Friction coefficient"), app.anum(ANum::RunGrip, "panel")).tip(say!("Friction coefficient"), "", say!("Oiled steel has about 0.1, dry metal and plastic 0.3, rubber 0.8")))
        .kid(kv(t, say!("Bounce"), app.anum(ANum::RunBounce, "panel")).tip(say!("Bounce"), "", say!("0 stays where it falls, 1 jumps back as high as it came from\nAlso known as Restitution")));
    let free: Vec<(CompId, Said)> = a.unheld().into_iter().filter(|c| !d.loose.contains(&c.number())).map(|c| (c, a.name(c))).collect();
    for (i, c) in d.loose.iter().enumerate() {
        let c = *c;
        e = e.kid(row().min_h(32.0).gap(8.0).justify(Put::Between).kid(line(say!("{} is loose", a.name(CompId::new(c))), body(), t.ink)).kid(ib_small(t, "close", false, act(move |a| a.run_edit(move |r, _| r.loose.retain(|q| *q != c)))).id(("run-loose-off", i)).tip(say!("It stays where it is"), "", "")));
    }
    if d.loose.is_empty() && !free.is_empty() { e = e.kid(small_para(t, say!("Parts without a joint stay where they are. A loose one falls and gets pushed around."))); }
    if !free.is_empty() {
        e = e.kid(select(t, "run-loose-add", None, say!("Add a loose part"), 30.0, move |a, k| {
            let mut l: Vec<Entry> = vec![];
            if free.len() > 1 { let all: Vec<u32> = free.iter().map(|c| c.0.number()).collect(); l.push(entry(None, say!("All without a joint"), act(move |a| { let all = all.clone(); a.run_edit(move |r, _| r.loose.extend(all)); }))); l.push(divider()); }
            l.extend(free.iter().map(|(c, n)| { let c = c.number(); entry(None, n.clone(), act(move |a| a.run_edit(move |r, _| r.loose.push(c)))) }));
            a.open_menu(To::Key(k), Side::Below, l);
        }).own(Put::Start));
    }
    if !d.loose.is_empty() { e = e.kid(switch(t, say!("Floor under everything"), d.floor, act(|a| a.run_edit(|r, _| r.floor = !r.floor))).id("run-floor")); }
    e
}

/// The line of a motor: how fast it was in the last looks.
fn trace(t: T, past: &[f32]) -> El {
    let past = past.to_vec();
    draw(move |b, n| {
        let most = past.iter().fold(1e-3f32, |m, v| m.max(v.abs()));
        let (y0, h) = (n.r.mid().y, n.r.h / 2.0 - 1.0);
        b.fill(rect(n.r.x, y0 - 0.5, n.r.w, 1.0), 0.0, t.line);
        let w = n.r.w / PAST as f32;
        for (i, v) in past.iter().enumerate() { let y = h * v / most; b.fill(rect(n.r.x + w * i as f32, y0 - y.max(0.0), w.max(1.0), y.abs().max(1.0)), 0.0, t.blue); }
    }).h(34.0)
}
fn motor(t: T, a: &Asm, g: &Going, m: &Turns) -> El {
    let led = a.doc.runs.leads.iter().position(|l| l.motor == m.id);
    let mut e = col().kid(kv(t, Said::join([Said::name(m.id.clone()), led.map_or(Said::default(), |i| a.at_name(a.doc.runs.leads[i].joint))], ", "), value(t, if m.servo { say!("{}°", fmt(m.speed, 0)) } else { say!("{} /min", fmt(m.speed, 0)) })));
    if let Some(p) = led.and_then(|i| g.past.get(i)) { e = e.kid(trace(t, p)); }
    if let Some(i) = led {
        let at = a.doc.runs.leads[i].joint;
        let mm = unit(a, at) == Unit::Mm;
        if let Some(v) = g.shot.joints.get(&at) { e = e.kid(kv(t, say!("Stands at"), value(t, if mm { say!("{} mm", fmt(*v, 1)) } else { say!("{}°", fmt(*v, 1)) }))); }
        if let Some(l) = g.shot.loads.get(i) { e = e.kid(kv(t, say!("Has to hold"), value(t, if mm { say!("{} N", fmt(l.abs(), 2)) } else { say!("{} Nm", fmt(l.abs(), 3)) }))); }
    }
    e = e.kid(kv(t, say!("Current"), value(t, if m.amps < 1.0 { say!("{} mA", fmt(m.amps * 1e3, 0)) } else { say!("{} A", fmt(m.amps, 2)) })));
    if m.stuck { e = e.kid(check(t, Mood::Warn, say!("{} pushes and does not move", m.id), None)); }
    if m.lost > 0 { e = e.kid(check(t, Mood::Warn, say!("{} lost {n} step|{} lost {n} steps", m.id, n = m.lost as usize), None)); }
    e.margin(0.0, 0.0, 8.0, 0.0)
}
/// Where a joint stands while it runs.
pub fn stands(t: T, kind: &joint::Kind, now: f64) -> El { value(t, if kind.values().first().is_some_and(|v| v.0 == Unit::Mm) { say!("{} mm", fmt(now, 1)) } else { say!("{}°", fmt(now, 1)) }) }
fn slider(t: T, id: String, at: f64) -> El {
    let (f, id2) = (at.clamp(0.0, 1.0) as f32, id.clone());
    draw(move |b, w| { let (x0, x1, y) = (w.r.x + 7.0, w.r.right() - 7.0, w.r.mid().y); let x = x0 + (x1 - x0) * f; b.fill(rect(x0, y - 1.5, x1 - x0, 3.0), 1.5, t.line); b.fill(rect(x0, y - 1.5, x - x0, 3.0), 1.5, t.blue); b.panel(rect(x - 6.0, y - 6.0, 12.0, 12.0), 6.0, t.field, 1.5, t.blue); })
        .id(("run-knob", id.clone())).h(24.0).min_w(110.0).cursor(Cursor::Slide).drag(move |d: Drag| { let id = id.clone(); Some(act(move |a| if d.phase == Phase::Move { a.run_tell(Order::Press(id.clone(), f64::from((d.at.x - d.r.x - 7.0) / (d.r.w - 14.0).max(1.0)).clamp(0.0, 1.0))); })) }).steps(move |n| { let id = id2.clone(); Some(act(move |a| a.run_tell(Order::Press(id.clone(), (at + n * 0.05).clamp(0.0, 1.0))))) }).named(say!("How far it is pressed")).holds(format!("{} %", fmt(at * 100.0, 0)))
}

/// While it runs.
fn runs(v: &V<'_>, a: &Asm, r: &Running, g: &Going) -> El {
    let t = v.t;
    let foot = Some(row().gap(8.0).kid(btn(t, Some(if g.still { "play" } else { "pause" }), if g.still { say!("Go on") } else { say!("Pause") }, Look::Plain, act(|a| a.run_pause())).id("run-pause").even()).kid(btn(t, Some("halt"), say!("Stop"), Look::Main, act(|a| { a.run_stop(); })).id("run-stop").even()));
    let mut l = vec![title(t, Some("motor"), if g.still { say!("Paused") } else { say!("It runs") }, Some(para(if g.seen { pace(g) } else { say!("It begins") }, body(), t.ink2)))];
    let s = &g.shot.seen;
    if !g.seen { return frame(t, "right-run", l, foot); }
    let mut told: Vec<El> = s.trouble.iter().map(|w| check(t, Mood::Warn, w.clone(), None)).collect();
    if let Some(h) = a.check.hits.first() { let (p, q) = (a.name(a.pieces[h.a].comp), a.name(a.pieces[h.b].comp)); told.push(check(t, Mood::Bad, say!("{p} runs {} mm into {q}", fmt(h.depth, 1)), None)); }
    told.extend(a.odd(g).into_iter().map(|w| check(t, Mood::Warn, w, None)));
    if g.shot.stiff > 0 { told.push(check(t, Mood::Warn, say!("{} loose joints are too many to follow, so they stay still", g.shot.stiff), None)); }
    if !told.is_empty() { l.push(section(t, true).kids(told)); }
    if let Some(kit) = &r.kit {
        let mut e = section(t, l.len() == 1).kid(head(t, say!("Press and turn")));
        let mut any = false;
        for (i, h) in kit.hands.iter().enumerate().filter(|h| h.1.touch != Touch::Plug) {
            any = true;
            let now = s.hands.get(i).copied().unwrap_or(0.0);
            let id = h.id.clone();
            let name = Said::name(if h.value.is_empty() || h.value.len() > 18 { h.id.clone() } else { ecad_say::plain!("{} {}", h.id, h.value) });
            let by = a.doc.runs.feels.iter().find(|f| f.to == h.id).map(|f| a.at_name(f.joint));
            e = e.kid(match (by, h.touch) {
                (Some(j), Touch::Knob) => kv(t, name, value(t, say!("{} % by {j}", fmt(now * 100.0, 0)))),
                (Some(j), _) => kv(t, name, value(t, if now > 0.5 { say!("Pressed by {j}") } else { say!("Free") })),
                (None, Touch::Button) => kv(t, name, btn(t, None, say!("Press"), if now > 0.5 { Look::Main } else { Look::Plain }, act(move |a| a.run_tell(Order::Tap(id.clone())))).id(("run-press", h.id.clone()))),
                (None, Touch::Knob) => kv(t, name, slider(t, h.id.clone(), now)),
                (None, _) => switch(t, &name, now > 0.5, act(move |a| a.run_tell(Order::Press(id.clone(), if now > 0.5 { 0.0 } else { 1.0 })))).id(("run-press", h.id.clone())),
            });
        }
        if any { l.push(e); }
    }
    if !s.motors.is_empty() { l.push(section(t, false).kid(head(t, say!("Motors"))).kids(s.motors.iter().map(|m| motor(t, a, g, m)))); }
    if !g.shot.pushes.is_empty() {
        let mut p: Vec<_> = g.shot.pushes.iter().collect();
        p.sort_by(|a, b| b.force.total_cmp(&a.force));
        p.truncate(8);
        // in an order that stays, so that nothing jumps about
        p.sort_by_key(|p| p.parts);
        l.push(section(t, l.len() == 1).kid(head(t, say!("Contact forces"))).kids(p.iter().map(|p| kv(t, say!("{} on {}", a.who(p.parts[1]), a.who(p.parts[0])), value(t, say!("{} N", fmt(p.force, if p.force < 10.0 { 2 } else { 0 })))))));
    }
    if !s.lights.is_empty() {
        l.push(section(t, false).kid(head(t, say!("Lights that are on"))).kid(row().wrap().gap(10.0).kids(s.lights.iter().map(|(n, c, _)| { let c = app_ui::geom::rgba(c[0], c[1], c[2], 1.0); row().gap(6.0).kid(draw(move |b, n| b.fill(n.r, 5.0, c)).size(10.0, 10.0)).kid(line(n.clone(), body(), t.ink)) }))));
    }
    if !s.said.is_empty() {
        let n = s.said.lines().count();
        let last = s.said.lines().skip(n.saturating_sub(8)).collect::<Vec<_>>().join("\n");
        l.push(section(t, false).kid(head(t, say!("What the program says"))).kid(text(last, size(13.5)).ink(t.ink).wrap().id("run-said")));
    }
    frame(t, "right-run", l, foot)
}
/// "3.2 s, at a fifth of its speed"
pub fn pace(g: &Going) -> Said {
    let s = say!("{} s", fmt(g.shot.time, 1));
    if g.still { s } else if g.pace > 0.9 { say!("{s}, as fast as in life") } else { say!("{s}, at {} % of its true speed", fmt((g.pace * 100.0).max(1.0), 0)) }
}
/// What a click on something does here.
pub fn hint(g: Option<&Going>) -> Said { if g.is_some() { say!("**Drag** a part to pull at it, **Space** pauses, **Esc** stops it") } else { say!("**Space** runs it, **Esc** closes this") } }
/// Whether a number of a joint is an angle or a length.
pub trait Kinds { fn kind_of(&self, at: At) -> app_doc::steps::Kind; }
impl Kinds for app_doc::Assembly { fn kind_of(&self, at: At) -> app_doc::steps::Kind { match self.mech.joint(JointId::new(at.0)).and_then(|j| j.kind.values().get(at.1 as usize).map(|v| v.0)) { Some(Unit::Mm) => app_doc::steps::Kind::Length, _ => app_doc::steps::Kind::Angle } } }

const HELP: &str = ecad_say::code("Runs a product without a window: parts fall, swing and push each other. With a circuit board in it its program works, its motors move the joints, and those press its switches.
What moves what and which parts are loose is said once in the window, under Simulate, and kept in the file. The file is not changed here.

  run product.cad [what to do, one after the other]

  wait 2             lets 2 seconds go by. Without anything it is one second
  press SW1          presses a button and lets it go again
  hold SW1           holds it down, or closes a switch
  release SW1        lets it go
  set RV1 0.5        turns a knob, from 0 to 1, or lets a sensor feel something: set U3.temperature 60
  say \"text\"         types something to the program
  --table out.csv    time, joints, motors and lights, line by line
  --shot name.png    a picture of how it stands at the end");

impl App {
    /// What runs as one line of a table, with the line above it.
    pub fn run_row(&self) -> Option<(String, String)> {
        let a = self.asm()?;
        let r = a.run.as_ref()?;
        let (g, kit) = (r.going.as_ref()?, r.kit.as_ref()?);
        if !g.seen { return None; }
        let cell = |s: String| if s.contains([',', '"', '\n']) { ecad_say::plain!("\"{}\"", s.replace('"', "\"\"")) } else { s };
        let (mut head, mut l) = (vec!["seconds".to_string()], vec![ecad_say::plain!("{:.4}", g.shot.time)]);
        for (at, v) in &g.shot.joints { head.push(cell(ecad_say::plain!("{} {}", a.at_name(*at).english(), if unit(a, *at) == Unit::Mm { "mm" } else { "degrees" }))); l.push(ecad_say::plain!("{v:.3}")); }
        for c in &a.doc.runs.loose { if let Some(p) = a.origin(*c) { let n = a.name(CompId::new(*c)); head.extend(["x", "y", "z"].map(|x| cell(ecad_say::plain!("{} {x} mm", n.english())))); l.extend([p.x, p.y, p.z].map(|v| ecad_say::plain!("{v:.3}"))); } }
        for m in &g.shot.seen.motors { head.extend([ecad_say::plain!("{} {}", m.id, ecad_say::code(if m.servo { "degrees" } else { "turns a minute" })), ecad_say::plain!("{} A", m.id)]); l.extend([ecad_say::plain!("{:.3}", m.speed), ecad_say::plain!("{:.4}", m.amps)]); }
        for (h, v) in kit.hands.iter().zip(&g.shot.seen.hands).filter(|h| h.0.touch != Touch::Plug) { head.push(h.id.clone()); l.push(ecad_say::plain!("{v:.2}")); }
        Some((head.join(","), l.join(",")))
    }
}
/// `run product.cad press SW1 wait 2`, for scripts and for computers without a screen.
pub fn command(words: &[String]) -> Result<(), Said> {
    use crate::{front::Front, set, shot};
    if words.iter().any(|w| w == "--help" || w == "-h") { println!("{HELP}"); return Ok(()); }
    enum Do { Wait(f64), Tell(Vec<Order>) }
    let (mut file, mut table, mut picture, mut all_of) = (None, None::<PathBuf>, None::<PathBuf>, vec![]);
    let mut it = words.iter();
    while let Some(w) = it.next() {
        let mut want = |what: &str| it.next().cloned().ok_or_else(|| ecad_say::plain!("{w} wants {what} after it"));
        let number = |s: String| s.parse::<f64>().ok().filter(|v| v.is_finite()).ok_or_else(|| ecad_say::plain!("{s} is not a number"));
        match w.as_str() {
            _ if file.is_none() && !w.starts_with("--") => file = Some(std::path::absolute(w).unwrap_or_else(|_| w.into())),
            "wait" => { let s = number(want("seconds")?)?; if !(0.0..=3600.0).contains(&s) { return Err(ecad_say::code("wait wants 0 to 3600 seconds").into()); } all_of.push(Do::Wait(s)); }
            "press" => all_of.push(Do::Tell(vec![Order::Tap(want("a button")?)])),
            "hold" => all_of.push(Do::Tell(vec![Order::Press(want("a button")?, 1.0)])),
            "release" => all_of.push(Do::Tell(vec![Order::Press(want("a button")?, 0.0)])),
            "set" => { let id = want("a knob or a sensor")?; all_of.push(Do::Tell(vec![Order::Press(id, number(want("a number")?)?)])); }
            "say" => all_of.push(Do::Tell(vec![Order::Say(want("a text")? + "\n")])),
            "--table" => table = Some(want("a file")?.into()),
            "--shot" => picture = Some(want("a file")?.into()),
            _ => return Err(ecad_say::plain!("{w} is not known here.\n\n{HELP}").into()),
        }
    }
    let Some(file) = file else { return Err(HELP.into()) };
    if !all_of.iter().any(|d| matches!(d, Do::Wait(_))) { all_of.push(Do::Wait(1.0)); }
    let homes = set::Homes::find();
    let mut f = Front::new(set::Settings::find(&homes), homes, Box::new(shot::Pocket::default()))?;
    f.app.only_looks = true;
    f.app.open_path(file.clone());
    let mut s = shot::Script::new(f, app_draw::Size { w: 1600, h: 940 }, 1.0, app_draw::Power::Thrifty);
    s.rest()?;
    let app = &mut s.f.app;
    // the one with a board, or else the first that has something to run
    let all: Vec<_> = app.works.iter().filter(|w| w.asm.is_some()).map(|w| w.id).collect();
    let board = |w: &&crate::work::Work| w.asm.as_ref().is_some_and(|a| a.board_file(&app.works, Some(&file)).is_some());
    let id = app.works.iter().find(board).map(|w| w.id).or_else(|| all.into_iter().find(|w| { app.go(Some(*w)); app.can_run() }));
    let Some(id) = id else { return Err(if app.works.is_empty() { app.say.as_ref().map_or(Said::same("It cannot be opened"), |s| s.text.clone()) } else { ecad_say::plain!("{} has no assembly in which something moves", file.display()).into() }) };
    app.go(Some(id));
    s.rest()?;
    if table.is_some() { s.table = Some(vec![]); }
    s.run_on(0.0)?;
    for d in all_of { match d { Do::Wait(t) => s.run_on(t)?, Do::Tell(l) => for o in l { s.f.app.run_tell(o); } } }
    println!("{}", s.f.app.run_told().unwrap_or_else(|| s.f.app.run_why().into()));
    if let (Some(to), Some(l)) = (&table, &s.table) { std::fs::write(to, l.join("\n") + "\n").map_err(|e| ecad_say::plain!("{}: {e}", to.display()))?; }
    if let Some(p) = &picture { s.shot(p)?; }
    Ok(())
}
