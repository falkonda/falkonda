//! Boards of KiCad and the cases around them. A board is read next to the window, stands in its case with its real parts,
//! and is looked at again every few seconds: when its file has changed, the case waits for a yes before it follows.
use ecad_say::{Said, say};
use crate::app::App;
use crate::kit::*;
use crate::work::Work;
use app_board::{Loose, Read};
use app_case::{Changes, Fit, Set, changes, start};
use app_doc::case::{Board, Case};
use app_doc::circuit::Circuit;
use app_doc::steps::Does;
use app_stage::mesh::{Mesh, corner};
use app_stage::{Cut, EdgeLine, Item, Ring, Surface, filled};
use kern_math::{Point3, Transform, Vec3};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Milliseconds between two looks at the file.
const AGAIN: f64 = 2500.0;

pub type Looks = Vec<(Arc<Mesh>, Surface)>;
/// A board as it stands in a case. Without its models it is made of boxes.
#[derive(Clone)]
pub struct Stand { /** The part it is in, and the step there. */ pub part: u32, pub step: u32, /** The board is a part itself and does not lie in a case. */ circuit: bool, of: (String, String, bool), looks: Arc<Looks>, /** The looks with gaps, in one: see `app_board::Read`. */ loose: Arc<Loose> }

#[derive(Default)]
pub struct Boards {
    /// Every state of a file that was read, by the file and its stamp.
    seen: HashMap<(String, String), Arc<Read>>,
    reading: HashSet<String>,
    /// Why a file cannot be read. Nothing if it is not there.
    lost: HashMap<String, Option<Said>>,
    /// The newest state of each file.
    now: HashMap<String, String>,
    /// States somebody does not want.
    no: HashSet<(String, String)>,
    told: HashSet<(String, String)>,
    next: Option<f64>,
}

/// A newer board that waits for a yes.
pub struct News { pub read: Arc<Read>, pub what: Changes }

fn boxed(b: &Board) -> Looks {
    let put = |color: [f32; 3], all: Vec<[f64; 6]>| {
        let (mut v, mut t) = (vec![], vec![]);
        for q in all { cuboid(q, &mut v, &mut t); }
        (Arc::new(Mesh::new(v, t, 1, vec![])), Surface { color, metal: 0.0, rough: 0.7 })
    };
    let mut l = vec![put([0.10, 0.32, 0.22], vec![[-b.w / 2.0, -b.d / 2.0, -b.t, b.w / 2.0, b.d / 2.0, 0.0]])];
    let parts: Vec<[f64; 6]> = b.things.iter().flat_map(|t| [t.above.map(|q| [q[0], q[1], 0.0, q[2], q[3], q[4]]), t.below.map(|q| [q[0], q[1], -b.t - q[4], q[2], q[3], -b.t])]).flatten().collect();
    if !parts.is_empty() { l.push(put([0.36, 0.38, 0.42], parts)); }
    l
}
fn cuboid(q: [f64; 6], v: &mut Vec<[f32; 7]>, t: &mut Vec<[u32; 3]>) {
    for (n, i, j) in [(0, 1, 2), (1, 2, 0), (2, 0, 1)] { for hi in [false, true] {
        let mut d = [0.0; 3];
        d[n] = if hi { 1.0 } else { -1.0 };
        let from = v.len() as u32;
        for (a, b) in [(0, 0), (3, 0), (3, 3), (0, 3)] { let mut p = [0.0; 3]; (p[n], p[i], p[j]) = (q[n + if hi { 3 } else { 0 }], q[i + a], q[j + b]); v.push(corner(Point3::new(p[0], p[1], p[2]), Vec3::new(d[0], d[1], d[2]), 0)); }
        t.extend(if hi { [[from, from + 1, from + 2], [from, from + 2, from + 3]] } else { [[from, from + 2, from + 1], [from, from + 3, from + 2]] });
    } }
}

impl Work {
    pub fn cases(&self) -> impl Iterator<Item = (u32, &Case)> { self.part.steps.iter().take(self.part.now).filter(|s| !s.off).filter_map(|s| if let Does::Case(c) = &s.does { Some((s.id, c)) } else { None }) }
    pub fn case_of(&self, step: u32) -> Option<&Case> { match &self.part.step(step)?.does { Does::Case(c) => Some(c), _ => None } }
    /// The case of a step, worked out. None while a number of it does not work.
    pub fn fit_of(&self, step: u32) -> Option<(Set, Fit)> { let c = self.case_of(step)?; let s = Set::of(c, &self.vals).ok()?; let f = Fit::of(&c.board, &s); Some((s, f)) }
    /// Whether a body lies on the case, so that it is lifted along with the lid.
    fn is_lid(&self, b: app_doc::Body) -> bool { b.piece > 0 && self.case_of(b.step).is_some() }
    /// How far a body stands from its place while what it belongs to is open: a lid above its case, the pieces of a mould around the part.
    fn away(&self, b: app_doc::Body, open: f64) -> Option<Vec3> { if self.is_lid(b) { Some(Vec3::new(0.0, 0.0, self.high() * open)) } else { self.mould_moves(b, open) } }
    /// Whether anything here can be opened.
    pub fn opens(&self) -> bool { self.shown.iter().any(|s| self.is_lid(s.solid.id)) || self.built.as_ref().is_some_and(|b| !b.moulds.is_empty()) }
    /// How far an open lid stands above its case.
    fn high(&self) -> f64 { let b = self.bounds(); if b.is_empty() { 40.0 } else { (0.35 * b.size().x.max(b.size().y)).max(30.0) } }

    /// The boards inside of their cases, after everything else that stands there, and the lids above.
    /// The boards as they stand in their cases.
    pub fn stands(&self) -> Vec<(Arc<Mesh>, Transform, Surface)> {
        let mut out = vec![];
        for s in &self.boards { if s.circuit { if self.circuit_shows(s.step) { for (m, q) in s.looks.iter() { out.push((m.clone(), Transform::IDENTITY, *q)); } } } else if self.cases().any(|c| c.0 == s.step) && let Some((_, f)) = self.fit_of(s.step) { for (m, q) in s.looks.iter() { out.push((m.clone(), Transform::translation(Vec3::new(f.off[0], f.off[1], f.top)), *q)); } } }
        out
    }
    /// What is drawn for boards that are parts: the part, the step there, and how it looks.
    pub fn circuits_seen(&self) -> Vec<(u32, u32, Arc<Looks>)> { self.boards.iter().filter(|s| s.circuit).map(|s| (s.part, s.step, s.looks.clone())).collect() }
    /// The boards that lie in the cases of this part.
    pub fn cased(&self) -> Vec<(Arc<Looks>, Transform)> { self.boards.iter().filter(|s| !s.circuit && self.cases().any(|c| c.0 == s.step)).filter_map(|s| { let f = self.fit_of(s.step)?.1; Some((s.looks.clone(), Transform::translation(Vec3::new(f.off[0], f.off[1], f.top)))) }).collect() }
    pub fn put_boards(&mut self) {
        // the parts on a board are not bent along with it
        if self.benched { self.drawn.clear(); return; }
        self.put_circuits();
        if self.asm.is_some() { self.put_cables(); return; }
        for i in 0..self.shown.len() { if let Some(to) = self.away(self.shown[i].solid.id, f64::from(self.lift)) && let Some(q) = self.scene.items.get_mut(i) { q.place = Transform::translation(to); q.ghost |= self.lift > 0.0; } }
        if self.pale { return; }
        let mut add = vec![];
        for s in &self.boards {
            if !self.cases().any(|c| c.0 == s.step) { continue; }
            let Some((_, f)) = self.fit_of(s.step) else { continue };
            for (m, q) in s.looks.iter() { add.push(Item { place: Transform::translation(Vec3::new(f.off[0], f.off[1], f.top)), surface: *q, ghost: true, cap: false, ..Item::new(m.clone()) }); }
            if let Some(c) = self.scene.cut { add.extend(s.opened(c, &Transform::translation(Vec3::new(f.off[0], f.off[1], f.top)))); }
            let thick = self.case_of(s.step).map_or(1.6, |c| c.board.t);
            // the part somebody points at in the list
            if let Some(t) = self.point.and_then(|no| self.case_of(s.step)?.board.thing(no)) && let Some(q) = t.above.or(t.below) {
                let (lo, hi) = if t.above.is_some() { (0.0, q[4]) } else { (-q[4] - thick, -thick) };
                let (mut v, mut tri) = (vec![], vec![]);
                cuboid([q[0] - 0.4, q[1] - 0.4, lo, q[2] + 0.4, q[3] + 0.4, hi + 0.4], &mut v, &mut tri);
                add.push(Item { place: Transform::translation(Vec3::new(f.off[0], f.off[1], f.top)), surface: Surface { color: [0.16, 0.45, 0.95], metal: 0.0, rough: 0.6 }, ghost: true, show_edges: false, cap: false, alpha: 0.55, alpha_goal: 0.55, ..Item::new(Arc::new(Mesh::new(v, tri, 1, vec![]))) });
            }
        }
        self.scene.items.extend(add);
    }
    /// Lets the lid go on its way. True while it moves.
    pub fn lift_step(&mut self, ms: f64) -> bool {
        let to = if self.open { 1.0 } else { 0.0 };
        if self.lift == to || self.bed.is_some() { return false; }
        let d = (to - self.lift) * (1.0 - (-ms as f32 / 90.0).exp());
        self.lift = if (to - self.lift).abs() < 0.004 { to } else { self.lift + d };
        for i in 0..self.shown.len() { if let Some(to) = self.away(self.shown[i].solid.id, f64::from(self.lift)) && let Some(q) = self.scene.items.get_mut(i) { q.place = Transform::translation(to); q.ghost = self.lift > 0.0 || self.pale; } }
        true
    }
    /// Where the open lid reaches, for the view.
    pub fn lid_room(&self) -> f64 { if self.open && self.shown.iter().any(|s| self.is_lid(s.solid.id)) { self.high() } else { 0.0 } }
}

/// Boards that are parts themselves: their bodies are there to be picked, joined and measured, what one sees is the real board.
impl Work {
    pub fn sign(&self) -> &'static str { if self.asm.is_some() { "asm" } else if self.part.circuits().next().is_some() { "board" } else { self.part.is_norm().and_then(|n| n.1.family()).map_or("part", crate::norms::sign) } }
    fn circuit_shows(&self, step: u32) -> bool { self.part.circuits().any(|c| c.0 == step) && !self.part.look(app_doc::Body { step, piece: 0 }).hide }
    /// The bodies on the stage: which part and which body of it.
    fn on_stage(&self) -> Vec<(u32, app_doc::Body)> { if self.benched { return self.bench.iter().zip(&self.shown).map(|(b, s)| (b.of, s.solid.id)).collect(); } match &self.asm { Some(a) => a.pieces.iter().map(|p| (p.which.0, p.is().shown.solid.id)).collect(), None => self.shown.iter().map(|s| (self.id, s.solid.id)).collect() } }
    fn put_circuits(&mut self) {
        self.drawn.clear();
        for (i, (part, b)) in self.on_stage().into_iter().enumerate() {
            let s = self.boards.iter().find(|s| s.circuit && s.part == part && s.step == b.step).filter(|_| !self.pale);
            let Some(q) = self.scene.items.get_mut(i) else { return };
            q.veil = s.is_some();
            let (Some(s), true, true) = (s, b.piece == 0, q.visible) else { continue };
            let (at, from) = (q.place, self.scene.items.len());
            let mut add: Vec<Item> = s.looks.iter().map(|(m, q)| Item { place: at, surface: *q, ghost: true, cap: false, ..Item::new(m.clone()) }).collect();
            if let Some(c) = self.scene.cut { add.extend(s.opened(c, &at)); }
            self.scene.items.extend(add);
            self.drawn.push((i, from..self.scene.items.len()));
        }
    }
    /// The boards go where their bodies went, and show when those do.
    pub fn boards_along(&mut self) { for (i, r) in &self.drawn { let Some((at, is)) = self.scene.items.get(*i).map(|i| (i.place, i.visible)) else { continue }; for q in self.scene.items.get_mut(r.clone()).into_iter().flatten() { (q.place, q.visible) = (at, is); } } }
    /// Colours of picked bodies reach the board that stands for them. A part on it that is meant alone shows as its box.
    pub fn paint_circuits(&mut self) {
        if self.benched { return; }
        if self.drawn.is_empty() && !self.boards.iter().any(|s| s.circuit) { return; }
        for (i, (part, b)) in self.on_stage().into_iter().enumerate() {
            let Some(q) = self.scene.items.get_mut(i) else { return };
            let c = q.faces.strongest();
            if let Some((_, r)) = self.drawn.iter().find(|d| d.0 == i) { for q in self.scene.items.get_mut(r.clone()).into_iter().flatten() { q.tint = c; } }
            else if b.piece > 0 && self.boards.iter().any(|s| s.circuit && s.part == part && s.step == b.step) { q.veil = c[3] < if self.asm.is_some() { 0.45 } else { 0.4 }; }
        }
    }
}

impl Stand {
    /// What the cut goes through on the board, each thing in its own colour with a line around it. No hatch: that is for
    /// what gets made here.
    fn opened(&self, cut: Cut, at: &Transform) -> Vec<Item> {
        let back = at.inverse();
        let n = back.direction(cut.n);
        let here = Cut { n, d: cut.d - cut.n.dot(at.point(Vec3::ZERO)) };
        let mut out = vec![];
        // what is stuck into something else lies above it
        let mut put = |rings: &[Ring], surface: Surface, up: f64| {
            let mut v = vec![];
            for (_, t) in filled(rings, here) { v.extend(t.map(|p| corner(p, n, 0))); }
            if v.is_empty() { return; }
            let tri = (0..v.len() as u32 / 3).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]).collect();
            let lines = rings.iter().filter(|r| !r.open).map(|r| EdgeLine { pts: r.around(), sharp: true, faces: [0, 0] }).collect();
            out.push(Item { place: at.then(&Transform::translation(cut.n * up)), surface, ghost: true, cut: false, shadow: false, ..Item::new(Arc::new(Mesh::new(v, tri, 1, lines))) });
        };
        // together the looks with gaps have closed lines. One takes the colour that most of it has, the board that of its core
        let core = self.looks.iter().position(|l| l.1.color == app_board::CORE).map(|i| i as u32);
        let mut of: BTreeMap<u32, Vec<Ring>> = BTreeMap::new();
        for r in self.loose.mesh.slice(here).into_iter().filter(|r| !r.open) {
            let mut far: BTreeMap<u32, f64> = BTreeMap::new();
            for i in 0..r.pieces() { let (a, b) = r.piece(i); *far.entry(r.face[i]).or_default() += a.dist(b); }
            let Some(k) = core.filter(|c| far.contains_key(c)).or_else(|| far.iter().max_by(|a, b| a.1.total_cmp(b.1)).map(|f| *f.0)) else { continue };
            of.entry(k).or_default().push(r);
        }
        for (k, l) in of { if let Some(q) = self.looks.get(k as usize) { put(&l, q.1, if Some(k) == core { 0.0 } else { 0.01 }); } }
        for (i, (m, q)) in self.looks.iter().enumerate() { if !self.loose.of.get(i).is_some_and(|l| *l) { put(&m.slice(here), *q, if q.metal > 0.5 { 0.03 } else { 0.02 }); } }
        out
    }
}

impl App {
    /// Makes a case around the board of a file: in the open part if that is still empty, else in a new one.
    pub fn bring_board(&mut self, p: PathBuf) { self.bring_board_to(p, false); }
    /// The same, but in a project of its own.
    pub fn bring_board_to(&mut self, p: PathBuf, own: bool) {
        let name = p.file_name().map_or(String::new(), |s| s.to_string_lossy().into_owned());
        let hold = self.long(say!("Reading {name}"));
        let keep = self.homes.data.join("models");
        self.worker.later(move |_| {
            let r = app_board::read(&p, Some(&keep));
            move |a: &mut App| match r {
                Ok(r) => {
                    drop(hold);
                    let (board, r) = (r.board.clone(), Arc::new(r));
                    if own { a.take_project(app_doc::file::Project::new(&ecad_say::plain!("{} case", board.name)), None); }
                    a.keep_board(&r);
                    if a.tool().is_some() { a.leave_tool(true); }
                    if a.work().is_none_or(|w| !w.part.steps.is_empty() || w.asm.is_some()) { a.new_part(); }
                    if let Some(w) = a.work_mut() { w.part.name = ecad_say::plain!("{} case", board.name); w.part.material = "petg".into(); w.planes.clear(); w.own_view = true; w.open = true; w.lift = 1.0; }
                    a.open_step("case", Does::Case(start(board)), None);
                }
                Err(e) => a.tell(&say!("{name} cannot be read: {e}"), None),
            }
        });
    }
    fn keep_board(&mut self, r: &Arc<Read>) {
        let b = &r.board;
        self.boards.lost.remove(&b.file);
        self.boards.now.insert(b.file.clone(), b.stamp.clone());
        self.boards.seen.insert((b.file.clone(), b.stamp.clone()), r.clone());
    }
    /// The open part that has a case around this board.
    pub fn case_around(&self, p: &Path) -> Option<u32> { let p = p.to_string_lossy(); self.works.iter().find(|w| w.cases().any(|(_, c)| c.board.file == p)).map(|w| w.id) }
    /// Shows the case of a board, or makes one in a project of its own.
    pub fn go_case(&mut self, p: &Path) { match self.case_around(p) { Some(id) => self.go(Some(id)), None => self.bring_board_to(p.to_path_buf(), true) } }
    /// Hands what the case wants to the board, in its tab. The case follows once the board is saved.
    pub fn fit_board(&mut self, step: u32) {
        let Some(c) = self.work().and_then(|w| w.case_of(step)) else { return };
        let file = PathBuf::from(&c.board.file);
        let Some((set, fit)) = self.work().and_then(|w| w.fit_of(step)) else { return };
        let Ok(o) = app_case::order(&c.board, &set, &fit) else { return };
        if o.none() { return; }
        if !file.is_file() { let n = file.file_name().map_or(String::new(), |s| s.to_string_lossy().into_owned()); self.tell(&say!("{n} is not in its place any more"), None); return; }
        self.show_part(None);
        if self.tool().is_some() { self.leave_tool(true); }
        self.open_guest(Some(&file), false);
        self.guest_fits(&o);
    }
    /// Another file for a case that is there, or the same one at its new place.
    pub fn swap_board(&mut self, step: u32) {
        self.ask_board(move |a, p| {
            let keep = a.homes.data.join("models");
            let hold = a.long(say!("Reading {}", p.file_name().map_or(String::new(), |s| s.to_string_lossy().into_owned())));
            a.worker.later(move |_| { let r = app_board::read(&p, Some(&keep)); move |a: &mut App| match (r, drop(hold)).0 { Ok(r) => { let r = Arc::new(r); a.keep_board(&r); a.take_board(step, &r); } Err(e) => a.tell(&say!("This board cannot be read: {e}"), None) } });
        });
    }

    /// Looks whether the files of the boards have changed, and puts the boards into their cases.
    /// All boards that show: the part and the step they are in, and whether the board is a part itself.
    fn boards_here(&self) -> Vec<(u32, u32, bool, Arc<Board>)> {
        let Some(w) = self.work() else { return vec![] };
        let mut l: Vec<(u32, u32, bool, Arc<Board>)> = w.cases().map(|c| (w.id, c.0, false, c.1.board.clone())).collect();
        let of: Vec<u32> = match &w.asm { Some(a) => a.pieces.iter().map(|p| p.which.0).collect::<std::collections::BTreeSet<_>>().into_iter().collect(), None => vec![w.id] };
        for w in self.works.iter().filter(|w| of.contains(&w.id)) { l.extend(w.part.circuits().map(|c| (w.id, c.0, true, c.1.board.clone()))); }
        l
    }
    pub fn boards_tick(&mut self) {
        if self.work().is_none() { self.boards.next = None; return; }
        let all = self.boards_here();
        if all.is_empty() { self.boards.next = None; if self.work().is_some_and(|w| !w.boards.is_empty()) && let Some(w) = self.work_mut() { w.boards.clear(); } return; }
        // what stands there now, and what should
        // a board that is a part has its boxes anyway, so it waits for its real looks
        let want: Vec<(usize, (String, String, bool))> = all.iter().enumerate().map(|(i, (_, id, own, b))| { let k = (b.file.clone(), if *own { b.stamp.clone() } else { self.stamp_shown(*id, b) }); let real = self.boards.seen.contains_key(&k); (i, (k.0, k.1, real)) }).filter(|(i, k)| k.2 || !all[*i].2).collect();
        let t = self.t;
        if self.work().is_some_and(|w| w.boards.len() != want.len() || w.boards.iter().zip(&want).any(|(s, q)| { let a = &all[q.0]; (s.part, s.step, s.circuit) != (a.0, a.1, a.2) || s.of != q.1 })) {
            let news: Vec<Stand> = want.into_iter().map(|(i, of)| { let (part, step, circuit, b) = &all[i]; let (looks, loose) = self.boards.seen.get(&(of.0.clone(), of.1.clone())).map_or_else(|| (Arc::new(boxed(b)), Arc::default()), |r| (Arc::new(r.looks.clone()), r.loose.clone())); Stand { part: *part, step: *step, circuit: *circuit, of, looks, loose } }).collect();
            if let Some(w) = self.work_mut() { w.boards = news; w.dress(t); w.paint(t, true); }
            self.dirty = true;
        }
        if self.boards.next.is_some_and(|n| n > self.clock) { return; }
        self.boards.next = Some(self.clock + AGAIN);
        let beside = self.file.path.as_ref().and_then(|p| p.parent()).map(Path::to_path_buf);
        for (_, _, _, b) in all {
            let (file, was) = (b.file.clone(), self.boards.now.get(&b.file).cloned());
            if !self.boards.reading.insert(file.clone()) { continue; }
            let (beside, keep) = (beside.clone(), self.homes.data.join("models"));
            self.worker.quiet(move || {
                let p = found(&file, beside.as_deref());
                let now = p.as_deref().and_then(app_board::stamp);
                let read = match (&p, &now) { (Some(p), Some(n)) if was.as_ref() != Some(n) => Some(app_board::read(p, Some(&keep)).map(|mut r| { r.board.file.clone_from(&file); Arc::new(r) })), _ => None };
                move |a: &mut App| {
                    a.boards.reading.remove(&file);
                    match (now, read) {
                        (None, _) => { if a.boards.lost.insert(file, None).is_none() { a.dirty = true; } }
                        (Some(_), Some(Ok(r))) => { a.keep_board(&r); a.circuits_follow(&r); a.tell_news(); a.dirty = true; }
                        (Some(n), Some(Err(e))) => { a.boards.now.insert(file.clone(), n); a.boards.lost.insert(file, Some(e)); a.dirty = true; }
                        (Some(_), None) => { if a.boards.lost.get(&file).is_some_and(Option::is_none) { a.boards.lost.remove(&file); a.dirty = true; } }
                    }
                }
            });
        }
    }
    /// The state of the board that is drawn: the newest one, if nothing about it matters to the case.
    fn stamp_shown(&self, step: u32, b: &Board) -> String {
        let Some(now) = self.boards.now.get(&b.file).filter(|n| **n != b.stamp) else { return b.stamp.clone() };
        let k = (b.file.clone(), now.clone());
        if self.boards.no.contains(&k) || !self.boards.seen.contains_key(&k) || self.news_of(step).is_some() { b.stamp.clone() } else { k.1 }
    }
    pub fn reads_boards(&self) -> bool { !self.boards.reading.is_empty() }
    pub fn boards_wake(&self) -> Option<f64> { self.boards.next }
    fn tell_news(&mut self) {
        let Some((id, k)) = self.work().and_then(|w| w.cases().find_map(|(id, c)| self.news_of(id).map(|n| (id, (c.board.file.clone(), n.read.board.stamp.clone()))))) else { return };
        // the board did what this case asked for: nothing is left to decide
        if self.has_followed(id) && let Some(n) = self.news_of(id) { self.take_board(id, &n.read); return; }
        if self.boards.told.insert(k) && self.tool_step().is_none_or(|s| s.id != id) { self.tell_until(say!("The board file changed"), (say!("Show what"), act(move |a| a.edit_step(id))), move |a| a.tool_step().is_some_and(|s| s.id == id) || a.news_of(id).is_none()); }
    }

    /// Whether the newest board fits a case that the one before did not fit.
    fn has_followed(&self, step: u32) -> bool {
        let (Some(w), Some(n)) = (self.work(), self.news_of(step)) else { return false };
        let Some(c) = w.case_of(step).filter(|c| c.leads()) else { return false };
        let Ok(set) = Set::of(c, &w.vals) else { return false };
        let mut new = n.read.board.clone();
        app_case::keep_numbers(&mut new, &c.board);
        let fits = |b: &Board| app_case::order(b, &set, &Fit::of(b, &set)).is_ok_and(|o| o.none());
        !fits(&c.board) && fits(&new)
    }

    /// A newer state of the board of a case, with all that is different.
    pub fn news_of(&self, step: u32) -> Option<News> {
        let w = self.work()?;
        let c = w.case_of(step)?;
        let now = self.boards.now.get(&c.board.file)?;
        if *now == c.board.stamp || self.boards.no.contains(&(c.board.file.clone(), now.clone())) { return None; }
        let read = self.boards.seen.get(&(c.board.file.clone(), now.clone()))?.clone();
        let mut b = read.board.clone();
        app_case::keep_numbers(&mut b, &c.board);
        let what = changes(&c.board, &b, &Set::of(c, &w.vals).ok()?);
        (!what.none()).then_some(News { read, what })
    }
    pub fn board_lost(&self, file: &str) -> Option<Option<Said>> { self.boards.lost.get(file).cloned() }
    /// Why the board of a case shows as boxes, if its file cannot be read. The inner one is missing if the file is gone.
    pub fn lost_board(&self, step: u32) -> Option<Option<Said>> { let c = self.work()?.case_of(step)?; self.boards.lost.get(&c.board.file).cloned() }
    pub fn board_notes(&self, step: u32) -> Vec<Said> { self.work().and_then(|w| w.case_of(step)).and_then(|c| self.boards.seen.get(&(c.board.file.clone(), c.board.stamp.clone()))).map_or_else(Vec::new, |r| r.notes.clone()) }

    /// The case follows the newer board. What was set by hand stays, as far as its part is still there.
    pub fn take_board(&mut self, step: u32, r: &Arc<Read>) {
        let mut b = r.board.clone();
        let Some(old) = self.work().and_then(|w| w.case_of(step)).map(|c| c.board.clone()) else { return };
        app_case::keep_numbers(&mut b, &old);
        let k = (r.board.file.clone(), r.board.stamp.clone());
        self.boards.seen.insert(k, r.clone());
        let does = move |p: &mut app_doc::Part| { if let Some(Does::Case(c)) = p.step_mut(step).map(|s| &mut s.does) { c.board = Arc::new(b); c.tidy(); Ok(()) } else { Err(say!("This case is not there any more")) } };
        let done = if self.work().is_some_and(|w| w.holds()) { self.change(false, does) } else { self.edit(does) };
        match done { Ok(()) => self.tell_done(say!("The case follows the new board")), Err(e) => self.tell(&e, None) }
    }
    pub fn not_now(&mut self, step: u32) {
        let Some(k) = self.work().and_then(|w| w.case_of(step)).and_then(|c| Some((c.board.file.clone(), self.boards.now.get(&c.board.file)?.clone()))) else { return };
        self.boards.no.insert(k);
        self.dirty = true;
    }
    fn newest(&self, step: u32) -> Option<(String, String)> { let c = self.work()?.case_of(step)?; Some((c.board.file.clone(), self.boards.now.get(&c.board.file).filter(|n| **n != c.board.stamp)?.clone())) }
    /// Whether somebody said "Not now" to the newest state.
    pub fn set_aside(&self, step: u32) -> bool { self.newest(step).is_some_and(|k| self.boards.no.contains(&k)) }
    pub fn now_yes(&mut self, step: u32) { if let Some(k) = self.newest(step) { self.boards.no.remove(&k); self.dirty = true; } }
    /// Whether the real parts of the board are at hand.
    pub fn has_looks(&self, step: u32) -> bool { self.work().and_then(|w| w.case_of(step)).is_some_and(|c| self.boards.seen.contains_key(&(c.board.file.clone(), c.board.stamp.clone()))) }
    pub fn open_lid(&mut self) {
        let t = self.t;
        if let Some(w) = self.work_mut() { w.open = !w.open; if w.own_view { w.fit(false); } w.dress(t); w.paint(t, true); }
        self.dirty = true;
    }
    /// Down at once, because an open lid cannot be cut together with the case.
    pub fn shut_lid(&mut self) { let t = self.t; if let Some(w) = self.work_mut() && w.lift > 0.0 { (w.open, w.lift) = (false, 0.0); w.dress(t); w.paint(t, true); } }
    /// Shows where a part of the board is, or no longer.
    pub fn show_part(&mut self, no: Option<u32>) {
        let t = self.t;
        if let Some(w) = self.work_mut() && w.point != no { w.point = no; w.dress(t); w.paint(t, true); }
    }
}

/// The file of a board: where it was, or beside the project, so that a folder can move to another computer.
fn found(file: &str, beside: Option<&Path>) -> Option<PathBuf> {
    let p = PathBuf::from(file);
    if p.is_file() { return Some(p); }
    // a file from another system has other slashes
    let name = file.rsplit(['/', '\\']).next()?;
    let q = beside?.join(name);
    q.is_file().then_some(q)
}

/// Boards that are parts themselves.
impl App {
    /// Reads a board and makes a part of it. In an assembly it is put in at once.
    pub fn bring_circuit(&mut self, p: PathBuf) {
        let name = p.file_name().map_or(String::new(), |s| s.to_string_lossy().into_owned());
        let hold = self.long(say!("Reading {name}"));
        let keep = self.homes.data.join("models");
        self.worker.later(move |_| {
            let r = app_board::read(&p, Some(&keep));
            move |a: &mut App| match r {
                Ok(r) => {
                    drop(hold);
                    let r = Arc::new(r);
                    a.keep_board(&r);
                    a.put_circuit(&r);
                }
                Err(e) => a.tell(&say!("{name} cannot be read: {e}"), None),
            }
        });
    }
    fn put_circuit(&mut self, r: &Arc<Read>) {
        let into = self.asm().and(self.here);
        // one that is in the project already is not made twice
        let there = self.works.iter().find(|w| w.part.circuits().any(|c| c.1.board.file == r.board.file)).map(|w| w.id);
        if there.is_none() {
            if self.tool().is_some() { self.leave_tool(true); }
            if self.work().is_none_or(|w| !w.part.steps.is_empty() || w.asm.is_some()) { self.new_part(); }
            let q = r.circuit();
            if self.edit(|p| { p.name.clone_from(&q.board.name); p.material = app_doc::circuit::PLATE.into(); p.add(Does::Circuit(q)); Ok(()) }).is_ok() && let Some(w) = self.work_mut() { w.planes.clear(); w.own_view = true; }
        } else if into.is_none() { self.go(there); }
        let Some(id) = there.or(self.here) else { return };
        if let Some(h) = into { self.go(Some(h)); self.insert(id); self.into_case(&r.board.file); }
        if let Some(n) = r.notes.first() { self.tell(n, None); }
    }
    /// The picture that stands for a part of the project.
    pub fn sign_of(&self, id: u32) -> &'static str { self.works.iter().find(|w| w.id == id).map_or("part", Work::sign) }
    /// The boards of the cases in this project that are no part yet.
    pub fn case_boards(&self) -> Vec<(String, PathBuf)> {
        let mut l: Vec<(String, PathBuf)> = self.works.iter().flat_map(|w| w.cases().map(|c| (c.1.board.name.clone(), PathBuf::from(&c.1.board.file)))).filter(|b| !self.works.iter().any(|w| w.part.circuits().any(|c| Path::new(&c.1.board.file) == b.1))).collect();
        l.sort();
        l.dedup();
        l
    }
    /// A board whose case stands in the same assembly goes where the case was made to hold it. It is the component that is picked.
    fn into_case(&mut self, file: &str) {
        let Some(a) = self.asm() else { return };
        let Some(c) = a.comp() else { return };
        let mech = &a.doc.mech;
        let found = mech.components().iter().filter(|q| q.id != c).find_map(|q| {
            let app_doc::assembly::Of::Part(p) = *a.doc.of(q.id) else { return None };
            let w = self.works.iter().find(|w| w.id == p)?;
            let step = w.cases().find(|k| k.1.board.file == file)?.0;
            Some((q.id, w.fit_of(step)?.1))
        });
        let Some((case, f)) = found else { return };
        let at = Transform::translation(Vec3::new(f.off[0], f.off[1], f.top)).then(&mech.world(case).transform());
        let Some(at) = app_doc::app_joint::Place::from_transform(&at) else { return };
        let ground = mech.component(case).is_some_and(|q| q.ground);
        if let Some(a) = self.asm_mut() { a.fresh.retain(|q| *q != c); }
        if self.asm_edit(|d| { d.mech.set_world(c, at).and_then(|()| d.mech.set_ground(c, ground)).map_err(|e| e.why) }).is_some() { self.tell(say!("The board sits in its case, as the case was made for it"), None); }
    }
    /// Boards that are parts take what is new in their file by themselves: nothing was set by hand on them.
    fn circuits_follow(&mut self, r: &Arc<Read>) {
        let old: Vec<(u32, u32, Arc<Board>)> = self.works.iter().flat_map(|w| w.part.circuits().filter(|c| c.1.board.file == r.board.file && c.1.board.stamp != r.board.stamp).map(|c| (w.id, c.0, c.1.board.clone()))).collect();
        let clock = self.clock;
        for (id, step, was) in old {
            let mut q = r.circuit();
            let mut b = (*q.board).clone();
            app_case::keep_numbers(&mut b, &was);
            let told = Circuit { board: Arc::new(Board { stamp: was.stamp.clone(), ..b.clone() }), rims: vec![] };
            q.board = Arc::new(b);
            let Some(w) = self.works.iter_mut().find(|w| w.id == id) else { continue };
            // the file was only written again, or it moved
            let same = *told.board == *was && w.part.step(step).is_some_and(|s| matches!(&s.does, Does::Circuit(c) if c.rims == q.rims));
            let new = |p: &mut app_doc::Part| { if let Some(s) = p.step_mut(step) { s.does = Does::Circuit(q); } };
            if same { new(&mut w.part); continue; }
            let open = w.past.is_open();
            w.past.begin(&w.mark());
            new(&mut w.part);
            w.changed();
            if !open { let now = w.mark(); w.past.end(&now); }
            self.file.touch(clock);
            if self.here == Some(id) { self.ask(false); }
            self.tell(&say!("{} was changed, and so it is here", was.name), None);
        }
        self.dirty = true;
    }
}
