//! The instructions as files: PDF, a page for the browser, and a film. All of it is made beside the window, and without one by a command.
use ecad_say::{Said, say};
use super::howto::Plan;
use crate::app::App;
use crate::kit::act;
use app_build::book::count;
use app_build::film::{Film, RATE, Says};
use app_build::{html, pdf};
use app_doc::pic::{Ground, Pic};
use app_picture::letters::{Pen, Said as Words};
use rayon::prelude::*;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// What is made of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To { Pdf, Html, Film }
impl To {
    pub fn name(self) -> Said { match self { To::Pdf => Said::same("PDF"), To::Html => say!("Page for the browser"), To::Film => say!("Film") } }
    pub fn end(self) -> &'static str { match self { To::Pdf => "pdf", To::Html => "html", To::Film => "mp4" } }
}
/// A file on its way.
pub struct Saving { pub to: To, pub done: Arc<AtomicUsize>, pub of: usize, stop: Arc<AtomicBool> }
impl Saving { pub fn share(&self) -> f32 { (self.done.load(Ordering::Relaxed) as f32 / self.of.max(1) as f32).min(1.0) } }
impl Drop for Saving { fn drop(&mut self) { self.stop.store(true, Ordering::Relaxed); } }

/// The size of the film.
const SIZE: (usize, usize) = (1280, 720);
const GONE: &str = "It was stopped";

/// How many drawings a file takes.
fn work(p: &Plan, to: To, film: bool) -> usize {
    let s = p.story();
    let pictures = || Film::new(&s, &p.parts, SIZE).len();
    match to { To::Pdf => s.drawings(&p.parts), To::Html => s.drawings(&p.parts) + if film { pictures() } else { 0 }, To::Film => pictures() }
}
fn film(p: &Plan, done: &AtomicUsize, stop: &AtomicBool) -> Result<(Vec<u8>, Vec<(f64, f64)>), String> {
    let s = p.story();
    let f = Film::new(&s, &p.parts, SIZE);
    debug_assert_eq!(RATE as u32, app_picture::film::RATE);
    let mut out = app_picture::film::Film::new(SIZE.0, SIZE.1)?;
    let mut pen = Pen::new(app_film::LETTERS.0, app_film::LETTERS.1);
    let pic = Pic { ground: Ground::White, ..Pic::default() };
    let all: Vec<usize> = (0..f.len()).collect();
    let mut last: Vec<u8> = vec![];
    for part in all.chunks(16) {
        if stop.load(Ordering::Relaxed) { return Err(GONE.into()); }
        let l: Vec<Option<Vec<u8>>> = part.par_iter().map(|i| (!f.same(*i)).then(|| f.picture(*i).rgb.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect())).collect();
        for (i, px) in part.iter().zip(l) {
            if let Some(mut px) = px {
                let said = match f.says(*i) {
                    Says::Title => Words { title: p.title.clone(), say: format!("How it goes together: {}", count(p.steps(), "step", "steps")), clear: 1.0, ..Words::default() },
                    Says::Done => Words { title: "Done".into(), say: p.title.clone(), clear: 1.0, ..Words::default() },
                    Says::Page { part, page } => Words { title: format!("Step {}: {}", page.no, page.title), say: format!("{}{}", if part.times > 1 { format!("{}, {} of them. ", part.name, part.times) } else { String::new() }, page.words.join(" ")), clear: 1.0, over: page.near, ..Words::default() },
                };
                pen.say(&mut px, SIZE, &said, &pic);
                last = px;
            }
            out.add(&last)?;
            done.fetch_add(1, Ordering::Relaxed);
        }
    }
    Ok((out.file()?, f.times()))
}
/// Makes a file of the instructions.
pub fn make(p: &Plan, to: To, with_film: bool, done: &AtomicUsize, stop: &AtomicBool) -> Result<Vec<u8>, String> {
    match to {
        To::Film => film(p, done, stop).map(|f| f.0),
        To::Pdf => { let b = p.story().book(done, stop).ok_or(GONE)?; let faces = pdf::Faces::new(app_film::LETTERS.0).ok_or("The letters are missing")?; pdf::pdf(&b, &faces) }
        To::Html => {
            let b = p.story().book(done, stop).ok_or(GONE)?;
            let f = if with_film { Some(film(p, done, stop)?) } else { None };
            Ok(html::html(&b, f.as_ref().map(|f| html::Film { mp4: &f.0, times: &f.1 }).as_ref()).into_bytes())
        }
    }
}

impl App {
    pub fn howto_save(&mut self, to: To) {
        let Some(p) = self.howto() else { return };
        if p.saving.is_some() { return; }
        if p.plan.is_none() || p.works() { self.tell(say!("The order is still being worked out"), None); return; }
        let name = format!("{}, how it goes together.{}", crate::files::safe(&self.work().map_or(String::new(), |w| w.part.name.clone())), to.end());
        crate::dialog::save(self, say!("Save the instructions"), Said::name(name), (to.name(), to.end()), move |a, path| a.howto_write(to, path));
    }
    pub fn howto_write(&mut self, to: To, path: PathBuf) {
        let id = self.here;
        let Some(p) = self.howto_mut() else { return };
        let Some(plan) = p.plan.clone() else { return };
        let (done, stop, with) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicBool::new(false)), p.with_film);
        p.saving = Some(Saving { to, done: done.clone(), of: work(&plan, to, with), stop: stop.clone() });
        self.dirty = true;
        self.worker.later(move |_| {
            let r = make(&plan, to, with, &done, &stop).and_then(|b| app_doc::file::replace(&path, &b).map_err(|e| e.english().to_string()));
            move |a: &mut App| {
                if let Some(p) = a.works.iter_mut().find(|w| Some(w.id) == id).and_then(|w| w.asm.as_mut()?.howto.as_mut()) && p.saving.as_ref().is_some_and(|s| Arc::ptr_eq(&s.stop, &stop)) { p.saving = None; }
                a.dirty = true;
                match r {
                    Ok(()) => { let q = path.clone(); a.tell(say!("Saved in {}", crate::files::short(&path)), Some((say!("Show it"), act(move |a| a.show_file(&q))))); }
                    Err(e) if e == GONE => {}
                    Err(e) => a.tell(say!("It could not be saved: {e}"), None),
                }
            }
        });
    }
    pub fn howto_stop(&mut self) { if let Some(p) = self.howto_mut() { p.saving = None; } self.tell(say!("Saving was stopped"), None); }
    /// The steps as lines, for scripts and for people who listen to them.
    pub fn howto_told(&self) -> Option<String> {
        let p = self.howto()?.plan.as_ref()?;
        let mut l = vec![format!("{}: {}, {}", p.title, count(p.steps(), "step", "steps"), count(p.world.units.len(), "part", "parts"))];
        let tools = p.story().tools();
        if !tools.is_empty() { l.push(format!("Tools: {}", tools.join(", "))); }
        for q in &p.parts {
            if p.parts.len() > 1 { l.push(format!("{}{}", q.name, if q.times > 1 { format!(", {} of them", q.times) } else { String::new() })); }
            for s in &q.pages { l.push(format!("{:>3}  {}. {}", s.no, s.title, s.words.join(" "))); }
        }
        Some(l.join("\n"))
    }
}

const HELP: &str = "Makes assembly instructions, as from a furniture maker, without a window: the order is worked out from what is in the way of what.
An order that was changed in the window is kept. The file is not changed here.

  howto product.cad [--pdf name.pdf] [--html name.html] [--film name.mp4]

Without a name for a file it only says the steps.
  --no-film          leaves the film out of the page for the browser, which makes it quicker and smaller
  --assembly NAME    which one, if there are several in the file. Without it, the largest";

/// `howto product.cad --pdf product.pdf`, for scripts and for computers without a screen.
pub fn command(words: &[String]) -> Result<(), String> {
    use crate::{front::Front, set, shot};
    if words.iter().any(|w| w == "--help" || w == "-h") { println!("{HELP}"); return Ok(()); }
    let (mut file, mut which, mut out, mut with) = (None, None, vec![], true);
    let mut it = words.iter();
    while let Some(w) = it.next() {
        let mut want = |what: &str| it.next().filter(|n| !n.starts_with("--")).cloned().ok_or(format!("{w} wants {what} after it"));
        match w.as_str() {
            "--pdf" => out.push((To::Pdf, PathBuf::from(want("a file")?))),
            "--html" => out.push((To::Html, PathBuf::from(want("a file")?))),
            "--film" => out.push((To::Film, PathBuf::from(want("a file")?))),
            "--assembly" => which = Some(want("its name")?),
            "--no-film" => with = false,
            _ if file.is_none() && !w.starts_with("--") => file = Some(std::path::absolute(w).unwrap_or_else(|_| w.into())),
            _ => return Err(format!("{w} is not known here.\n\n{HELP}")),
        }
    }
    let Some(file) = file else { return Err(HELP.into()) };
    let homes = set::Homes::find();
    let mut f = Front::new(set::Settings::find(&homes), homes, Box::new(shot::Pocket::default()))?;
    f.app.only_looks = true;
    f.app.open_path(file.clone());
    let mut s = shot::Script::new(f, app_draw::Size { w: 1600, h: 940 }, 1.0, app_draw::Power::Thrifty);
    s.rest()?;
    // a file of another program often is one part with many bodies
    if s.f.app.works.iter().all(|w| w.asm.is_none()) && s.f.app.work().is_some_and(|w| w.shown.len() > 1) { s.f.app.assembly_of_bodies(); s.rest()?; }
    let plan = plan_of(&mut s, which.as_deref(), &file)?;
    println!("{}", s.f.app.howto_told().unwrap_or_default());
    for (to, path) in out {
        let (done, stop) = (AtomicUsize::new(0), AtomicBool::new(false));
        let b = make(&plan, to, with, &done, &stop)?;
        app_doc::file::replace(&path, &b).map_err(|e| format!("{}: {}", path.display(), e.english()))?;
        println!("{} is in {}", to.name().english(), path.display());
    }
    Ok(())
}
fn plan_of(s: &mut crate::shot::Script, which: Option<&str>, file: &Path) -> Result<Arc<Plan>, String> {
    let app = &mut s.f.app;
    let all: Vec<(u32, usize, String)> = app.works.iter().filter_map(|w| Some((w.id, w.asm.as_ref()?.doc.mech.components().len(), w.part.name.clone()))).collect();
    let to = match which { Some(n) => all.iter().find(|w| w.2 == n), None => all.iter().max_by_key(|w| w.1) }.ok_or_else(|| match which { Some(n) => format!("There is no assembly called {n} in {}", file.display()), None => format!("There is no assembly in {}", file.display()) })?.0;
    app.go(Some(to));
    s.rest()?;
    s.f.app.open_howto();
    s.rest()?;
    s.f.app.howto().and_then(|p| p.plan.clone()).ok_or_else(|| "The assembly has no solid parts".into())
}
