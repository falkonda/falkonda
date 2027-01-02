//! The page with all projects. Every row stands on one lit shelf, and each project shows what it is.
use ecad_say::{Said, say};
use super::V;
use crate::app::*;
use crate::files::{END, Old, ago, short};
use crate::kit::*;
use crate::set::Homes;
use crate::theme::*;
use crate::work::Work;
use app_doc::file::Project;
use app_ui::el::{Cursor, Put, Side, To, col, draw, icon, key, row, text};
use app_ui::scene::{Brush, PIC, Pic};
use app_ui::tongue;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Days until something deleted goes for good.
const KEPT: u64 = 30;

#[derive(Default)]
pub struct Shelf {
    pub list: Vec<Old>, pub gone: Vec<Old>,
    /// The page shows what was deleted.
    pub bin: bool,
    /// The disk has been read once. Until then nobody knows what is there.
    pub ready: bool,
    /// How often it was read, so that an older answer cannot replace a newer one.
    no: u64,
    /// Pictures that are being fetched, and whether another program draws them; then those that cannot be had.
    asked: HashMap<u64, bool>, none: HashSet<u64>,
    /// Those that came and wait for the graphics card.
    pub fresh: Vec<(u64, Pic)>,
    /// What the picture of the open project shows: which part, and which state of it.
    pub drawn: Option<(PathBuf, u32, u64)>,
}

/// What lies on the disk, read on a thread of its own: the projects, and what was deleted.
struct Found { list: Vec<Old>, gone: Vec<Old> }
/// So long the page waits for the disk before it shows itself without the projects.
const PATIENCE: Duration = Duration::from_millis(40);
/// So many pictures are fetched at once.
const LANES: usize = 3;

impl Shelf { /** The pictures have to be loaded once more. */ pub fn again(&mut self) { self.none.clear(); self.fresh.clear(); self.drawn = None; }
    pub fn waits(&self) -> bool { !self.asked.is_empty() || !self.fresh.is_empty() }
}

/// The name of a picture for the graphics card.
pub fn picture(p: &Path, dark: bool) -> u64 { key(("picture", p, dark)) }
/// That of a guest is made anew when its file is newer.
fn picture_of(o: &Old, dark: bool) -> u64 { if o.guest { key(("guest", &o.path, o.when, dark)) } else { picture(&o.path, dark) } }
fn stem(p: &Path) -> String { p.file_stem().map_or_else(String::new, |s| s.to_string_lossy().into_owned()) }

pub fn page(v: &mut V<'_>) -> El {
    row().align(Put::Fill).kid(places(v).w(LEFT)).kid(shelf(v).grow(1.0))
}

fn places(v: &V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let s = &a.shelf;
    let go = |id: &'static str, ic: &'static str, name: Said, n: usize, on: bool, bin: bool| {
        let e = row().id(("place", id)).state(on).h(34.0).pad(10.0, 0.0).gap(10.0).round(R2).cursor(Cursor::Hand).click(act(move |a| { a.shelf.bin = bin; a.look_at_shelf(); })).kid(icon(ic, 20.0).ink(t.ink2)).kid(line(name, if on { mid() } else { body() }, t.ink).grow(1.0)).maybe((n > 0).then(|| text(n.to_string(), body().even()).ink(t.ink2)));
        if on { e.sits(t) } else { e.hover(t.hover).press(t.press) }
    };
    let mut e = col().kid(row().h(40.0).pad(16.0, 0.0).kid(text(say!("Places", as "folders"), size(16.0).weight(600)).ink(t.ink)))
        .kid(col().pads(0.0, 6.0, 14.0, 6.0).gap(1.0).kid(go("here", "computer", say!("This computer"), s.list.len(), !s.bin, false)).maybe(a.has_parts().then(|| go("bin", "trash", say!("Deleted"), s.gone.len(), s.bin, true))).kid(crate::manual::entry(t)));
    let starts = a.maker().map_or_else(Vec::new, |m| m.starts());
    if !starts.is_empty() {
        let one = |(i, (ic, name)): (usize, (&'static str, &'static str))| row().id(("start", i)).h(34.0).pad(10.0, 0.0).gap(10.0).round(R2).cursor(Cursor::Hand).hover(t.hover).press(t.press).click(act(move |a| a.start_guest(i))).kid(icon(ic, 20.0).ink(t.ink2)).kid(line(Said::known(name), body(), t.ink).grow(1.0));
        e = e.kid(col().line_top(t.line2).pads(6.0, 6.0, 14.0, 6.0).kid(row().h(32.0).pad(10.0, 0.0).kid(line(say!("Circuit boards"), size(14.0).weight(600), t.ink2))).kids(starts.into_iter().enumerate().map(one)));
    }
    if !a.works.is_empty() {
        let mut q = col().line_top(t.line2).pads(6.0, 6.0, 14.0, 6.0).kid(row().h(32.0).pad(10.0, 0.0).kid(line(if a.file.name.is_empty() { say!("This project") } else { say!("In {}", a.file.name) }, size(14.0).weight(600), t.ink2).grow(1.0)).kid(ib_small(t, "plus", false, act(|a| a.new_part())).tip(say!("New part"), "Ctrl N", "")));
        for w in a.works.iter().filter(|w| !w.spare) { let id = w.id; q = q.kid(row().id(("part-of", id)).h(32.0).pad(10.0, 0.0).gap(10.0).round(R2).cursor(Cursor::Hand).hover(t.hover).press(t.press).click(act(move |a| a.go(Some(id)))).kid(icon(w.sign(), 19.0).ink(t.ink2)).kid(line(w.part.name.clone(), body(), t.ink).grow(1.0)).kid(text(w.asm.as_ref().map_or_else(|| say!("{n} step|{n} steps", n = w.part.steps.len()), |a| say!("{n} component|{n} components", n = a.doc.comps.len())), small()).ink(t.ink3))); }
        e = e.kid(q);
    }
    e.maybe(crate::uses::entry(a, t))
}

fn shelf(v: &mut V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let s = &a.shelf;
    let room = a.size.x - LEFT - 40.0;
    let parts = a.has_parts();
    let n = if room >= 760.0 { 3 } else if room >= 430.0 { 2 } else { 1 };
    let head = row().h(62.0).gap(8.0).kid(text(if s.bin { say!("Deleted") } else { say!("Projects") }, size(30.0).weight(600)).ink(t.ink)).kid(gap());
    let new = matches!(a.naming.as_ref().map(|q| &q.what), Some(Named::Project(None)));
    // with nothing on the shelf the ways to begin stand in the middle, and only there
    let head = if s.bin || s.list.is_empty() && s.ready && !new { head } else { head.kid(btn(t, Some("import"), say!("Open a file"), Look::Plain, act(|a| a.open_dialog())).tip(say!("Open a file"), "Ctrl O", if parts { say!("A project, a part of Fusion 360, SolidWorks or FreeCAD, a STEP, IGES or DWG file from any program, or a mesh such as STL") } else { say!("A project of KiCad, Altium, Eagle, EasyEDA and others") })).maybe(parts.then(|| btn(t, Some("case"), if room >= 770.0 { say!("Case for a circuit board") } else { say!("Case") }, Look::Plain, act(|a| a.board_project())).tip(say!("Case for a circuit board"), "", say!("Openings for its plugs, posts for its screws, and a lid. KiCad files")))).maybe(new_guest(a, room >= 880.0)).maybe(parts.then(|| btn(t, Some("plus"), say!("New project"), Look::Main, act(|a| a.name_project())))) };
    let mut e = col().max_w(1480.0).kid(head);
    let list = if s.bin { &s.gone } else { &s.list };
    let mut cards: Vec<Option<&Old>> = if new && !s.bin { vec![None] } else { vec![] };
    cards.extend(list.iter().map(Some));
    if cards.is_empty() && !s.ready { return page_of(e.kid(para(say!("Looking for your projects"), body(), t.ink3))); }
    if cards.is_empty() { return page_of(e.kid(if s.bin { nothing_here(t, say!("Nothing deleted"), say!("Deleted projects stay here for 30 days before they go for good."), None) } else { nothing_here(t, if parts { say!("Your first project") } else { say!("Your first board") }, if parts { say!("Everything you make is kept on this computer. Begin with an empty project, or open a file from another CAD program.") } else { say!("Everything you make is kept on this computer. Begin with an empty board, or open one from KiCad, Altium, Eagle or EasyEDA.") }, Some(row().wrap().gap(8.0).maybe(parts.then(|| btn(t, Some("plus"), say!("New project"), Look::Main, act(|a| a.name_project())))).maybe(new_guest(a, true)).kid(btn(t, Some("import"), say!("Open a file"), Look::Plain, act(|a| a.open_dialog()))).maybe(parts.then(|| btn(t, Some("case"), say!("Case for a circuit board"), Look::Plain, act(|a| a.board_project())))).maybe(parts.then(|| btn(t, Some("part"), say!("Open a sample"), Look::Plain, act(|a| { a.debut = true; a.open_sample(); })))))) })); }
    for (i, l) in cards.chunks(n).enumerate() {
        let mut r = row().align(Put::Start);
        for k in 0..n { r = r.kid(match l.get(k) { Some(c) => card(v, *c, (k == 0) as u32 * 0b1001 | (k + 1 == l.len()) as u32 * 0b0110, (room.min(1480.0) / n as f32 * 430.0 / 640.0).round()), None => col().even() }); }
        e = e.kid(r.margin(if i > 0 { 26.0 } else { 2.0 }, 0.0, 0.0, 0.0));
    }
    page_of(e)
}
/// Begins something that another program draws, "New circuit board".
fn new_guest(a: &App, long: bool) -> Option<El> {
    let m = a.maker()?;
    let name = say!("New {}", ecad_say::Word(m.what()));
    Some(btn(a.t, Some(m.icon()), if long { name.clone() } else { say!("New board") }, if a.has_parts() { Look::Plain } else { Look::Main }, act(|a| a.open_guest(None, true))).tip(name, "", if a.has_parts() { say!("It opens in a tab of its own, beside the parts") } else { say!("It opens in a tab of its own") }))
}
fn page_of(e: El) -> El { col().id("home").scroll().pads(6.0, 28.0, 40.0, 12.0).kid(e) }
fn nothing_here(t: T, name: impl ecad_say::Say, say: impl ecad_say::Say, more: Option<El>) -> El { col().align(Put::Start).pads(54.0, 0.0, 0.0, 0.0).gap(8.0).kid(text(name, size(20.0).weight(600)).ink(t.ink)).kid(para(say, body(), t.ink2).max_w(460.0)).maybe(more.map(|m| m.margin(12.0, 0.0, 0.0, 0.0))) }

fn card(v: &V<'_>, o: Option<&Old>, corners: u32, high: f32) -> El {
    let (a, t) = (v.a, v.t);
    let bin = a.shelf.bin;
    let naming = match (a.naming.as_ref().map(|q| &q.what), o) { (Some(Named::Project(None)), None) => true, (Some(Named::Project(Some(p))), Some(o)) => *p == o.path, _ => false };
    // only cards in sight ask for theirs, see `fetch_pictures`
    let pic = o.map(|o| picture_of(o, t.dark));
    let sign = if o.is_some_and(|o| o.guest) { a.guests.maker.as_ref().map_or("board", |m| m.icon()) } else { "part" };
    let show = draw(move |b: &mut Brush<'_>, w| {
        b.part(w.r, R3, corners, t.shelf);
        if !pic.is_some_and(|p| b.picture(w.r, R3, corners, p, if w.hover { 1.03 } else { 1.0 })) { let m = w.r.mid(); b.icon(sign, app_ui::geom::pt(m.x - 28.0, m.y - 28.0), 56.0, 1.1, app_ui::scene::Inks::one(t.ink3.fade(0.7))); }
    }).h(high);
    if naming { return col().even().kid(show).kid(col().pads(10.0, 14.0, 0.0, 10.0).gap(3.0).kid(super::left::naming(v)).kid(para(if o.is_none() { say!("Enter opens it, Escape takes it back") } else { say!("Enter keeps the name") }, size(14.0), t.ink3).margin(0.0, 0.0, 0.0, 4.0))); }
    let Some(o) = o else { return col().even() };
    let open = if o.guest { a.guests.seats.iter().any(|s| s.guest.shows(&o.path)) } else { a.file.path.as_ref() == Some(&o.path) };
    let say = if bin { let left = KEPT.saturating_sub(days(o.when)); if left == 0 { say!("Goes for good at the next start") } else { say!("Goes for good in {n} day|Goes for good in {n} days", n = left) } }
        else if o.guest { let what = a.guests.maker.as_ref().map_or(Said::default(), |m| Said::known(m.what()).large()); if open { say!("{what}, open now") } else { say!("{what}, changed {}", ago(o.when)) } }
        else if open { say!("Open now, {n} part|Open now, {n} parts", n = a.works.len()) } else { say!("Changed {}", ago(o.when)) };
    let (p, q, r) = (o.path.clone(), o.path.clone(), o.path.clone());
    let k = key(("project", &o.path));
    col().id(("project", &o.path)).even().cursor(Cursor::Hand).click(act(move |a| a.open_project(&p))).menu(act(move |a| a.project_menu(&q, None))).kid(show)
        .kid(row().align(Put::Start).pads(10.0, 8.0, 0.0, 14.0).kid(col().grow(1.0).kid(line(o.name.clone(), size(16.5).weight(600), t.ink)).kid(line(say, size(14.0), t.ink3))).kid(ib_small(t, "more", false, act(move |a| a.project_menu(&r, Some(k)))).id(("more", &o.path)).tip(say!("More"), "", "")))
}
fn days(when: u64) -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()).saturating_sub(when) / 86400 }

impl App {
    /// Reads again what is there. A disk that is quick answers before the page is drawn; a slow one, or one far away in the network,
    /// never holds up the window.
    pub fn look_at_shelf(&mut self) {
        self.shelf.no += 1;
        let no = self.shelf.no;
        let find = (self.maker().map(|m| m.recent()), self.has_parts().then(|| self.set.recent.clone()), self.homes.clone());
        let slot = Arc::new(Mutex::new(None));
        let (put, (send, came)) = (slot.clone(), std::sync::mpsc::channel());
        self.worker.later(move |_| {
            let (guests, own, homes) = find;
            let mut list = own.map_or_else(Vec::new, |own| crate::files::old_files(&own, &homes.projects()));
            if let Some(f) = guests { list.extend(f()); list.sort_by_key(|o| std::cmp::Reverse(o.when)); }
            if let Ok(mut s) = put.lock() { *s = Some(Found { list, gone: gone_files(&homes) }); }
            let _ = send.send(());
            // whoever still waits has taken it by now, otherwise it comes with the other news
            move |a: &mut App| a.found(no, &put)
        });
        let _ = came.recv_timeout(PATIENCE);
        self.found(no, &slot);
        self.dirty = true;
    }
    fn found(&mut self, no: u64, slot: &Mutex<Option<Found>>) {
        let Some(f) = slot.lock().ok().and_then(|mut s| s.take()).filter(|_| no == self.shelf.no) else { return };
        (self.shelf.list, self.shelf.gone, self.shelf.ready) = (f.list, f.gone, true);
        self.shelf.none.clear();
        self.dirty = true;
        crate::done("projects found");
    }
    /// Fetches the pictures that the page wanted to show and that are not there, a few at once. Each one that comes has the page drawn
    /// again, which asks for the next. So what is in sight comes first, and nothing is read that nobody looks at.
    pub fn fetch_pictures(&mut self, missed: &[u64]) {
        if missed.is_empty() { return; }
        let dark = self.t.dark;
        for &id in missed {
            if self.shelf.asked.len() >= LANES { return; }
            if self.shelf.asked.contains_key(&id) || self.shelf.none.contains(&id) || self.shelf.fresh.iter().any(|f| f.0 == id) { continue; }
            let Some(o) = self.shelf.list.iter().chain(&self.shelf.gone).find(|o| picture_of(o, dark) == id) else { continue };
            let (p, guest) = (o.path.clone(), o.guest);
            // a large board takes a lot of memory while it is read
            if guest && self.shelf.asked.values().any(|g| *g) { continue; }
            let make = if guest { self.guests.maker.as_ref().and_then(|m| m.portrait()) } else { None };
            let file = self.homes.picture(&p, dark);
            self.shelf.asked.insert(id, guest);
            self.worker.quiet(move || {
                let px = if guest { make.and_then(|f| f(&p, dark)) } else { read_png(&file) };
                let pic = px.and_then(Pic::new);
                move |a: &mut App| {
                    a.shelf.asked.remove(&id);
                    match pic { Some(p) => a.shelf.fresh.push((id, p)), None => { a.shelf.none.insert(id); } }
                    a.dirty = true;
                }
            });
        }
    }
    /// The open project looks different from its picture.
    pub fn picture_due(&self) -> Option<(PathBuf, u32, u64)> {
        let p = self.file.path.clone()?;
        // an assembly says most about a project
        let w = self.works.iter().find(|w| w.asm.as_ref().is_some_and(|a| !a.pieces.is_empty() && a.missing == 0 && a.play.is_none())).or_else(|| self.works.iter().find(|w| !w.shown.is_empty() && !w.pale && w.have == w.no && !w.quick))?;
        let q = (p, w.id, w.no);
        (self.shelf.drawn.as_ref() != Some(&q)).then_some(q)
    }
    pub fn took_picture(&mut self, of: (PathBuf, u32, u64), dark: bool, px: Vec<u8>) {
        let id = picture(&of.0, dark);
        let file = self.homes.picture(&of.0, dark);
        self.shelf.none.remove(&id);
        self.shelf.fresh.retain(|f| f.0 != id);
        if let Some(p) = Pic::new(px.clone()) { self.shelf.fresh.push((id, p)); }
        self.shelf.drawn = Some(of);
        self.dirty = true;
        self.worker.later(move |_| { if let Some(d) = file.parent() { let _ = std::fs::create_dir_all(d); } if let Some(b) = png(&px, PIC.0 as u32, PIC.1 as u32) { let _ = app_doc::file::replace(&file, &b); } |_: &mut App| () });
    }

    pub fn open_project(&mut self, p: &Path) {
        if self.guests.takes(p) { self.open_guest(Some(p), false); return; }
        if self.shelf.bin { let (q, name) = (p.to_path_buf(), stem(p)); self.tell(&say!("{name} is deleted. Put it back to open it."), Some((say!("Put it back"), act(move |a| a.put_back(&q))))); return; }
        self.open_path(p.to_path_buf());
    }
    /// A place on the shelf for a new project. It is made when it has a name.
    pub fn name_project(&mut self) {
        self.shelf.bin = false;
        let name = (1..).map(|i| tongue::shown(&say!("Project {i}"))).find(|n| !self.homes.projects().join(format!("{n}.{END}")).exists()).unwrap_or_default();
        self.focus = Some(key("naming"));
        self.naming = Some(Naming { what: Named::Project(None), first: name.clone(), now: name, fresh: false });
    }
    /// Its first part carries the same name: in most projects they are one and the same thing.
    pub fn new_project(&mut self, name: &str) {
        self.take_project(Project::new(name), None);
        self.new_part();
        if let Some(w) = self.work_mut() { w.part.name = name.into(); }
        self.file.touch(self.clock);
    }
    pub fn open_sample(&mut self) { if self.sample() { self.file.name = tongue::shown(&say!("Upper link")); self.file.touch(self.clock); } }
    /// The part to look at and to try things on. It is not kept.
    pub fn sample(&mut self) -> bool {
        match Project::read(include_str!("../../../app-doc/assets/upper-link.cad")) { Ok(p) => { self.take_project(p, None); true } Err(e) => { self.tell(&e, None); false } }
    }
    pub fn project_menu(&mut self, p: &Path, k: Option<u64>) {
        let q = || p.to_path_buf();
        let l = if self.guests.takes(p) {
            let (a1, a2, a3, a4) = (q(), p.with_extension(app_board::END), q(), q());
            let bare = !a2.is_file();
            vec![entry(Some("board"), say!("Open"), act(move |a| a.open_guest(Some(&a1), false))), entry(Some("case"), say!("Make a case for it"), act(move |a| a.bring_board_to(a2.clone(), true))).off(bare).hint(if bare { say!("No board yet") } else { Said::default() }), entry(Some("folder"), say!("Show it in its folder"), act(move |a| a.show_file(&a3))), divider(), entry(Some("close"), say!("Take it off this page"), act(move |a| a.forget_guest(&a4))).hint(say!("The files stay"))].into_iter().filter(|e| self.has_parts() || e.icon != Some("case")).collect()
        } else if self.shelf.bin { let (a1, a2) = (q(), q()); vec![entry(Some("undo"), say!("Put it back"), act(move |a| a.put_back(&a1))), divider(), entry(Some("trash"), say!("Delete for good"), act(move |a| a.ask_away(&a2)))] } else {
            let (a1, a2, a3, a4, a5) = (q(), q(), q(), q(), q());
            vec![entry(Some("part"), say!("Open"), act(move |a| a.open_project(&a1))), entry(Some("text"), say!("Rename"), act(move |a| { let n = Named::Project(Some(a2.clone())); a.rename(n); })), entry(Some("copy"), say!("Make a copy"), act(move |a| a.copy_project(&a3))), entry(Some("folder"), say!("Show it in its folder"), act(move |a| a.show_file(&a4))), divider(), entry(Some("trash"), say!("Delete"), act(move |a| a.delete_project(&a5)))]
        };
        match k { Some(k) => self.open_menu(To::Key(k), Side::BelowEnd, l), None => { let at = self.pointer; self.menu_at(at, l); } }
    }
    pub fn rename_project(&mut self, p: &Path, name: &str) {
        let to = p.with_file_name(format!("{}.{END}", crate::files::safe(name.to_string())));
        if to == p { return; }
        if to.exists() { self.tell(&say!("There is already a project called {name}"), None); return; }
        match std::fs::rename(p, &to) {
            Err(e) => self.tell(&say!("It cannot be renamed: {e}"), None),
            Ok(()) => {
                self.moved_project(p, &to);
                if self.file.path.as_deref() == Some(p) {
                    let was = std::mem::replace(&mut self.file.name, stem(&to));
                    if let [w] = &mut self.works[..] && w.part.name == was { w.part.name.clone_from(&self.file.name); self.file.touch(self.clock); }
                    self.file.path = Some(to.clone());
                }
                self.look_at_shelf();
            }
        }
    }
    /// Versions and pictures are kept under the place of the file, so they go along.
    fn moved_project(&mut self, from: &Path, to: &Path) {
        let _ = std::fs::rename(self.homes.versions(from), self.homes.versions(to));
        for d in [false, true] { let _ = std::fs::rename(self.homes.picture(from, d), self.homes.picture(to, d)); }
        let (f, t) = (from.to_string_lossy().into_owned(), to.to_string_lossy().into_owned());
        for r in &mut self.set.recent { if *r == f { r.clone_from(&t); } }
        self.keep_settings();
    }
    fn copy_project(&mut self, p: &Path) {
        let name = stem(p);
        let to = (2..).map(|i| p.with_file_name(format!("{name} {i}.{END}"))).find(|q| !q.exists()).unwrap_or_default();
        if self.file.path.as_deref() == Some(p) && self.file.at.is_some() { self.save_soon(); }
        match std::fs::copy(p, &to) {
            Err(e) => self.tell(&say!("It cannot be copied: {e}"), None),
            Ok(_) => { for d in [false, true] { let _ = std::fs::copy(self.homes.picture(p, d), self.homes.picture(&to, d)); } if to.parent() != Some(&self.homes.projects()) { self.set.opened(&to.to_string_lossy()); } self.look_at_shelf(); self.rename(Named::Project(Some(to))); }
        }
    }
    fn delete_project(&mut self, p: &Path) {
        if self.file.path.as_deref() == Some(p) { self.save_all(); self.works.clear(); self.tabs.clear(); self.file = Default::default(); self.shelf.drawn = None; }
        let dir = self.homes.gone();
        let to = (1..).map(|i| dir.join(if i == 1 { format!("{}.{END}", stem(p)) } else { format!("{} {i}.{END}", stem(p)) })).find(|q| !q.exists()).unwrap_or_default();
        let r = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(to.with_extension("from"), p.to_string_lossy().as_bytes())).and_then(|()| carry(p, &to));
        match r {
            Err(e) => { let _ = std::fs::remove_file(to.with_extension("from")); self.tell(&say!("It cannot be deleted: {e}"), None); }
            Ok(()) => { self.moved_project(p, &to); self.set.recent.retain(|r| Path::new(r) != to); self.keep_settings(); let (q, name) = (to.clone(), stem(p)); self.tell(&say!("{name} is deleted"), Some((say!("Put it back"), act(move |a| a.put_back(&q))))); }
        }
        self.look_at_shelf();
    }
    fn put_back(&mut self, p: &Path) {
        let note = p.with_extension("from");
        let home = std::fs::read_to_string(&note).ok().map(PathBuf::from).filter(|h| h.parent().is_some_and(Path::is_dir)).unwrap_or_else(|| self.homes.projects().join(p.file_name().unwrap_or_default()));
        let to = if home.exists() { (2..).map(|i| home.with_file_name(format!("{} {i}.{END}", stem(&home)))).find(|q| !q.exists()).unwrap_or(home) } else { home };
        match carry(p, &to) {
            Err(e) => self.tell(&say!("It cannot be put back: {e}"), None),
            Ok(()) => { let _ = std::fs::remove_file(note); self.moved_project(p, &to); if to.parent() != Some(&self.homes.projects()) { self.set.opened(&to.to_string_lossy()); self.keep_settings(); } let s = say!("{} is back in {}", stem(&to), to.parent().map_or(String::new(), short)); self.tell(&s, None); }
        }
        self.look_at_shelf();
    }
    fn ask_away(&mut self, p: &Path) {
        let q = p.to_path_buf();
        self.sheet = Some(Sheet::Ask(Ask { title: say!("Delete {} for good?", stem(p)), text: say!("The project and all its versions are gone then. Nothing brings them back."), ways: vec![(say!("Keep it"), Look::Plain, act(|_| ())), (say!("Delete it for good"), Look::Main, act(move |a| { away(&a.homes, &q); a.look_at_shelf(); }))] }));
    }

    /// At the start: what was deleted a month ago goes. Nothing goes whose day is not known.
    pub fn sweep(&mut self) {
        let homes = self.homes.clone();
        self.worker.quiet(move || { for o in gone_files(&homes) { if o.when > 0 && days(o.when) > KEPT { away(&homes, &o.path); } } |_: &mut App| () });
    }

    pub fn home_key(&mut self, k: &str) -> bool {
        match k { "?" => { self.open_keys(); true } _ => false }
    }
}

fn away(homes: &Homes, p: &Path) {
    let _ = std::fs::remove_file(p);
    let _ = std::fs::remove_file(p.with_extension("from"));
    let _ = std::fs::remove_dir_all(homes.versions(p));
    for d in [false, true] { let _ = std::fs::remove_file(homes.picture(p, d)); }
}
fn gone_files(homes: &Homes) -> Vec<Old> {
    let when = |p: &Path| std::fs::metadata(p.with_extension("from")).and_then(|m| m.modified()).ok()?.duration_since(std::time::UNIX_EPOCH).ok();
    let mut v: Vec<Old> = std::fs::read_dir(homes.gone()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == END)).map(|p| Old { name: stem(&p), when: when(&p).map_or(0, |d| d.as_secs()), path: p, guest: false }).collect();
    v.sort_by_key(|o| std::cmp::Reverse(o.when));
    v
}

/// Moves a file, also to another disk.
fn carry(from: &Path, to: &Path) -> std::io::Result<()> {
    if std::fs::rename(from, to).is_ok() { return Ok(()); }
    std::fs::copy(from, to)?;
    std::fs::remove_file(from)
}

pub fn png(px: &[u8], w: u32, h: u32) -> Option<Vec<u8>> {
    let mut out = vec![];
    let mut e = png::Encoder::new(&mut out, w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().ok()?.write_image_data(px).ok()?;
    Some(out)
}
fn read_png(p: &Path) -> Option<Vec<u8>> {
    let mut r = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(p).ok()?)).read_info().ok()?;
    let mut px = vec![0; r.output_buffer_size()?];
    let i = r.next_frame(&mut px).ok()?;
    ((i.width as usize, i.height as usize) == PIC && i.color_type == png::ColorType::Rgba).then_some(px)
}

#[cfg(test)]
mod tests {
    use crate::walk::Desk;
    use app_ui::scene::{PIC, ROOM};

    /// A page with many projects reads only what is in sight, and what was in sight long ago leaves the graphics card.
    #[test]
    fn many_projects_ask_only_for_what_is_seen() {
        let mut d = Desk::new("many");
        let homes = d.app().homes.clone();
        std::fs::create_dir_all(homes.projects()).unwrap();
        std::fs::create_dir_all(homes.data.join("pictures")).unwrap();
        let png = super::png(&vec![200; PIC.0 * PIC.1 * 4], PIC.0 as u32, PIC.1 as u32).unwrap();
        for i in 0..300 {
            let p = homes.projects().join(format!("Link {i}.cad"));
            std::fs::write(&p, "").unwrap();
            for dark in [false, true] { std::fs::write(homes.picture(&p, dark), &png).unwrap(); }
        }
        d.s.f.app.look_at_shelf();
        d.go("wait 100");
        assert!(d.app().shelf.ready && d.app().shelf.list.len() == 300);
        let settle = |d: &mut Desk| { while d.s.f.waits() { d.s.rest().unwrap(); } d.s.f.ui.studio.atlas.pics.count() as usize };
        let first = settle(&mut d);
        assert!((3..=12).contains(&first), "{first} pictures for one page");
        d.go("move 900 500");
        for _ in 0..40 { d.go("wheel 400"); let n = settle(&mut d); assert!(n <= ROOM, "{n} pictures are kept"); }
        assert!(d.s.f.ui.studio.atlas.pics.missed().is_empty());
        assert_eq!(d.s.f.ui.studio.atlas.pics.count() as usize, ROOM);
    }
    /// A disk far away in the network answers late: the page is there and says what it does.
    #[test]
    fn a_slow_disk_never_holds_up_the_page() {
        let mut d = Desk::new("slow-disk");
        d.s.f.app.shelf.ready = false;
        d.s.f.app.guests.maker = Some(Box::new(crate::walk_guest::Far));
        let t = std::time::Instant::now();
        d.s.f.app.look_at_shelf();
        assert!(t.elapsed().as_millis() < 1000 && !d.app().shelf.ready);
        let _ = d.s.f.tick();
        assert!(d.says("Looking for your projects") && !d.says("Your first project") && d.says("New project"));
        d.go("wait 100");
        assert!(d.says("Slow board"));
    }
}

impl Work {
    /// The part alone and as a whole, for the shelf.
    pub fn portrait(&self, t: T) -> app_stage::Scene {
        let mut s = app_stage::Scene { items: vec![], look: if t.dark { app_stage::Look::DARK } else { app_stage::Look::LIGHT }, ..Default::default() };
        let c = arr(t.shelf);
        (s.look.mid, s.look.rim) = (c, c);
        if let Some(a) = &self.asm { for p in &a.pieces { if p.is().hide || a.doc.hidden(p.comp) { continue; } let mut i = app_stage::Item::new(p.is().shown.seen.mesh.clone()); let (f, worn) = (p.is(), a.worn(p).0); i.surface = worn.map_or(f.surface, |w| crate::wear::on_stage(w, f.surface)); i.skins.clone_from(&f.skins); crate::wear::see_through(&mut i, a.seen_as(p), false); i.place = p.local.then(&a.doc.mech.world(p.comp).transform()); s.items.push(i); } }
        for b in &self.shown { if self.part.look(b.solid.id).hide { continue; } let mut i = app_stage::Item::new(b.seen.mesh.clone()); crate::work::put_on(&mut i, &self.part, &b.solid); crate::wear::see_through(&mut i, crate::work::shows(&self.part, b.solid.id), false); s.items.push(i); }
        s.cam = app_stage::Cam { yaw: -62f64.to_radians(), pitch: 34f64.to_radians(), fov: app_stage::DEEP, ..Default::default() }.fit(self.asm.as_ref().map_or_else(|| self.bounds(), |a| a.bounds(None)), PIC.0 as f64, PIC.1 as f64, [0.0; 4], 1.22);
        s
    }
}
