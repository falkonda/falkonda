//! The project that is open: where it lies, and when it is written. Nobody has to think of saving: a change is
//! on the disk a second later, and the state from before a session is kept as a version.
use app_ui::tongue::shown;
use ecad_say::{Said, say};
use crate::app::{App, Ask, Sheet};
use crate::kit::*;
use crate::set::Homes;
use app_doc::file::{Item, Project, What, replace};
use app_doc::stepfile::Said as Told;
use app_doc::steps::{Does, File};
use app_doc::Part;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

/// How the files of this program end.
/// What a photo may be, for the light on the page for pictures.
pub const PHOTOS: [&str; 5] = ["jpg", "jpeg", "png", "hdr", "exr"];
pub const END: &str = "cad";
/// Milliseconds from the last change until it is written.
const REST: f64 = 1200.0;
/// The same for something that takes long to write: so many times as long as that took, but not longer than this.
const LONG: (f64, f64) = (4.0, 20_000.0);
static PROJECT: Mutex<()> = Mutex::new(());
static SETTINGS: Mutex<()> = Mutex::new(());
/// How many versions of one file are kept.
const VERSIONS: usize = 30;

/// What a file says its solids are made of, while the project still counts them as what every new part is made of.
pub struct Unused { work: u32, step: u32, said: Vec<Told> }
fn is_step(name: &str) -> bool { Path::new(name).extension().is_some_and(|e| ["step", "stp", "p21"].iter().any(|s| e.eq_ignore_ascii_case(s))) }
/// What a large file says of its faces, until it is known whether the kernel found as many.
pub struct Hues { work: u32, step: u32, data: Arc<String>, said: Vec<Told> }
fn fits(said: &[Told], have: &[usize]) -> bool { said.iter().map(|s| s.count).eq(have.iter().copied()) }

#[derive(Default)]
pub struct Kept {
    /// The newest number a part got.
    pub last: u32,
    pub name: String,
    pub path: Option<PathBuf>,
    /// When to write next.
    pub at: Option<f64>,
    pub busy: bool,
    /// How long it took to write it, in milliseconds.
    took: f64,
    pub failed: Option<Said>,
    /// The state from before this session has been put aside.
    copied: bool,
    /// These are only the shapes of a file of another program. Its steps are still worked out, see `foreign.rs`.
    pub glance: Option<u64>,
}
impl Kept {
    pub fn touch(&mut self, clock: f64) { self.at = Some(clock + (self.took * LONG.0).clamp(REST, LONG.1)); }
    /// Whether nobody has changed or saved it since it was opened.
    pub fn fresh(&self) -> bool { self.at.is_none() && self.path.is_none() && !self.busy }
    pub fn due(&self, now: f64) -> bool { !self.busy && self.at.is_some_and(|t| t <= now) }
}

/// Something that can be opened again.
#[derive(Clone, Debug, PartialEq)]
pub struct Old { pub path: PathBuf, pub name: String, /** Seconds since 1970. */ pub when: u64, /** Another program draws it, see `guest.rs`. */ pub guest: bool }

fn seconds(t: SystemTime) -> u64 { t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) }
fn stem(p: &Path) -> String { p.file_stem().map_or_else(|| "Project".into(), |s| s.to_string_lossy().into_owned()) }
/// Letters that every system allows in a file name.
pub fn safe(s: impl Into<Said>) -> String { let s: Said = s.into(); let t: String = s.english().trim().chars().map(|c| if "/\\:*?\"<>|".contains(c) || c.is_control() { '-' } else { c }).collect(); let t = t.trim_matches('.').trim(); if t.is_empty() { "Project".into() } else { t.into() } }

/// The projects in the folder of the program and those that were opened from elsewhere, the newest first.
pub fn old_files(recent: &[String], projects: &Path) -> Vec<Old> {
    let one = |p: PathBuf, m: std::fs::Metadata| Old { name: stem(&p), when: m.modified().map_or(0, seconds), path: p, guest: false };
    // what the folder itself knows about its files costs nothing more on Windows
    let mut v: Vec<Old> = std::fs::read_dir(projects).into_iter().flatten().flatten().filter(|e| e.path().extension().is_some_and(|x| x == END)).filter_map(|e| Some(one(e.path(), e.metadata().ok()?))).collect();
    let known: std::collections::HashSet<PathBuf> = v.iter().map(|o| o.path.clone()).collect();
    v.extend(recent.iter().map(PathBuf::from).filter(|p| !known.contains(p)).filter_map(|p| { let m = std::fs::metadata(&p).ok()?; Some(one(p, m)) }));
    v.sort_by_key(|o| std::cmp::Reverse(o.when));
    v
}

/// How long ago something was, in words.
pub fn ago(when: u64) -> Said {
    let s = seconds(SystemTime::now()).saturating_sub(when);
    match s { 0..60 => say!("just now"), 60..3600 => say!("{} min ago", s / 60), 3600..86400 => say!("{n} hour ago|{n} hours ago", n = s / 3600), 86400..172800 => say!("yesterday"), _ => say!("{} days ago", s / 86400) }
}

/// A short name for a place on the disk.
fn mark(p: &Path) -> String { let mut h = 0xcbf2_9ce4_8422_2325u64; for b in p.to_string_lossy().bytes() { h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3); } format!("{h:016x}") }

impl Homes {
    pub fn projects(&self) -> PathBuf { self.data.join("projects") }
    /// Versions of a file lie in a folder named after where it is.
    pub fn versions(&self, p: &Path) -> PathBuf { self.data.join("versions").join(mark(p)) }
    /// The small picture of a project for the light or the dark look.
    pub fn picture(&self, p: &Path, dark: bool) -> PathBuf { self.data.join("pictures").join(format!("{}-{}.png", mark(p), if dark { "d" } else { "l" })) }
    /// Where deleted projects wait.
    pub fn gone(&self) -> PathBuf { self.data.join("deleted") }
}

impl App {
    /// All parts as they are now, without what a tool that is still open has done.
    pub fn project(&self) -> Project {
        let items = self.works.iter().filter(|w| !self.spare(w)).map(|w| Item { id: w.id, what: match &w.asm { Some(a) => { let mut d = a.kept(); d.name.clone_from(&w.part.name); d.pic.clone_from(&w.part.pic); d.trial.clone_from(&w.part.trial); What::Assembly(d) } None => What::Part(if w.holds() { w.past.before().map_or_else(|| w.part.clone(), |s| s.part.clone()) } else { w.part.clone() }) } }).collect();
        Project { name: self.file.name.clone(), items, last: self.file.last }
    }

    /// What was only just opened is written once it is there. Until then nothing can be lost, and a large file would be written twice.
    pub fn save_waits(&self) -> bool { self.file.busy || self.file.path.is_none() && self.worker.building() }
    /// Writes next to the window. A new project gets its place in the program's own folder first.
    pub fn save_soon(&mut self) {
        self.file.at = None;
        if self.only_looks { return; }
        let p = self.project();
        let path = match &self.file.path { Some(p) => p.clone(), None => {
            let dir = self.homes.projects();
            let name = safe(if self.file.name.is_empty() { self.works.first().map_or(Said::same("Project"), |w| Said::from(&w.part.name)) } else { Said::from(&self.file.name) });
            let free = (1..).map(|i| dir.join(if i == 1 { format!("{name}.{END}") } else { format!("{name} {i}.{END}") })).find(|p| !p.exists()).unwrap_or_else(|| dir.join(format!("{name}.{END}")));
            self.file.name = stem(&free);
            self.file.path = Some(free.clone());
            self.remember(&free);
            free
        } };
        let old = (!std::mem::replace(&mut self.file.copied, true)).then(|| self.homes.versions(&path));
        self.file.busy = true;
        self.worker.save(move || {
            let r = write(&path, &p, old);
            move |a: &mut App| { a.file.busy = false; if let Ok(ms) = r && a.file.path.as_ref() == Some(&path) { a.file.took = ms; } let was = std::mem::replace(&mut a.file.failed, r.err()); if let Some(e) = a.file.failed.clone() && was.is_none() { a.tell(&say!("It could not be saved: {e}"), Some((say!("Save as"), act(|a| a.save_as())))); a.file.touch(a.clock + 8000.0); } if a.here.is_none() { a.look_at_shelf(); } }
        });
    }
    /// A tool whose card is still open has made something that can stay. Whoever saves or closes the window means what they see.
    fn tool_kept(&self) -> bool { self.work().is_some_and(|w| w.holds()) && self.tool_ready() }
    /// Ctrl S: at once.
    pub fn save_now(&mut self) { if self.works.is_empty() { return; } if self.tool_kept() { self.leave_tool(true); } self.save_soon(); if let Some(p) = &self.file.path { let s = say!("Saved in {}", short(p)); self.tell(&s, Some((say!("Save as"), act(|a| a.save_as())))); } }
    /// Waits until everything is on the disk, before the window closes.
    pub fn save_all(&mut self) {
        if self.work().is_some_and(|w| w.holds()) { let kept = self.tool_kept(); self.leave_tool(kept); }
        if self.file.at.is_some() && !self.works.is_empty() { self.save_soon(); }
        // a large project on a slow disk takes its time, and half of it is worth nothing
        let from = std::time::Instant::now();
        while self.worker.saving() && from.elapsed().as_secs() < 600 { if let Some(o) = self.worker.wait(20) { self.got(o); } }
        self.drain();
        self.set.keep(&self.homes).ok();
    }
    fn remember(&mut self, p: &Path) { if self.only_looks { return; } self.set.opened(&p.to_string_lossy()); self.keep_settings(); }
    /// Writes the settings down, beside the window: a disk that is busy with something large can take seconds even for these. Whatever
    /// hangs on them is made anew where they are changed.
    pub fn keep_settings(&mut self) {
        let (set, homes, newest) = (self.set.clone(), self.homes.clone(), self.kept.clone());
        let no = newest.fetch_add(1, Ordering::SeqCst) + 1;
        self.worker.save(move || {
            let _one = SETTINGS.lock();
            // what was changed since then is written by the one after this
            let r = if newest.load(Ordering::SeqCst) == no { set.keep(&homes) } else { Ok(()) };
            move |a: &mut App| if let Err(e) = r { a.tell(&say!("The settings could not be saved: {e}"), None); }
        });
    }

    pub fn save_to(&mut self, p: PathBuf) {
        let p = if p.extension().is_some() { p } else { p.with_extension(END) };
        self.file.name = stem(&p);
        self.remember(&p);
        (self.file.path, self.file.copied) = (Some(p), true);
        self.save_now();
    }

    // ---- opening ----
    pub fn open_path(&mut self, p: PathBuf) {
        if self.asks_for(&p) { return; }
        let end = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        match end.as_str() {
            "step" | "stp" | "p21" => self.bring(p),
            e if app_bring::Kind::of(e).is_some() => self.bring_drawing(p),
            e if app_mesh::Kind::of(e).is_some() => self.bring_mesh(p),
            e if crate::robots::ENDS.contains(&e) => self.bring_robot(p),
            // a board dropped on a part gets its case there; anywhere else it opens as what it is
            _ if self.here.is_none() && self.guests.takes(&p) => self.open_guest(Some(&p), false),
            app_board::END if self.asm().is_some() => self.bring_circuit(p),
            app_board::END => self.bring_board(p),
            e if crate::foreign::comes(e) => self.bring_foreign(p),
            // on the page for pictures a photo is light, everywhere else something to draw over
            e if crate::base::ENDS.contains(&e) && self.page().is_none() => self.bring_image(p, None),
            e if PHOTOS.contains(&e) => self.pic_photo(p),
            "mp4" | "mov" | "m4v" => self.clip_add(p, None),
            "mp3" | "wav" | "m4a" | "aac" => self.pic_music(p),
            _ if self.file.path.as_deref() == Some(&p) => { let first = self.works.first().map(|w| w.id); self.go(self.tabs.first().copied().or(first)); }
            _ => {
                let shown = short(&p);
                let hold = self.long(say!("Opening {shown}"));
                self.worker.later(move |_| {
                    let r = std::fs::read_to_string(&p).map_err(|e| Said::name(e.to_string())).and_then(|t| Project::read(&t));
                    move |a: &mut App| match (r, drop(hold)).0 { Ok(q) => a.take_project(q, Some(p)), Err(e) => { a.set.recent.retain(|r| *r != p.to_string_lossy()); a.tell(&say!("{shown} cannot be opened: {e}"), None); } }
                });
            }
        }
    }
    /// Shows a project instead of the one that is open, which is written first.
    pub fn take_project(&mut self, q: Project, path: Option<PathBuf>) {
        if self.file.at.is_some() && !self.works.is_empty() { self.save_soon(); }
        self.go(None);
        self.works.clear();
        self.tabs.clear();
        // the numbers of its parts begin anew, so no shape of the project before may stay
        self.shapes = Default::default();
        self.hues.clear();
        self.unused.clear();
        let name = path.as_ref().map_or_else(|| q.name.clone(), |p| stem(p));
        // a file that was renamed takes its only part along, when both had the same name
        let along = q.items.len() == 1 && q.name != name;
        self.file = Kept { last: q.last, name: name.clone(), path: path.clone(), ..Kept::default() };
        for i in q.items { let (mut p, asm) = match i.what { What::Part(p) => (p, None), What::Assembly(d) => (Part { pic: d.pic.clone(), trial: d.trial.clone(), ..Part::new(&d.name) }, Some(d)) }; if along && p.name == q.name { p.name.clone_from(&name); } let mut w = crate::work::Work::new(i.id, p); if let Some(d) = asm { w.asm = Some(Box::new(crate::asm::Asm::opened(d))); w.planes.clear(); } w.dress(self.t); self.works.push(w); }
        if let Some(p) = path { self.remember(&p); }
        // screws that an assembly brought along stay out of the lists, as before
        let used: Vec<u32> = self.works.iter().filter_map(|w| w.asm.as_ref()).flat_map(|a| a.doc.uses()).collect();
        for w in &mut self.works { w.spare = w.asm.is_none() && used.contains(&w.id) && w.part.is_norm().is_some() && w.part.own_norm_name().as_deref() == Some(&w.part.name); }
        // what is put together shows the whole, so the largest assembly that stands in no other one opens first
        let held = |id: u32| self.works.iter().filter_map(|w| w.asm.as_ref()).any(|a| a.doc.comps.values().any(|c| c.of == app_doc::assembly::Of::Assembly(id)));
        let whole = self.works.iter().filter(|w| w.asm.as_ref().is_some_and(|a| !a.doc.comps.is_empty()) && !held(w.id)).max_by_key(|w| w.asm.as_ref().map_or(0, |a| a.doc.comps.len())).map(|w| w.id);
        let first = whole.or(self.works.first().map(|w| w.id));
        if first.is_some() { self.go(first); }
        // files that were opened before the program asked them for names, colours and materials
        let ask: Vec<(u32, u32, Arc<String>)> = self.works.iter().flat_map(|w| w.part.steps.iter().filter_map(|s| match &s.does { Does::File(f) if !f.seen && is_step(&f.name) => Some((w.id, s.id, f.data.clone())), _ => None })).collect();
        for (work, step, data) in ask { self.name_later(work, step, data, true); }
        self.dirty = true;
    }
    /// A STEP file becomes a step: of the open part if that is still empty, else of a new one.
    pub fn bring(&mut self, p: PathBuf) {
        let name = p.file_name().map_or(String::new(), |s| s.to_string_lossy().into_owned());
        let hold = self.long(say!("Reading {name}"));
        self.worker.later(move |engine| {
            let r = std::fs::read(&p).map_err(|e| e.to_string()).map(|b| Arc::new(String::from_utf8(b).unwrap_or_else(|e| e.into_bytes().iter().map(|c| *c as char).collect())));
            // what the parts of a large file are called and their colours are looked for while it is already being read
            let large = r.as_ref().is_ok_and(|t| t.len() > 8 << 20);
            let mut said = r.as_ref().ok().filter(|_| !large).map_or(vec![], |t| app_doc::stepfile::solids(t));
            // colours of faces only stay if the kernel has as many faces as the file, or they would land on wrong ones
            if let Ok(t) = &r && said.iter().any(|s| !s.faces.is_empty()) {
                let mut q = Part::default();
                let step = q.add(Does::File(File { name: String::new(), data: t.clone(), seen: true }));
                engine.build(&q, &app_engine::Order::default());
                if !engine.faces_in(step, t).is_some_and(|have| fits(&said, &have)) { for s in &mut said { s.faces.clear(); } }
            }
            // sizes and tolerances wait in the file until there is a drawing
            let sizes = r.as_ref().map_or(0, |t| app_doc::pmi::read(t).told.len());
            move |a: &mut App| match r {
                Ok(t) => {
                    drop(hold);
                    if let Some((id, step)) = a.lay_file(&name, t.clone(), &said) && large { a.name_later(id, step, t, false); }
                    if sizes > 0 && a.asm().is_none() { a.tell(&say!("{name} says {n} size or tolerance. It goes onto its drawing|{name} says {n} sizes and tolerances. They go onto its drawing", n = sizes), Some((say!("Open the drawing"), act(|a| a.open_paper())))); }
                }
                Err(e) => a.tell(&say!("{name} cannot be read: {e}"), None),
            }
        });
    }

    /// Solids from a file as a step of the open part, or of a new one if there is something in it already. Gives back the part and the step.
    pub(crate) fn lay_file(&mut self, name: &str, data: Arc<String>, said: &[Told]) -> Option<(u32, u32)> {
        // opened in an assembly it becomes a part of the project that stands in it
        let into = self.asm().and(self.here);
        let does = Does::File(File { name: name.into(), data, seen: false });
        if self.work().is_none_or(|w| !w.part.steps.is_empty() || w.asm.is_some()) { self.new_part(); let n = stem(Path::new(name)); if let Some(w) = self.work_mut() { w.part.name = n; } }
        let step = self.edit(|p| { p.from_file(); let step = p.add(does); p.name_solids(step, said); Ok(step) }).ok()?;
        let w = self.work_mut()?;
        w.planes.clear();
        w.own_view = true;
        let id = w.id;
        if let Some(h) = into { self.go(Some(h)); self.insert(id); }
        Some((id, step))
    }

    /// Finds out what the solids of a large file are called and which colours they have. It belongs to the step that brought them, so it is
    /// no change of its own and nothing is built again for it. In an `old` project it may have been done before.
    fn name_later(&mut self, work: u32, step: u32, data: Arc<String>, old: bool) {
        self.worker.later(move |_| {
            let mut said = app_doc::stepfile::solids(&data);
            // the colours of the faces have to wait until it is known how many faces there are
            let faces = said.clone();
            for s in &mut said { s.faces.clear(); }
            move |a: &mut App| {
                let t = a.t;
                let Some(w) = a.works.iter_mut().find(|w| w.id == work) else { return };
                // another project counts its parts anew, too
                let has = |p: &Part| matches!(p.step(step).map(|s| &s.does), Some(Does::File(f)) if Arc::ptr_eq(&f.data, &data));
                let here = has(&w.part);
                // what an old project weighs only changes when somebody wants it to
                let passed = old && here && w.part.passes_over(&said);
                let mut plain = said.clone();
                if passed { for s in &mut plain { s.stuff = None; } }
                // names and looks that are there were read before or chosen by somebody
                if !old || here && !w.part.bodies.keys().any(|b| b.step == step) && !w.part.faces.keys().any(|f| f.step == step) {
                    // whoever took the step back in the meantime gets the names with it when it comes again
                    w.past.each(|s| if has(&s.part) { s.part.name_solids(step, &plain); });
                    if here {
                        w.part.name_solids(step, &plain);
                        w.dress(t);
                        w.paint(t, true);
                        a.file.touch(a.clock);
                    }
                    a.hues.push(Hues { work, step, data, said: faces });
                }
                if passed { a.unused.push(Unused { work, step, said }); a.dirty = true; }
                a.hue();
            }
        });
    }
    /// The step of the open part whose file says what it is made of, while all of it still counts as what every new part is made of.
    pub fn passed_over(&self) -> Option<u32> { let w = self.work()?; self.unused.iter().find(|u| u.work == w.id && w.part.step(u.step).is_some() && w.part.passes_over(&u.said)).map(|u| u.step) }
    /// Takes the materials that the file has, instead.
    pub fn take_passed(&mut self) {
        let Some(step) = self.passed_over() else { return };
        let Some(u) = self.unused.iter().find(|u| Some(u.work) == self.here && u.step == step) else { return };
        let said = u.said.clone();
        self.alter(|p| p.take_materials(step, &said));
        let t = self.t;
        if let Some(w) = self.work_mut() { w.dress(t); w.paint(t, true); }
    }
    /// Colours the faces of large files that were read in the meantime, and lets assemblies see how the parts look.
    pub(crate) fn hue(&mut self) {
        for h in std::mem::take(&mut self.hues) {
            let Some(have) = self.worker.engine.faces_in(h.step, &h.data) else { if self.works.iter().any(|w| w.id == h.work) { self.hues.push(h); } continue };
            let t = self.t;
            let Some(w) = self.works.iter_mut().find(|w| w.id == h.work) else { continue };
            if h.said.iter().any(|s| !s.faces.is_empty()) && fits(&h.said, &have) {
                w.past.each(|s| if s.part.step(h.step).is_some() { s.part.color_faces(h.step, &h.said); });
                if w.part.step(h.step).is_some() { w.part.color_faces(h.step, &h.said); w.dress(t); w.paint(t, true); self.file.touch(self.clock); }
            }
            if self.here != Some(h.work) && self.asm().is_some() { if let Some(w) = self.works.iter_mut().find(|w| w.id == h.work) { w.rows_forget(); w.changed(); } self.asm_again(true); }
        }
    }

    pub fn versions(&self) -> Vec<Old> {
        let Some(p) = &self.file.path else { return vec![] };
        let mut v: Vec<Old> = std::fs::read_dir(self.homes.versions(p)).into_iter().flatten().flatten().filter_map(|e| { let p = e.path(); let when = stem(&p).parse().ok()?; Some(Old { name: stem(&p), when, path: p, guest: false }) }).collect();
        v.sort_by_key(|o| std::cmp::Reverse(o.when));
        v
    }
    /// Opens a version as a project of its own, so that nothing is lost.
    pub fn open_version(&mut self, o: &Old) {
        let name = say!("{} from {}", self.file.name, ago(o.when));
        match std::fs::read_to_string(&o.path).map_err(|e| Said::name(e.to_string())).and_then(|t| Project::read(&t)) { Ok(mut q) => { q.name = shown(&name); self.sheet = None; self.take_project(q, None); self.file.touch(self.clock); } Err(e) => self.tell(&say!("This version cannot be opened: {e}"), None) }
    }
    /// A copy of the open part, in a tab of its own.
    pub fn copy_part(&mut self) {
        let Some(w) = self.work() else { return };
        let asm = w.asm.as_ref().map(|a| a.kept());
        let mut p: Part = w.part.clone();
        let base = p.name.clone();
        p.name = (2..).map(|i| format!("{base} {i}")).find(|n| !self.works.iter().any(|w| w.part.name == *n)).unwrap_or(base);
        let id = match asm { Some(mut d) => { (d.name, d.pic, d.trial) = (p.name, p.pic, p.trial); self.add_assembly(d) } None => self.add_work(p) };
        self.go(Some(id));
        self.file.touch(self.clock);
    }
    pub fn delete_part(&mut self, id: u32) {
        let Some(name) = self.works.iter().find(|w| w.id == id).map(|w| w.part.name.clone()) else { return };
        self.sheet = Some(Sheet::Ask(Ask { title: say!("Delete {name}?"), text: { let takers = self.takers(id); let who = Said::names(&takers, ", "); let takes = match takers.len() { 0 => Said::default(), 1 => say!("{who} takes lines from it, which then stay as they are."), _ => say!("{who} take lines from it, which then stay as they are.") }; let used: Vec<String> = self.works.iter().filter(|w| w.asm.as_ref().is_some_and(|a| a.doc.uses().contains(&id))).map(|w| w.part.name.clone()).collect(); Said::join([if used.is_empty() { say!("It leaves this project.") } else { say!("It is used in {}, and leaves that too.", Said::names(&used, ", ")) }, takes, say!("Older versions of the project still have it.")], " ") }, ways: vec![(say!("Keep it"), Look::Plain, act(|a| a.sheet = None)), (say!("Delete it"), Look::Main, act(move |a| { a.sheet = None; a.free_takers(id); a.close_tab(Some(id)); a.works.retain(|w| w.id != id); a.forget_part(id); a.file.touch(a.clock); }))] }));
    }

    /// Closing asks nothing, because everything is saved. Only a disk that refuses is a reason to stop.
    pub fn close(&mut self) { self.stay(); self.go_close(); }
    /// The same, also for a restart.
    pub fn go_close(&mut self) {
        self.close_picture();
        self.close_paper();
        self.close_trial();
        self.close_make();
        self.close_flat();
        self.close_print();
        self.close_mill();
        self.close_nest();
        self.close_differ();
        if !self.guests_agree() { return; }
        self.save_all();
        if let Some(e) = self.file.failed.clone() {
            self.sheet = Some(Sheet::Ask(Ask { title: say!("The last changes are not saved"), text: say!("The disk says: {e}."), ways: vec![(say!("Close anyway"), Look::Plain, act(|a| a.closes())), (say!("Save as"), Look::Main, act(|a| { a.sheet = None; a.save_as(); }))] }));
        } else { self.closes(); }
    }
}

/// A path as people say it.
pub fn short(p: &Path) -> String {
    let s = p.to_string_lossy().into_owned();
    if let Some(h) = std::env::var_os("HOME").map(|h| h.to_string_lossy().into_owned()).filter(|h| h.len() > 1) && let Some(r) = s.strip_prefix(&h) { return format!("~{r}"); }
    s
}

/// Gives back how many milliseconds it took. One after the other: two at once would write into the same new file.
/// Writes a project for a command; what was there before is kept as an earlier version.
pub fn write_kept(path: &Path, p: &Project, homes: &Homes) -> Result<(), Said> { write(path, p, Some(homes.versions(path))).map(|_| ()) }
fn write(path: &Path, p: &Project, old: Option<PathBuf>) -> Result<f64, Said> {
    let _one = PROJECT.lock();
    let from = std::time::Instant::now();
    if let Some(d) = path.parent() { std::fs::create_dir_all(d).map_err(|e| e.to_string())?; }
    let text = p.write();
    if let Some(dir) = old && let Ok(m) = std::fs::metadata(path) {
        // the state from before this session; without it the change is still saved
        let when = m.modified().map_or(0, seconds);
        if std::fs::create_dir_all(&dir).is_ok() {
            std::fs::copy(path, dir.join(format!("{when}.{END}"))).ok();
            let mut all: Vec<PathBuf> = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
            all.sort_by_key(|p| stem(p).parse::<u64>().unwrap_or(0));
            for p in all.iter().rev().skip(VERSIONS) { std::fs::remove_file(p).ok(); }
        }
    }
    replace(path, text.as_bytes())?;
    Ok(from.elapsed().as_secs_f64() * 1e3)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_that_every_disk_takes() {
        assert_eq!((safe("Arm: left/right"), safe("  "), safe("..a.")), ("Arm- left-right".into(), "Project".into(), "a".into()));
        let now = seconds(SystemTime::now());
        assert_eq!((ago(now), ago(now - 120), ago(now - 7300), ago(now - 90000), ago(now - 400000)), ("just now".into(), "2 min ago".into(), "2 hours ago".into(), "yesterday".into(), "4 days ago".into()));
    }
    /// Closing the window while something is still being written writes once more, and neither may get into the way of the other.
    #[test]
    fn two_at_once_are_written_one_after_the_other() {
        let dir = std::env::temp_dir().join(format!("cad-app-twice-{}", std::process::id()));
        let file = dir.join("a.cad");
        let mut p = Project::new("a");
        p.name = "long ".repeat(400_000);
        let all: Vec<_> = (0..4).map(|_| { let (f, p) = (file.clone(), p.clone()); std::thread::spawn(move || write(&f, &p, None)) }).collect();
        for t in all { assert!(t.join().unwrap().unwrap() > 0.0); }
        assert_eq!(std::fs::read_to_string(&file).unwrap(), p.write());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }
    /// What takes long to write is written less often.
    #[test]
    fn a_slow_disk_is_asked_less_often() {
        let mut k = Kept::default();
        let mut next = |took| { k.took = took; k.touch(0.0); k.at.unwrap() };
        assert_eq!([next(10.0), next(1000.0), next(9000.0)], [REST, 4000.0, 20_000.0]);
    }
    #[test]
    fn a_change_keeps_the_state_from_before() {
        let dir = std::env::temp_dir().join(format!("cad-app-test-{}", std::process::id()));
        let (file, old) = (dir.join("a.cad"), dir.join("old"));
        let mut p = Project::new("a");
        write(&file, &p, Some(old.clone())).unwrap();
        assert!(!old.exists());
        p.add(What::Part(Part::new("Arm")));
        write(&file, &p, Some(old.clone())).unwrap();
        assert_eq!(std::fs::read_dir(&old).unwrap().count(), 1);
        assert_eq!(Project::read(&std::fs::read_to_string(&file).unwrap()).unwrap(), p);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
