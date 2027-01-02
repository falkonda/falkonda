//! Cables that the board app knows already: which plug goes to which, by which wires, and where they branch. Here they only get their way
//! through the case.
use ecad_say::{Said, say};
use super::cables::meant;
use super::{Asm, On};
use crate::app::App;
use app_board::harness::{self, Limb, Looms, Plug, Tip};
use app_cable::plan::plan;
use app_doc::app_joint::CompId;
use app_doc::assembly::{Grip, Of};
use app_doc::cables::{Cable, Sort, Stop, Wire};
use kern_math::Vec3;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

/// The place of a stop at a plug of a board. It is found again by the name of that plug.
pub const PLUG: u32 = 77;

#[derive(Default)]
pub struct Found { /** For which boards somebody looked. */ of: Vec<PathBuf>, pub file: Option<PathBuf> }

fn same(a: &Path, b: &Path) -> bool { a == b || a.canonicalize().ok().is_some_and(|a| b.canonicalize().is_ok_and(|b| a == b)) }

impl Asm {
    /// Where a cable goes into a plug of a board that is a component here, seen from that component.
    pub fn plug_place(&self, comp: CompId, plug: &str) -> Option<(Vec3, Vec3)> {
        let l: Vec<_> = self.pieces.iter().filter(|p| p.comp == comp && p.is().name == plug).collect();
        if let Some((p, m)) = l.iter().find_map(|p| Some((p, p.is().mouth?))) { return Some((p.local.point(m.0), p.local.direction(m.1))); }
        // it does not say where it opens: away from the board
        let p = l.first()?;
        let b = p.is().shown.seen.mesh.bounds;
        let (c, up) = (b.center(), b.max.z > 0.1);
        Some((p.local.point(Vec3::new(c.x, c.y, if up { b.max.z } else { b.min.z })), p.local.direction(if up { Vec3::Z } else { -Vec3::Z })))
    }
}
fn stop(a: &Asm, boards: &[(CompId, PathBuf)], q: &Plug, id: u32) -> Option<Stop> {
    let comp = boards.iter().filter(|b| same(&b.1, &q.file)).nth(q.no)?.0;
    let (at, way) = a.plug_place(comp, &q.plug)?;
    Some(Stop { id, on: comp.number(), at: [at.x, at.y, at.z], way: Some([way.x, way.y, way.z]), grip: Grip { spot: PLUG, ..Grip::default() }, name: q.plug.clone(), ..Stop::default() })
}
/// The same two plugs, whichever comes first.
fn alike(c: &Cable, l: &[Option<(u32, String)>; 2]) -> bool {
    let end = |s: Option<&Stop>| s.filter(|s| s.tie.is_none()).map(|s| (s.on, s.name.clone()));
    let own = [end(c.stops.first()), end(c.stops.last())];
    own == *l || (own[0] == l[1] && own[1] == l[0])
}

impl App {
    /// The boards that stand in the open assembly, each with its file.
    pub(super) fn boards_in(&self) -> Vec<(CompId, PathBuf)> {
        let Some(a) = self.asm() else { return vec![] };
        a.doc.mech.components().iter().filter_map(|c| { let Of::Part(p) = *a.doc.of(c.id) else { return None }; let w = self.works.iter().find(|w| w.id == p)?; w.part.circuits().next().map(|q| (c.id, PathBuf::from(&q.1.board.file))) }).collect()
    }
    /// Looks once whether the board app has a product with these boards.
    pub fn looms_tick(&mut self) {
        if self.asm().is_none() || self.only_looks { return; }
        let mut l: Vec<PathBuf> = self.boards_in().into_iter().map(|b| b.1).collect();
        l.sort();
        l.dedup();
        let Some(a) = self.asm_mut() else { return };
        if a.cables.looms.of == l { return; }
        a.cables.looms = Found { of: l.clone(), file: None };
        if l.is_empty() { return; }
        let id = self.here;
        self.worker.later(move |_| { let f = l.iter().find_map(|b| harness::near(b)); move |a: &mut App| if a.here == id && let Some(q) = a.asm_mut() && q.cables.looms.of == l { q.cables.looms.file = f; a.dirty = true; } });
    }
    /// Reads the cables of the board app and leads them from plug to plug.
    pub fn bring_looms(&mut self) {
        let Some(file) = self.asm().and_then(|a| a.cables.looms.file.clone()) else { self.tell(say!("The board app has no product with these boards. Add both boards to one there, and join their plugs."), None); return };
        self.looms_of(file);
    }
    pub fn looms_of(&mut self, file: PathBuf) {
        self.asm_halt();
        let boards = self.boards_in();
        let Some(id) = self.here else { return };
        let hold = self.long(say!("Reading the cables"));
        self.worker.later(move |_| { let r = harness::read(&file); move |a: &mut App| { drop(hold); if a.here != Some(id) { return; } match r { Ok(l) => a.lead_looms(l, &boards), Err(e) => a.tell(&say!("The cables cannot be read: {e}"), None) } } });
    }
    fn lead_looms(&mut self, l: Looms, boards: &[(CompId, PathBuf)]) {
        let Some(a) = self.asm() else { return };
        let mut lost: Vec<Said> = vec![];
        let (mut doc, mut fresh, mut kept) = (a.doc.cables.clone(), vec![], 0);
        // which cable each of them became, for those that branch off it
        let mut of: Vec<Option<u32>> = vec![None; l.limbs.len()];
        let mut next = doc.keys().max().map_or(1, |k| k + 1);
        for (i, q) in l.limbs.iter().enumerate() {
            let wires: Vec<Wire> = q.wires.iter().map(|w| Wire { name: w.name.clone(), color: w.color.clone(), mm2: w.mm2.unwrap_or(Wire::default().mm2), from: w.from.clone(), to: w.to.clone() }).collect();
            let ends = q.ends.each_ref().map(|t| if let Tip::Plug(p) = t { stop(a, boards, p, 0) } else { None });
            let names = ends.each_ref().map(|s| s.as_ref().map(|s| (s.on, s.name.clone())));
            // it is there already and keeps its way
            if let Some((k, c)) = doc.iter_mut().find(|(_, c)| names.iter().any(Option::is_some) && alike(c, &names)) { c.wires = wires; if q.thick > 0.0 { c.d = Some(q.thick); } kept += 1; of[i] = Some(*k); continue; }
            let gone = |t: &Tip| match t { Tip::Plug(p) => say!("{} of {}", p.plug, p.board), Tip::Branch(_, n) => say!("branch {n}") };
            let there = q.ends.iter().zip(&ends).all(|(t, s)| match t { Tip::Plug(_) => s.is_some(), Tip::Branch(o, _) => of[*o].is_some() });
            if !there { lost.extend(q.ends.iter().zip(&ends).filter(|(t, s)| matches!(t, Tip::Plug(_)) && s.is_none()).map(|(t, _)| gone(t))); continue; }
            of[i] = Some(next);
            fresh.push((i, next, ends, wires));
            next += 1;
        }
        lost.sort();
        lost.dedup();
        if fresh.is_empty() { 
            if kept > 0 { self.asm_edit(|d| { d.cables = doc; Ok(()) }); }
            self.tell(&if !lost.is_empty() { say!("These plugs are not in this assembly: {}", Said::join(lost.clone(), ", ")) } else if kept > 0 { say!("All cables of the board app are here already. Their wires are as new.") } else { say!("There is no cable between these boards in the board app yet") }, None);
            return;
        }
        let (mech, solids, ok, limbs, before) = (a.doc.mech.clone(), a.solids(), meant(&a.doc), l.limbs, a.cables.runs.clone());
        let hold = self.long(say!("Leading the cables"));
        let id = self.here;
        self.worker.later(move |_| {
            let mut runs = before;
            let new = fresh.len();
            for (i, k, ends, wires) in fresh {
                let q: &Limb = &limbs[i];
                let mut stops = vec![];
                for (n, (t, s)) in q.ends.iter().zip(ends).enumerate() {
                    let id = n as u32 + 1;
                    match (t, s) {
                        (Tip::Plug(_), Some(s)) => stops.push(Stop { id, ..s }),
                        (Tip::Branch(o, name), _) => if let Some(o) = of[*o] && let Some(s) = doc.get(&o).and_then(|c: &Cable| c.stops.iter().find(|s| s.name == *name)) { stops.push(Stop { id, on: s.on, at: s.at, tie: Some((o, s.id)), name: format!("Branch {name}"), ..Stop::default() }); },
                        _ => {}
                    }
                }
                if stops.len() < 2 { continue; }
                doc.insert(k, Cable { name: q.name.clone(), sort: Sort::Bundle, d: (q.thick > 0.0).then_some(q.thick), wires, stops, ..Cable::default() });
                if q.branches.is_empty() { continue; }
                // it runs free first. Where it comes along, there it branches
                let Some(r) = plan(&mech, &doc, &solids, &ok, &runs, &AtomicBool::new(false)) else { continue };
                runs = r;
                let (Some(run), Some(c)) = (runs.get(&k), doc.get_mut(&k)) else { continue };
                let on = c.stops[0].on;
                // a place that stays clear of all that moves. What fits is only known when it is laid, so a few are tried
                let places: Vec<Vec<Vec3>> = q.branches.iter().map(|b| run.rests(b.1)).collect();
                let bare = c.clone();
                let mut best: Option<(usize, Cable)> = None;
                for turn in 0..5 {
                    let mut c = bare.clone();
                    for (n, ((name, _), l)) in q.branches.iter().zip(&places).enumerate() {
                        let Some(p) = l.get(turn).or(l.last()) else { continue };
                        let at = c.stops.len() - 1;
                        c.stops.insert(at, Stop { id: n as u32 + 3, on, at: [p.x, p.y, p.z], name: name.clone(), ..Stop::default() });
                    }
                    doc.insert(k, c.clone());
                    let Some(r) = plan(&mech, &doc, &solids, &ok, &runs, &AtomicBool::new(false)) else { break };
                    let wrong = r.get(&k).map_or(9, |r| r.wrong.iter().map(|w| if w.bad() { 3 } else { 1 }).sum());
                    if best.as_ref().is_none_or(|b| wrong < b.0) { best = Some((wrong, c)); }
                    if wrong == 0 { break; }
                }
                if let Some((_, c)) = best { doc.insert(k, c); }
            }
            move |a: &mut App| {
                drop(hold);
                if a.here != id { return; }
                let first = doc.keys().rev().nth(new - 1).copied();
                if a.asm_edit(|d| { d.cables = doc; Ok(()) }).is_none() { return; }
                if let Some(k) = first { a.asm_pick(Some(On::Cable(k)), false); }
                let say = if lost.is_empty() { say!("{} from the board app", say!("{n} cable|{n} cables", n = new)) } else { say!("{} from the board app. These plugs are not in this assembly: {}", say!("{n} cable|{n} cables", n = new), Said::join(lost.clone(), ", ")) };
                a.tell(&say, None);
            }
        });
    }
}
/// The ends of all cables that sit in plugs of boards, where those plugs are now.
pub fn regrip(a: &mut Asm) {
    let to: Vec<(u32, u32, Option<(Vec3, Vec3)>)> = a.doc.cables.iter().flat_map(|(k, c)| c.stops.iter().filter(|s| s.grip.spot == PLUG && s.grip.on.is_none()).map(move |s| (*k, s))).map(|(k, s)| (k, s.id, a.plug_place(CompId::new(s.on), &s.name))).collect();
    let shows: Vec<u32> = a.pieces.iter().map(|p| p.comp.number()).collect();
    for (k, id, place) in to {
        let Some(s) = a.doc.cables.get_mut(&k).and_then(|c| c.stop_mut(id)) else { continue };
        match place { Some((p, z)) => { if s.p().dist(p) > 1e-6 { s.at = [p.x, p.y, p.z]; } if s.w().is_none_or(|w| w.dist(z) > 1e-6) { s.way = Some([z.x, z.y, z.z]); } }, None if shows.contains(&s.on) => { a.cables.lost.insert(k); } None => {} }
    }
}
