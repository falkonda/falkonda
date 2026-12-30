//! Files of other CAD programs: Fusion 360 and SolidWorks. A small program beside this one, `cad-exchange`, takes them apart.
//! It runs on its own, so a broken file cannot take the window along, and reading can be stopped at any time. It tells step by
//! step how far it is, and at the end what became of each step. Before that it gives the shapes alone, which takes a fraction of
//! the time: they are shown at once, and the steps take their place when they are there.
use crate::app::{App, Ask, Sheet};
use crate::kit::*;
use crate::theme::*;
use crate::view::V;
use crate::view::sheets::over;
use app_doc::Part;
use app_doc::file::{Project, What};
use app_ui::el::{Put, col, row};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

const PROGRAM: &str = "cad-exchange";
/// Milliseconds until a window tells how far it is. Most files are open before that.
const PATIENCE: f64 = 400.0;

/// Another program whose files can be opened and written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Other { pub end: &'static str, /** The ending of its assemblies, which can only be opened. */ pub whole: &'static str, pub name: &'static str, pub word: &'static str }
pub const OTHERS: [Other; 2] = [Other { end: "f3d", whole: "f3z", name: "Fusion 360", word: "fusion" }, Other { end: "sldprt", whole: "sldasm", name: "SolidWorks", word: "solidworks" }];
impl Other {
    /// What comes along in a file that is written for it.
    pub fn keeps(self) -> &'static str {
        match self.word {
            "fusion" => "Plain extrudes stay steps if the part has nothing else. Any other part comes as one exact shape, after its sketches.",
            _ => "A single plain extrude stays a step. Any other part comes as one exact shape, after its sketches.",
        }
    }
    pub fn untried(self) -> String { format!("Not tried in {} itself yet. Send a STEP file along.", self.name) }
}
pub fn other(end: &str) -> Option<Other> { OTHERS.into_iter().find(|o| o.end == end || o.whole == end) }

/// A file that is being read.
pub struct Coming { no: u64, name: String, since: f64, pub at: usize, of: usize, step: String, shown: bool, /** The shapes alone, until they are shown. */ first: Option<Project>, /** Held while they are shown and the steps are still worked out. */ behind: Option<std::sync::Arc<()>> }
/// What became of the steps of a file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Came { pub name: String, pub steps: Vec<(Fate, String, String)>, /** The design each of the steps belongs to, if there are several. */ pub of: Vec<String>, pub notes: Vec<String>, pub exact: bool, pub short: String }
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fate { Same, Unsure, Partly, Piece, Solid, Behind, Left, Lost }
impl Fate {
    fn of(s: &str) -> Option<Self> { Some(match s { "same" => Self::Same, "unsure" => Self::Unsure, "partly" => Self::Partly, "piece" => Self::Piece, "solid" => Self::Solid, "behind" => Self::Behind, "left" => Self::Left, "lost" => Self::Lost, _ => return None }) }
    /// What a heading says about all steps it happened to, and how much it matters.
    fn words(self) -> (Mood, &'static str) {
        match self {
            Self::Lost => (Mood::Bad, "Missing"),
            Self::Piece => (Mood::Plain, "Came as a finished piece: the steps before it can still be edited"),
            Self::Solid => (Mood::Warn, "Came as a finished shape, without numbers"),
            Self::Behind => (Mood::Plain, "Only to look at: the finished shape after it counts"),
            Self::Unsure => (Mood::Warn, "Can be edited, but could not be compared"),
            Self::Partly => (Mood::Warn, "There, with something missing"),
            Self::Left => (Mood::Plain, "Not needed here"),
            Self::Same => (Mood::Good, "The same"),
        }
    }
}
impl Came {
    /// Whether somebody has to know before going on.
    fn grave(&self) -> bool { !self.exact || self.steps.iter().any(|s| matches!(s.0, Fate::Solid | Fate::Lost)) }
    fn hear(&mut self, w: &[&str]) {
        match w {
            ["step", fate, name, why, of @ ..] => if let Some(f) = Fate::of(fate) { self.steps.push((f, (*name).into(), (*why).into())); self.of.push(of.concat()); },
            ["note", n] => self.notes.push((*n).into()),
            ["done", exact, s] => { self.exact = *exact == "yes"; self.short = (*s).into(); }
            _ => {}
        }
    }
}

/// Where the program is: beside this one, or where a package puts it.
pub fn program() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("CAD_EXCHANGE") { return Some(p.into()); }
    let file = format!("{PROGRAM}{}", std::env::consts::EXE_SUFFIX);
    let me = std::env::current_exe().ok()?;
    let dir = me.parent().unwrap_or(Path::new("."));
    [dir.join(&file), dir.join("../lib/cad-app").join(&file)].into_iter().find(|p| p.is_file())
}
/// What both ways need: the other program, and a folder for what goes between.
#[derive(Clone)]
struct Beside { program: Option<PathBuf>, data: PathBuf }
fn start(b: &Beside, a: &[&std::ffi::OsStr]) -> Result<Child, String> {
    let p = b.program.as_ref().filter(|p| p.is_file()).ok_or_else(|| format!("the program {PROGRAM} is missing, which belongs beside this one"))?;
    let mut c = Command::new(p);
    c.args(a).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    // no black window beside ours
    #[cfg(windows)] { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000); }
    c.spawn().map_err(|e| e.to_string())
}
/// A place for what goes from one program to the other. It is gone when nobody needs it any more.
struct Between(PathBuf);
impl Between {
    fn new(data: &Path) -> Result<Self, String> {
        static N: AtomicU64 = AtomicU64::new(0);
        let dir = data.join("between");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        Ok(Self(dir.join(format!("{}-{}.{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed), crate::files::END))))
    }
}
impl Between { /** Where the shapes alone come. */ fn first(&self) -> PathBuf { let mut p = self.0.clone().into_os_string(); p.push(".first"); p.into() } }
impl Drop for Between { fn drop(&mut self) { for p in [self.first(), std::mem::take(&mut self.0)] { let _ = std::fs::remove_file(p); } } }

/// The other program at work.
struct Reader { child: Child, out: BufReader<ChildStdout>, made: Between, came: Came }
impl Drop for Reader { fn drop(&mut self) { let _ = self.child.kill(); let _ = self.child.wait(); } }
enum News { At(usize, usize, String), Alive, First(Project), End(Result<Project, String>) }
impl Reader {
    fn new(p: &Path, name: &str, b: &Beside) -> Result<Self, String> {
        let made = Between::new(&b.data)?;
        let mut child = start(b, &["open".as_ref(), p.as_os_str(), made.0.as_os_str()])?;
        let out = BufReader::new(child.stdout.take().ok_or("it does not talk")?);
        Ok(Self { child, out, made, came: Came { name: name.into(), ..Came::default() } })
    }
    /// Waits for the next thing the window should know.
    fn next(&mut self) -> News {
        let mut l = String::new();
        loop {
            l.clear();
            match self.out.read_line(&mut l) { Ok(0) | Err(_) => return News::End(self.end()), Ok(_) => {} }
            let w: Vec<&str> = l.trim_end_matches(['\n', '\r']).split('\t').collect();
            match w[..] {
                ["alive"] => return News::Alive,
                ["first", ..] => if let Some(p) = std::fs::read_to_string(self.made.first()).ok().and_then(|t| Project::read(&t).ok()) { return News::First(p); },
                ["at", i, n, step] => return News::At(i.parse().unwrap_or(0), n.parse().unwrap_or(0), step.into()),
                _ => self.came.hear(&w),
            }
        }
    }
    fn end(&mut self) -> Result<Project, String> {
        let s = self.child.wait().map_err(|e| e.to_string())?;
        if !s.success() { return Err(complaint(&mut self.child)); }
        std::fs::read_to_string(&self.made.0).map_err(|e| e.to_string()).and_then(|t| Project::read(&t))
    }
}
/// What a program said before it gave up. Of many lines, the last one counts.
fn complaint(c: &mut Child) -> String {
    let mut s = String::new();
    if let Some(e) = c.stderr.take() { let _ = e.take(1 << 16).read_to_string(&mut s); }
    s.lines().rev().find(|l| !l.trim().is_empty()).map_or_else(|| "something in it is not understood".into(), |l| l.trim().trim_end_matches('.').to_string())
}

/// Writes a part as a file of another program. Gives back what there is to say about it.
fn write(o: Other, part: Part, to: &Path, b: &Beside) -> Result<Came, String> {
    let between = Between::new(&b.data)?;
    let mut p = Project::new(&part.name);
    p.add(What::Part(part));
    app_doc::file::replace(&between.0, p.write().as_bytes())?;
    let mut c = start(b, &["save".as_ref(), o.word.as_ref(), between.0.as_os_str(), to.as_os_str()])?;
    let mut came = Came::default();
    if let Some(out) = c.stdout.take() { for l in BufReader::new(out).lines().map_while(Result::ok) { came.hear(&l.split('\t').collect::<Vec<_>>()); } }
    if !c.wait().map_err(|e| e.to_string())?.success() { return Err(complaint(&mut c)); }
    Ok(came)
}

impl App {
    fn beside(&self) -> Beside { Beside { program: self.helper.clone(), data: self.homes.data.clone() } }
    /// Reads a file of another program into a project of its own. The file itself stays as it is.
    pub fn bring_foreign(&mut self, p: PathBuf) {
        static N: AtomicU64 = AtomicU64::new(1);
        let name = p.file_name().map_or(String::new(), |s| s.to_string_lossy().into_owned());
        let no = N.fetch_add(1, Ordering::Relaxed);
        self.coming = Some(Coming { no, name: name.clone(), since: self.clock, at: 0, of: 0, step: String::new(), shown: false, first: None, behind: None });
        let b = self.beside();
        self.worker.later(move |_| { let r = Reader::new(&p, &name, &b); move |a: &mut App| match r { Ok(r) => a.listen(no, r), Err(e) => { a.coming = None; a.tell(&format!("{name} cannot be opened: {e}"), None); } } });
    }
    /// Waits beside the window for the next news.
    fn listen(&mut self, no: u64, mut r: Reader) { self.worker.later(move |_| { let n = r.next(); move |a: &mut App| a.heard(no, r, n) }); }
    fn heard(&mut self, no: u64, r: Reader, n: News) {
        // another file was opened meanwhile, or the window about it was closed: dropping the reader ends the other program
        let Some(c) = self.coming.as_mut().filter(|c| c.no == no) else { return };
        if c.shown && !matches!(self.sheet, Some(Sheet::Coming)) { self.stop_coming(); return; }
        let seen = c.behind.is_some();
        if seen && self.file.glance != Some(no) { self.coming = None; return; }
        match n {
            News::Alive => {}
            News::First(p) => c.first = Some(p),
            News::At(i, n, step) => (c.at, c.of, c.step) = (i, n, step),
            News::End(q) => {
                if c.shown { self.sheet = None; }
                self.coming = None;
                let came = r.came.clone();
                if seen { self.steps_there(no, q, came); return; }
                match q { Ok(q) => self.arrived(q, came), Err(e) => self.tell(&format!("{} cannot be opened: {e}", came.name), None) }
                return;
            }
        }
        // what is there after a moment anyway comes all at once. In an assembly the parts are put in when they are complete
        if self.clock - c.since > PATIENCE && (self.sheet.is_none() || c.shown) && self.here_is_no_assembly() && let Some(p) = self.coming.as_mut().and_then(|c| c.first.take()) { self.glance(no, p); }
        let Some(c) = &mut self.coming else { return };
        // a question or a window that is open comes first
        if !c.shown && c.behind.is_none() && self.clock - c.since > PATIENCE && self.sheet.is_none() { c.shown = true; self.sheet = Some(Sheet::Coming); }
        self.listen(no, r);
    }
    pub fn stop_coming(&mut self) {
        let Some(c) = self.coming.take() else { return };
        if matches!(self.sheet, Some(Sheet::Coming)) { self.sheet = None; }
        self.tell(&format!("{} was not opened", c.name), None);
    }
    fn arrived(&mut self, q: Project, came: Came) {
        // opened in an assembly it goes into that: as one assembly, if it is one, else each of its parts
        if self.asm().is_some() { self.arrive_in(q); self.file.touch(self.clock); self.tell(&came.short.clone(), None); self.came = Some(came); return; }
        self.take_project(q, None);
        self.file.touch(self.clock);
        self.tell_came(came);
    }
    fn here_is_no_assembly(&self) -> bool { self.asm().is_none() }
    /// Shows the shapes of a file while its steps are still worked out.
    fn glance(&mut self, no: u64, p: Project) {
        self.take_project(p, None);
        self.file.glance = Some(no);
        let Some(name) = self.coming.as_ref().map(|c| c.name.clone()) else { return };
        let hold = self.long(format!("Working out the steps of {name}"));
        if let Some(c) = &mut self.coming { if c.shown { self.sheet = None; } (c.shown, c.behind) = (false, Some(hold)); }
        self.tell("The shapes are here. Their steps follow by themselves", None);
    }
    /// The steps are there for shapes that are already shown.
    fn steps_there(&mut self, no: u64, q: Result<Project, String>, came: Came) {
        if self.file.glance != Some(no) { return; }
        // a tool or a question that is open comes first
        if self.sheet.is_some() || self.works.iter().any(|w| w.holds()) {
            self.worker.quiet(move || { std::thread::sleep(std::time::Duration::from_millis(250)); move |a: &mut App| a.steps_there(no, q, came) });
            return;
        }
        self.file.glance = None;
        let q = match q { Ok(q) => q, Err(e) => { self.file.touch(self.clock); self.tell(&format!("{} came as finished shapes. Its steps cannot be read: {e}", came.name), None); return; } };
        if self.file.fresh() {
            if let Err(q) = self.refine(q) {
                let view = self.work().map(|w| (w.scene.cam.clone(), w.own_view));
                self.take_project(q, None);
                if let (Some((cam, false)), Some(w)) = (view, self.work_mut()) { (w.scene.cam, w.own_view, w.moved) = (cam, false, true); }
            }
            self.file.touch(self.clock);
            self.tell_came(came);
            return;
        }
        let (title, both) = (format!("The steps of {} are ready", came.name), std::rc::Rc::new((q, came)));
        let open = act(move |a| { a.sheet = None; a.take_project(both.0.clone(), None); a.file.touch(a.clock); a.tell_came(both.1.clone()); });
        self.sheet = Some(Sheet::Ask(Ask { title, text: "You have changed the shapes meanwhile. Your version stays among the projects if you open the one with the steps.".into(), ways: vec![("Keep mine".into(), Look::Plain, nothing()), ("Open with steps".into(), Look::Main, open)] }));
    }
    /// Puts a project in the place of the open one, where it is the same but for how its parts are made. What is open stays open, the
    /// view stays, and each part shows its old shape until the new one is built.
    fn refine(&mut self, q: Project) -> Result<(), Project> {
        let same = |w: &crate::work::Work| q.items.iter().any(|i| i.id == w.id && match (&i.what, &w.asm) { (What::Part(p), None) => p.name == w.part.name, (What::Assembly(d), Some(a)) => d.name == a.doc.name, _ => false });
        if !self.works.iter().all(same) { return Err(q); }
        let t = self.t;
        self.file.last = q.last;
        for i in q.items {
            let old = self.works.iter_mut().find(|w| w.id == i.id);
            match (i.what, old) {
                (What::Part(p), Some(w)) => if w.part != p { (w.part, w.past, w.hot) = (p, Default::default(), None); w.sel.clear(); w.changed(); },
                (What::Assembly(d), Some(w)) => if w.asm.as_ref().is_some_and(|a| a.doc != d) { w.asm = Some(Box::new(crate::asm::Asm::opened(d))); w.past = Default::default(); w.changed(); },
                (What::Part(p), None) => { let mut w = crate::work::Work::new(i.id, p); w.dress(t); self.works.push(w); }
                (What::Assembly(d), None) => { let mut w = crate::work::Work::new(i.id, Part::new(&d.name)); w.asm = Some(Box::new(crate::asm::Asm::opened(d))); w.planes.clear(); w.dress(t); self.works.push(w); }
            }
        }
        if self.asm().is_some() { self.asm_again(true); } else if self.work().is_some_and(|w| w.asked != w.no) { self.ask(false); }
        self.dirty = true;
        Ok(())
    }
    fn tell_came(&mut self, came: Came) {
        let (grave, more) = (came.grave(), came.steps.iter().any(|s| s.0 != Fate::Same) || !came.notes.is_empty());
        let say = came.short.clone();
        self.came = Some(came);
        if grave && self.sheet.is_none() { self.sheet = Some(Sheet::Came); } else { self.tell(&say, more.then(|| ("Show the steps", act(|a| a.show_came())))); }
    }
    pub fn show_came(&mut self) { if self.came.is_some() { self.sheet = Some(Sheet::Came); self.dirty = true; } else { self.tell("No file from Fusion 360 or SolidWorks was opened since the start", None); } }

    /// Writes the part for another program, beside the window.
    pub fn send_foreign(&mut self, o: Other, part: Part, p: PathBuf) {
        let name = p.file_name().map_or(String::new(), |s| s.to_string_lossy().into_owned());
        let hold = self.long(format!("Writing {name}"));
        let b = self.beside();
        self.worker.later(move |_| {
            let r = write(o, part, &p, &b);
            move |a: &mut App| match (r, drop(hold)).0 {
                Err(e) => a.tell(&format!("{name} could not be written: {e}"), None),
                Ok(c) => {
                    let show = act(move |a| a.show_file(&p));
                    // what did not come along has to be read, so it does not go away by itself
                    if c.notes.is_empty() || a.sheet.is_some() { a.tell(&format!("{name} is saved. {}", c.short), Some(("Show it", show))); }
                    else { a.say = None; a.sheet = Some(Sheet::Ask(Ask { title: format!("{name} is saved"), text: format!("{} {}", c.short, c.notes.join(" ")), ways: vec![("Show it".into(), Look::Plain, show), ("Good".into(), Look::Main, nothing())] })); }
                }
            }
        });
    }
}

/// How far it is.
pub fn coming(v: &V<'_>) -> Vec<El> {
    let (a, t) = (v.a, v.t);
    let Some(c) = &a.coming else { return vec![] };
    let part = (c.of > 1).then(|| c.at.saturating_sub(1) as f32 / c.of as f32);
    let (say, n) = if c.of > 0 { (c.step.clone(), format!("{} of {}", c.at, c.of)) } else { ("Taking the file apart".into(), String::new()) };
    let bar = crate::going::line_of(a, t, part, true);
    let n = [Some(n).filter(|n| !n.is_empty()), crate::going::took(a.been("coming"))].into_iter().flatten().collect::<Vec<_>>().join(", ");
    let words = row().gap(12.0).kid(line(say, body(), t.ink).grow(1.0)).kid(line(n, body(), t.ink2).shrink(0.0));
    over(v, 440.0, &format!("Opening {}", c.name), col().pads(0.0, 24.0, 20.0, 24.0).gap(10.0).kid(words).kid(bar).kid(para("Every step is built here and compared with the shape in the file.", size(14.0), t.ink3))
        .kid(row().justify(Put::End).margin(8.0, 0.0, 0.0, 0.0).kid(btn(t, None, "Stop", Look::Plain, act(|a| a.stop_coming())))))
}

/// What became of the steps, the ones that matter first.
pub fn came(v: &V<'_>) -> Vec<El> {
    let (a, t) = (v.a, v.t);
    let Some(c) = &a.came else { return vec![] };
    let mut list = col().scroll().pads(0.0, 24.0, 12.0, 24.0);
    for n in &c.notes { list = list.kid(para(n.clone(), body(), t.ink2).margin(0.0, 0.0, 8.0, 0.0)); }
    for f in [Fate::Lost, Fate::Solid, Fate::Piece, Fate::Behind, Fate::Unsure, Fate::Partly, Fate::Left] {
        let of: Vec<_> = c.steps.iter().zip(&c.of).filter(|s| s.0.0 == f).collect();
        if of.is_empty() { continue; }
        let (mood, words) = f.words();
        list = list.kid(row().min_h(34.0).gap(9.0).margin(6.0, 0.0, 0.0, 0.0).kid(sign(t, mood)).kid(line(words, bold(), t.ink).grow(1.0)).kid(line(of.len().to_string(), body(), t.ink2).shrink(0.0)));
        // why, once for all steps of a design with the same reason
        let mut whys: Vec<((&str, &str), Vec<&str>)> = vec![];
        for (s, of) in of { match whys.iter_mut().find(|w| w.0 == (of.as_str(), s.2.as_str())) { Some(w) => w.1.push(&s.1), None => whys.push(((of, &s.2), vec![&s.1])) } }
        let mut last = "";
        for ((of, why), names) in whys {
            if of != last { list = list.kid(col().pads(2.0, 0.0, 2.0, 27.0).kid(para(of, bold(), t.ink2))); }
            last = of;
            list = list.kid(col().pads(2.0, 0.0, 8.0, 27.0).kid(para(names.join(", "), body(), t.ink)).when(!why.is_empty(), |e| e.kid(para(why, size(14.0), t.ink2)))); }
    }
    let foot = row().shrink(0.0).pads(12.0, 24.0, 16.0, 24.0).gap(10.0).line_top(t.line2).kid(line("The file itself was not changed", size(14.0), t.ink3).grow(1.0)).kid(btn(t, None, "Good", Look::Main, act(|a| a.sheet = None)).min_w(96.0));
    over(v, 620.0, &format!("What became of {}", c.name), col().shrink(1.0).kid(para(c.short.clone(), body(), t.ink).margin(0.0, 24.0, 12.0, 24.0)).kid(list).kid(foot))
}


#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn it_understands_what_the_other_program_says() {
        let mut c = Came::default();
        for l in ["step\tsame\tExtrude1\t", "step\tleft\tPoint1\tNot needed", "note\tOne surface was left out.", "nonsense", "done\tyes\tAll 1 step can be edited."] { c.hear(&l.split('\t').collect::<Vec<_>>()); }
        assert_eq!((c.steps.len(), c.notes.len(), c.exact, c.grave()), (2, 1, true, false));
        c.hear(&["step", "solid", "Coil1", "No match"]);
        assert!(c.grave());
        c.steps.pop();
        c.of.pop();
        c.hear(&["step", "behind", "Sketch1", "", "Screw"]);
        assert_eq!((c.of.last().unwrap().as_str(), c.of.len(), c.grave()), ("Screw", c.steps.len(), false));
        c.hear(&["done", "no", ""]);
        assert!(c.grave());
    }
    #[test]
    fn what_goes_between_is_cleared_away() {
        let d = std::env::temp_dir().join(format!("cad-foreign-{}", std::process::id()));
        let (a, b) = (Between::new(&d).unwrap(), Between::new(&d).unwrap());
        assert!(a.0 != b.0);
        std::fs::write(&b.0, "x").unwrap();
        let p = b.0.clone();
        drop(b);
        assert!(!p.exists());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
