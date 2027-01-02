//! The part as a script beside the stage, and the line below it: what is typed there, what could follow, and what came of it.
use ecad_say::{Said, say};
use crate::app::App;
use crate::kit::*;
use crate::num::N;
use crate::work::{Picked, Sel, Work};
use app_doc::pic::Pic;
use app_doc::reel::Scene;
use app_doc::steps::Pick;
use app_doc::{Part, sums};
use app_engine::script::{Bit, Fact, Of, Said as Made, Script, amiss, ask, ask_in, checked, read, write, write_named};
use app_engine::{Engine, Order};
use app_film::{Change, Studio, is_word};
use app_ui::el::key;
use kern_math::Vec2;
use kern_occt::Occt;
use kern_occt::show::Sits;
use kern_script::{Options, Runner};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

/// What a typed line came to.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer { /** It is being worked out. */ Wait, Good(Said), Bad(Said) }
#[derive(Clone, Debug)]
pub struct Told { pub ask: String, pub is: Answer, no: u64 }

/// The script of a part as far as it has been written.
#[derive(Default)]
pub struct Code {
    pub text: Option<Arc<Script>>,
    /// The state of the document it was asked for last.
    asked: u64,
    /// Long bits that are unfolded: the line, and which bit of it.
    pub wide: HashSet<(usize, usize)>,
    pub told: Vec<Told>,
    count: u64,
    /// The step that was picked at the last look; its line is brought into view when that changes.
    seen: Option<u32>,
    /// A line to try, which works with this very part.
    pub like: String,
}

/// The line that is being typed. It stays the same whichever part is open.
#[derive(Default)]
pub struct Typed {
    pub now: String,
    past: Vec<String>, at: usize,
    /// What stood there before going back through the earlier ones.
    kept: String,
    /// Answers of the language itself come from here. It keeps what it has worked out once.
    run: Arc<Mutex<Option<Runner<Occt>>>>,
}

/// Something that could be typed next: the whole line with it, the word, and what it is.
pub struct Next { pub line: String, pub word: String, pub say: Said }

/// What a call wants, for the first part of a line. `b` stands for the body.
const CALLS: [(&str, &str, Said); 23] = [
    ("b.fillet", "(", say!("radius, which edges")), ("b.chamfer", "(", say!("size, which edges")), ("b.hole", "(", say!("width, at=[x,y], depth=, cbore=[wide,deep]")), ("b.shell", "(", say!("wall, open faces")), ("b.draft", "(", say!("degrees, which faces")),
    ("b.volume", "", say!("how much material")), ("b.size", "", say!("width, depth, height")), ("b.center", "", say!("centre of mass")), ("b.area", "", say!("surface")), ("b.edges", "(", say!("which edges")), ("b.faces", "(", say!("which faces")), ("b.at", "(", say!("x,y,z  moves it")), ("b.rotate", "(", say!("Z,90  turns it")),
    ("b+=box", "(", Said::same("w,d,h).at(x,y,z)")), ("b+=cylinder", "(", Said::same("d=,h=).at(x,y,z)")), ("b+=rect", "(", Said::same("w,h,r=).extrude(h).at(x,y,z)")), ("b+=b.mirror", "(", say!("X  and its mirror image")), ("b+=sphere", "(", Said::same("d=).at(x,y,z)")),
    ("b-=box", "(", Said::same("w,d,h).at(x,y,z)")), ("b-=cylinder", "(", Said::same("d=,h=).at(x,y,z)")), ("b-=circle", "(", Said::same("d=).extrude(depth).at(x,y,z)")), ("b-=slot", "(", Said::same("w,h).extrude(depth).at(x,y,z)")), ("dist", "(", say!("a,b  how far apart")),
];
/// Words that choose edges or faces, for the middle of a line.
const CHOICE: [(&str, Said); 17] = [("top", say!("at the top")), ("bottom", say!("at the bottom")), ("left", say!("on the left")), ("right", say!("on the right")), ("front", say!("in front")), ("back", say!("at the back")), ("X", say!("along X")), ("Y", say!("along Y")), ("Z", say!("along Z")), ("circle", say!("round edges")), ("line", say!("straight edges")), ("convex", say!("outside corners")), ("concave", say!("inside corners")), ("inner", say!("around a hole")), ("outer", say!("on the outline")), ("new", say!("of the last step")), ("near", say!("(x,y,z) the closest one"))];

pub fn answer(f: Fact) -> Said {
    let row = |v: kern_math::Vec3| format!("[{}, {}, {}]", fmt(v.x, 3), fmt(v.y, 3), fmt(v.z, 3));
    match f {
        Fact::Volume(v) => say!("{} mm³", wide(v)), Fact::Area(v) => say!("{} mm²", wide(v)), Fact::Center(p) | Fact::Size(p) => Said::name(row(p)), Fact::Box(b) => say!("{} to {}", row(b.min), row(b.max)),
        Fact::Solids(n) => say!("{n} body|{n} bodies"), Fact::Valid(true) => say!("Yes, it is sound"), Fact::Valid(false) => say!("No, the kernel finds faults in it"), Fact::Number(v) => Said::measure(fmt(v, 4)),
    }
}

/// What a line does to a part, worked out beside the window.
enum Got { Part { part: Box<Part>, made: Vec<u32>, say: Said }, Picks { on: Vec<Pick>, say: Said }, /** Pictures and films; what they were before comes with it. */ Pics { was: Box<Pic>, now: Box<Change> }, Words(Said) }
/// What was wrong with a word, and what to do about it, as two sentences.
fn two((what, fix): app_film::words::Wrong) -> Said { what.sentence().then(fix.sentence(), " ") }
/// What a line needs to know about the page for pictures: the scenes of the film, and the bodies that can be seen.
struct Stage { scenes: Vec<Scene>, shown: Vec<app_doc::Body>, /** Of the project, for pictures of labels. */ folder: Option<std::path::PathBuf> }
fn work_out(eng: &Engine, part: &Part, line: &str, run: &Mutex<Option<Runner<Occt>>>, stage: Option<Stage>) -> Result<Got, Said> {
    let how = Order::default();
    let built = eng.build(part, &how).ok_or(say!("It was stopped"))?;
    let broken = say!("The last question went wrong. Start the app again to ask another one.");
    if let Some(g) = stage {
        let s = write_named(eng, part, &built);
        let mut said = Studio::over(&part.pic, &g.scenes).beside(g.folder.as_deref());
        let mut r = run.lock().map_err(|_| broken)?;
        // a word of its own says what was wrong in every language, the script only in English
        let asked = ask_in(r.get_or_insert_with(|| Runner::with_cache(Occt, 256 << 20)), Some(&mut said), &s, line, &Options::default());
        if let Err(e) = asked { return Err(said.wrong.take().map_or(Said::from(e), two)); }
        let now = said.change(&s.holds, &g.shown).map_err(two)?;
        return Ok(Got::Pics { was: Box::new(part.pic.clone()), now: Box::new(now) });
    }
    Ok(match read(eng, part, &built, &write(eng, part, &built), line)? {
        Made::Part { part: new, made, on, say } => {
            let mut say = say;
            let others = checked(eng, &new, &made, &on, &how).ok_or(say!("It was stopped"))??;
            // a shape joins and cuts everything it meets
            let l: Vec<String> = others.iter().map(|b| name_of(part, *b)).collect();
            if !l.is_empty() { say += say!(", also on {}", l.join(", ")); }
            Got::Part { part: new, made, say }
        }
        Made::Picks { on, say } => Got::Picks { on, say },
        Made::Fact(f) => Got::Words(answer(f)),
        Made::Ask => { let mut r = run.lock().map_err(|_| broken)?; Got::Words(ask(r.get_or_insert_with(|| Runner::with_cache(Occt, 256 << 20)), eng, part, &built, line, &Options::default())?.into()) }
    })
}
fn name_of(part: &Part, b: app_doc::Body) -> String { let l = part.look(b).name; if l.is_empty() { part.step(b.step).map_or("another body".into(), |s| s.name.clone()) } else { l } }

/// The word that is being typed at the end of a line, and whether that is inside of a call that chooses something.
fn end_of(line: &str) -> (usize, bool) {
    let (mut open, mut quote): (Vec<usize>, Option<usize>) = (vec![], None);
    for (i, c) in line.char_indices() { match c { '"' => quote = if quote.is_some() { None } else { Some(i) }, '(' | '[' if quote.is_none() => open.push(i), ')' | ']' if quote.is_none() => { open.pop(); } _ => {} } }
    let chooses = open.last().is_some_and(|i| [".fillet", ".chamfer", ".edges", ".faces", ".shell", ".draft"].iter().any(|w| line[..*i].ends_with(w)) || line[..*i].ends_with(".hole") && line.trim_end_matches(|c: char| c.is_alphanumeric() || c == '"').ends_with("on="));
    let from = quote.unwrap_or_else(|| line.char_indices().rev().take_while(|(_, c)| c.is_alphanumeric() || *c == '_').last().map_or(line.len(), |x| x.0));
    (from, chooses)
}

impl Work {
    /// What the script calls the body that is meant first.
    pub fn main_body(&self) -> &str { self.code.text.as_ref().and_then(|s| s.out.first()).map_or("b", String::as_str) }
    /// A small hole through a free place on top of the part, at whole millimetres, or what else can be done to it.
    fn example(&self) -> String {
        let Some(b) = self.code.text.as_ref().and_then(|s| s.out.first()) else { return "b=box(40,30,10)".into() };
        let names = self.code.text.as_ref().and_then(|s| s.holds.iter().find(|h| h.0 == *b)).map(|h| &h.1[..]).unwrap_or_default();
        let Some(s) = self.shown.iter().find(|s| names.contains(&s.solid.id)) else { return format!("{b}.size") };
        let top = s.seen.mesh.bounds.max.z;
        let free = || {
            let i = s.seen.faces.iter().position(|f| matches!(f.sits, Sits::Plane { .. }) && f.out.z > 0.999 && (f.spot.z - top).abs() < 1e-3)?;
            let mut l: Vec<[Vec2; 3]> = s.seen.mesh.triangles_of(i as u32).map(|t| t.map(|p| Vec2::new(p.x, p.y))).collect();
            let turn = |t: &[Vec2; 3]| (t[1] - t[0]).cross(t[2] - t[0]);
            l.sort_by(|a, b| turn(b).abs().total_cmp(&turn(a).abs()));
            let on = |p: Vec2| l.iter().any(|t| { let k = turn(t).signum(); (0..3).all(|i| k * (t[(i + 1) % 3] - t[i]).cross(p - t[i]) >= 0.0) });
            // the middles of the largest pieces of the face, with room around the hole
            let spots = l.iter().take(12).map(|t| (t[0] + t[1] + t[2]) / 3.0).map(|p| Vec2::new(p.x.round(), p.y.round()));
            spots.into_iter().find(|p| (0..12).map(|k| k as f64 * std::f64::consts::TAU / 12.0).all(|a| on(*p + Vec2::new(a.cos(), a.sin()) * 3.0)))
        };
        if let Some(p) = free() { return format!("{b}.hole(3,at=[{},{}])", p.x + 0.0, p.y + 0.0); }
        let edge = s.seen.mesh.edges.iter().any(|e| e.sharp && e.pts.iter().all(|p| (p.z - top).abs() < 1e-3));
        if edge { format!("{b}.fillet(0.5,top)") } else { format!("{b}.size") }
    }
    /// The first line of a step.
    pub fn line_of(&self, step: u32) -> Option<usize> { self.code.text.as_ref()?.lines.iter().position(|l| l.of == Of::Step(step)) }
}

impl App {
    /// The list of steps shows as a script, or on the page for pictures what is chosen there.
    pub fn as_script(&self) -> bool { self.page().map_or(self.script && self.paper().is_none(), |p| p.script) && self.work().is_some_and(|w| !w.drawing()) }
    /// How wide the panel on the left is.
    pub fn left_wide(&self) -> f32 { if !self.as_script() { crate::app::LEFT } else if self.size.x < 1290.0 { 372.0 } else { 452.0 } }
    pub fn show_script(&mut self, on: bool) {
        if let Some(p) = self.here.and_then(|h| self.page.as_mut().filter(|p| p.work == h)) { p.script = on; if on { p.guide = None; self.left = true; } self.sized(); return; }
        (self.script, self.left) = (on, true);
        if self.here.is_none() { self.script = false; self.tell(say!("Open a part first"), None); return; }
        if self.asm().is_some() { self.script = false; self.tell(say!("An assembly has no script of its own. Double-click a part to see its script, or write the whole as a PartScript with join(...)"), None); return; }
        if on { self.leave_open(); }
        if let Some(w) = self.work_mut() { w.code.seen = None; }
        self.sized();
    }

    /// Has the script written again when the part is built anew, and keeps the line of what is picked in view.
    pub fn script_tick(&mut self) {
        if !(self.left && self.as_script()) { return; }
        let Some(w) = self.work_mut() else { return };
        // while a tool is open its step changes with every move; the numbers in the lines follow by themselves
        if w.have == w.no && !w.quick && w.code.asked != w.have && !w.holds() && let Some(b) = w.built.clone() {
            w.code.asked = w.have;
            let (id, no, part) = (w.id, w.have, w.part.clone());
            self.worker.later(move |eng| {
                let s = Arc::new(write(eng, &part, &b));
                move |a: &mut App| {
                    let Some(w) = a.works.iter_mut().find(|w| w.id == id) else { return };
                    if w.code.asked != no { return; }
                    if w.code.text.as_ref().is_none_or(|t| t.lines.len() != s.lines.len()) { w.code.wide.clear(); w.code.seen = None; }
                    w.code.text = Some(s);
                    w.code.like = w.example();
                    a.dirty = true;
                }
            });
        }
        let Some(w) = self.work_mut() else { return };
        let now = w.one().and_then(|p| w.made_by(&p.what));
        if now != w.code.seen && w.code.text.is_some() {
            w.code.seen = now;
            if let Some(i) = now.and_then(|id| w.line_of(id)) { self.reveal = Some(key(("ln", i))); self.dirty = true; }
        }
    }

    // ---- the line that is typed ----
    pub fn run_line(&mut self, text: &str) {
        let q = text.trim().to_string();
        self.focus = Some(key("cmd"));
        self.typed.now.clear();
        self.dirty = true;
        if q.is_empty() { return; }
        if self.work().is_some_and(|w| w.holds()) { self.leave_tool(true); }
        if self.typed.past.last() != Some(&q) { self.typed.past.push(q.clone()); }
        self.typed.at = self.typed.past.len();
        // a word for pictures and films belongs on their page
        let film = is_word(&q);
        if film && self.work().is_some() && !self.film_page() { return; }
        let stage = film.then(|| Stage { scenes: self.reel_scenes(), shown: self.bodies_seen(), folder: self.file.path.as_ref().and_then(|p| p.parent()).map(Into::into) });
        let run = self.typed.run.clone();
        let Some(w) = self.work_mut() else { return };
        w.code.count += 1;
        let (id, no, n, part) = (w.id, w.no, w.code.count, w.part.clone());
        w.code.told.push(Told { ask: q.clone(), is: Answer::Wait, no: n });
        let many = w.code.told.len();
        if many > 40 { w.code.told.drain(..many - 40); }
        self.worker.later(move |eng| { let got = work_out(eng, &part, &q, &run, stage); move |a: &mut App| a.line_done(id, no, n, &q, got) });
    }
    fn line_done(&mut self, id: u32, no: u64, n: u64, line: &str, got: Result<Got, Said>) {
        self.dirty = true;
        let t = self.t;
        let here = self.here == Some(id);
        let Some(w) = self.works.iter_mut().find(|w| w.id == id) else { return };
        let is = match got {
            Ok(Got::Words(s)) => Answer::Good(s),
            Ok(Got::Picks { on, say }) => {
                w.sel = on.into_iter().map(|p| Picked { what: match p { Pick::Edge(e) => Sel::Edge(e), Pick::Face(f) => Sel::Face(f) }, at: None }).collect();
                w.paint(t, false);
                Answer::Good(say)
            }
            Ok(Got::Pics { was, .. }) if w.part.pic != *was || !here => Answer::Bad(say!("The picture has changed meanwhile. Press Enter once more.")),
            Ok(Got::Pics { now, .. }) => { let say = now.say.clone(); self.film_said(*now); Answer::Good(say) }
            Ok(Got::Part { .. }) if w.no != no || !here => Answer::Bad(say!("The part has changed meanwhile. Press Enter once more.")),
            Ok(Got::Part { part, made, say }) => {
                let r = self.edit(|p| { *p = *part; Ok(()) });
                if r.is_ok() && let Some(s) = made.last() { self.pick(Sel::Step(*s), false); }
                match r { Ok(()) => Answer::Good(say), Err(e) => Answer::Bad(e) }
            }
            Err(e) => Answer::Bad(e),
        };
        // what did not work comes back, all of it picked, to be put right or typed over
        if matches!(is, Answer::Bad(_)) && here && self.as_script() && self.typed.now.is_empty() { self.typed.now = line.into(); self.focus = Some(key("cmd")); }
        if let Some(q) = self.works.iter_mut().find(|w| w.id == id).and_then(|w| w.code.told.iter_mut().find(|q| q.no == n)) { q.is = is; }
    }

    /// Up and Down go through what was typed before, Tab takes the first proposal.
    pub fn line_key(&mut self, k: &str) -> bool {
        let q = &mut self.typed;
        match k {
            "Up" if q.at > 0 => { if q.at == q.past.len() { q.kept.clone_from(&q.now); } q.at -= 1; q.now.clone_from(&q.past[q.at]); }
            "Down" if q.at < q.past.len() => { q.at += 1; q.now = q.past.get(q.at).unwrap_or(&q.kept).clone(); }
            "Tab" => { let Some(n) = self.line_next().into_iter().next() else { return false }; self.typed.now = n.line; }
            _ => return true,
        }
        self.refill = true;
        self.dirty = true;
        true
    }
    /// Escape empties the line first, and then leaves it.
    pub fn line_escape(&mut self) { if !self.typed.now.is_empty() { self.typed.now.clear(); self.typed.at = self.typed.past.len(); self.focus = Some(key("cmd")); } self.dirty = true; }

    /// What could be typed next, at most five.
    pub fn line_next(&self) -> Vec<Next> {
        let Some(w) = self.work() else { return vec![] };
        let line = &self.typed.now;
        let v: String = line.chars().filter(|c| *c != ' ').collect();
        if v.is_empty() { return vec![]; }
        let b = w.main_body();
        let (from, chooses) = end_of(line);
        let word = &line[from..];
        let mut out = vec![];
        if chooses {
            let small = word.trim_start_matches('"').to_lowercase();
            if !word.is_empty() && word.starts_with(|c: char| c == '"' || c.is_alphabetic()) {
                // the words that choose, and the names of steps
                if !word.starts_with('"') { for (c, say) in CHOICE { if c.to_lowercase().starts_with(&small) && c != word { out.push(Next { line: format!("{}{c}", &line[..from]), word: c.into(), say }); } } }
                if let Some(s) = &w.code.text { for (id, c) in &s.calls { let bare = c.trim_matches('"'); if bare != small && bare.split([' ', '_']).any(|p| p.starts_with(&small)) || bare.starts_with(&small) && bare != small { let c = if c.starts_with('"') || !word.starts_with('"') { c.clone() } else { continue }; out.push(Next { line: format!("{}{c}", &line[..from]), word: c, say: w.part.step(*id).map_or(Said::default(), |s| Said::known(s.name.clone())) }); } } }
            }
            if !out.is_empty() { out.truncate(5); return out; }
        }
        let head = v.split('(').next().unwrap_or_default().to_string();
        let films = || app_film::words::help().into_iter().filter(|h| if v.contains('(') { h.0 == head && !v.ends_with(')') } else { h.0.starts_with(&v) })
            .map(|h| Next { line: if v.contains('(') { line.clone() } else { format!("{}(", h.0) }, word: format!("{}(", h.0), say: Said::name(if b == "b" { h.1.to_string() } else { h.1.strip_prefix('b').map_or(h.1.into(), |r| ecad_say::plain!("{b}{r}")) }).then(h.2, "  ") });
        if self.page().is_some() { out.extend(films()); }
        for (c, open, say) in CALLS {
            let c = if b == "b" { c.to_string() } else { c.replacen('b', b, 1).replace("=b.", &format!("={b}.")) };
            // once the call is open only that one is explained
            if if v.contains('(') { c == head && !v.ends_with(')') } else { c.starts_with(&v) } { out.push(Next { line: if v.contains('(') { line.clone() } else { format!("{c}{open}") }, word: format!("{c}{open}"), say }); }
        }
        if self.page().is_none() { out.extend(films()); }
        // numbers with a name
        if out.is_empty() && !word.is_empty() { for n in w.vals.names.keys() { if n.starts_with(word) && n != word { out.push(Next { line: format!("{}{n}", &line[..from]), word: n.clone(), say: w.vals.get(n).map_or(Said::default(), |v| Said::measure(fmt(v, 3))) }); } } }
        out.truncate(5);
        out
    }
    pub fn take_next(&mut self, line: &str) { self.typed.now = line.into(); self.focus = Some(key("cmd")); self.refill = true; self.dirty = true; }

    // ---- what a click on a line does ----
    pub fn line_menu(&mut self, i: usize, step: Option<u32>) {
        if let Some(id) = step { self.pick(Sel::Step(id), false); }
        let Some(s) = self.work().and_then(|w| w.code.text.clone()) else { return };
        let (one, all) = (s.lines.get(i).map_or(String::new(), |l| l.text()), s.text());
        let mut l = vec![];
        if let Some(id) = step { l.push(entry(Some("settings"), say!("Edit the step"), act(move |a| a.edit_step(id))).key("Enter")); }
        l.push(entry(Some("copy"), say!("Copy this line"), act(move |a| { a.clip = Some(one.clone()); a.tell(say!("The line is copied"), None); })));
        l.push(entry(Some("script"), say!("Copy the whole script"), act(move |a| { a.clip = Some(all.clone()); a.tell(say!("The script is copied. It runs in the kern program as well."), None); a.prove_script(); })));
        if let Some(id) = step { l.push(divider()); l.push(entry(Some("trash"), say!("Delete"), act(move |a| { a.pick(Sel::Step(id), false); a.delete_picked(); })).key("Del")); }
        self.open_here(l);
    }
    /// Runs the script that was copied, and says so if it does not make this part again.
    pub fn prove_script(&mut self) {
        let Some(w) = self.work() else { return };
        let (Some(s), Some(b)) = (w.code.text.clone(), w.built.clone()) else { return };
        if w.code.asked != w.have || w.have != w.no { return; }
        self.worker.later(move |_| { let odd = amiss(&s, &b, &Options::default()); move |a: &mut App| if let Some(odd) = odd { a.tell(odd, Some((say!("Export"), act(|a| a.open_export())))); } });
    }
    pub fn unfold(&mut self, i: usize, k: usize) { if let Some(w) = self.work_mut() && !w.code.wide.remove(&(i, k)) { w.code.wide.insert((i, k)); } self.dirty = true; }
}

/// How a number stands in the script: as the number it is now, or as the sum that it is.
pub fn number_text(bit: &Bit, v: f64) -> String { let Bit::Num { code, .. } = bit else { return String::new() }; if sums::plain(code) { app_engine::script::num(v) } else { code.clone() } }
pub fn number_of(bit: &Bit) -> Option<N> { if let Bit::Num { at, .. } = bit { Some(N::Doc(at.clone())) } else { None } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_end_of_a_line_is_found() {
        assert_eq!(end_of("b.fillet(1,to"), (11, true));
        assert_eq!(end_of("b.fillet(1,\"elb"), (11, true));
        assert_eq!(end_of("b.hole(5,on=fr"), (12, true));
        assert_eq!(end_of("b.hole(5,at=fr"), (12, false));
        assert_eq!(end_of("b.fil"), (2, false));
        assert_eq!(end_of("b.edges(top)."), (13, false));
    }
}
