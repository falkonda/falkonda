//! Tolerance stack-ups as words, as a table, and without a window.
use ecad_say::{Said, say};
use super::stack::{Answer, Line, Row, World, rule, want};
use super::stack_view::{most, of_many, says, size_of};
use crate::app::App;
use crate::kit::fmt;
use app_chain::Rule;
use app_doc::stack::{Lies, Made, Stack};
use std::path::PathBuf;

fn cell(s: &str) -> String { if s.contains([',', '"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.into() } }
fn plain(v: f64) -> String { let s = format!("{v:.6}"); let s = s.trim_end_matches('0').trim_end_matches('.'); if s == "-0" { "0".into() } else { s.into() } }
/// One line for each size, for a spreadsheet. With points in the numbers and commas between them.
pub fn csv(s: &Stack, a: &Answer, w: &World) -> String {
    let mut l = vec!["Part,Size,Nominal mm,Up mm,Down mm,Counts,Share %,Where the tolerance is from".to_string()];
    let mut put = |r: &Row, slope: String, share: String| l.push([cell(w.infos[r.unit].name.english()), r.what.to_string(), plain(r.size), plain(r.tol.up), plain(r.tol.lo), slope, share, cell(r.tol.why.english())].join(","));
    for q in &a.lines {
        match q {
            Line::Size(r) => put(r, plain(r.slope), plain((r.share * 1e3).round() / 10.0)),
            Line::Play { hole, pin, share, .. } => { put(hole, "play".into(), plain((share * 1e3).round() / 10.0)); put(pin, "play".into(), String::new()); }
            _ => {}
        }
    }
    l.push(String::new());
    let mut more = |n: &str, v: f64| l.push(format!("{n},,{}", plain(v)));
    more("Gap as drawn", a.chain.gap);
    more("Smallest", a.worst.0);
    more("Largest", a.worst.1);
    more("All but 3 of 1000 from", a.usual.0);
    more("All but 3 of 1000 to", a.usual.1);
    if let Some(v) = s.min { more("Has to be at least", v); }
    if let Some(v) = s.max { more("Has to be at most", v); }
    if s.min.is_some() || s.max.is_some() { more("Do not fit in a million", a.fails * 1e6); }
    l.join("\n") + "\n"
}
/// The same for people.
pub fn told(s: &Stack, a: &Answer, w: &World) -> String {
    let mm = |v: f64| fmt(v, 3);
    let n = |u: usize| w.infos[u].name.english();
    let mut l = vec![s.name.clone()];
    l.push(format!("  As drawn {} mm, smallest {} mm, largest {} mm, all but 3 of 1,000 from {} to {} mm", mm(a.chain.gap), mm(a.worst.0), mm(a.worst.1), mm(a.usual.0), mm(a.usual.1)));
    let w_ = want(s);
    if w_.min.is_some() || w_.max.is_some() {
        let may = match (s.min, s.max) { (Some(x), Some(y)) => format!("{} to {} mm", mm(x), mm(y)), (Some(x), None) => format!("at least {} mm", mm(x)), (None, Some(y)) => format!("at most {} mm", mm(y)), _ => String::new() };
        l.push(format!("  It may be {may}: {}", if a.fits && rule(s) == Rule::Always { "it always fits".to_string() } else { format!("{}{}", of_many(a.fails).english(), if a.fits { ", as many as allowed" } else { "" }) }));
    }
    if let Some(k) = most(a) { l.push(format!("  {} of {} matters most, {} %", size_of(&k.row).english(), n(k.row.unit), (k.row.share * 100.0).round())); }
    let size = |r: &Row| format!("{:<30} {:<24} {:<14} {}", n(r.unit), size_of(r).english(), says(r.tol.up, r.tol.lo, &r.tol.fit), r.tol.why.english());
    for q in &a.lines {
        l.push(match q {
            Line::Size(r) => format!("  {:>4} %  {}", fmt(r.share * 100.0, 1), size(r)),
            Line::Play { hole, pin, room, lies, share, .. } => format!("  {:>4} %  Play up to {} mm to each side{}\n          {}\n          {}", fmt(share * 100.0, 1), mm(room.max(0.0)), match lies { Lies::Any => "", Lies::Middle => ", in the middle", Lies::Wide => ", pushed so that the gap is larger", Lies::Tight => ", pushed so that the gap is smaller" }, size(hole), size(pin)),
            Line::Touch { a, b } => format!("          {} touches {}", n(a.0), n(b.0)),
            Line::Joint { gap, .. } => format!("          held by a joint{}", if gap.abs() > 1e-6 { format!(", {} mm", mm(*gap)) } else { String::new() }),
        });
    }
    if a.turns { l.push("  Joints turn when these sizes change, so it was worked out with them".into()); }
    if let Some(m) = a.mend.as_ref().filter(|m| !m.tighter.is_empty() && !m.fails) {
        l.push("  The cheapest way to make it fit:".into());
        for q in &m.tighter { if let Some(k) = a.keys.get(q.same) { l.push(format!("    {} of {}: {} instead of {}", size_of(&k.row).english(), n(k.row.unit), says(q.up, q.lo, ""), says(k.row.tol.up, k.row.tol.lo, &k.row.tol.fit))); } }
    } else if a.mend.as_ref().is_some_and(|m| m.fails) { l.push("  Tighter tolerances alone do not make it fit".into()); }
    l.join("\n")
}

impl App {
    pub fn stack_save(&mut self) {
        let (Some(s), Some(p)) = (self.stack_now(), self.stack()) else { return };
        let (Some(a), Some(w)) = (p.good(), &p.world) else { self.tell(say!("It is still being worked out"), None); return };
        let (words, name) = (csv(s, a, w), format!("{}.csv", crate::files::safe(&s.name)));
        crate::dialog::save(self, say!("Save the sizes"), Said::name(name), (say!("Table"), "csv"), move |a, path| match app_doc::file::replace(&path, words.as_bytes()) {
            Ok(()) => { let q = path.clone(); a.tell(say!("Saved in {}", crate::files::short(&path)), Some((say!("Show it"), crate::kit::act(move |a| a.show_file(&q))))); }
            Err(e) => a.tell(say!("It could not be saved: {e}"), None),
        });
    }
    /// All gaps that are watched, for scripts and for people who listen to them.
    pub fn stack_told(&self) -> Option<String> {
        let (a, p) = (self.asm()?, self.stack()?);
        let w = p.world.as_ref()?;
        Some(a.doc.stacks.list.iter().filter_map(|s| Some(match &p.answers.get(&s.id)?.1 { Ok(r) => told(s, r, w), Err(e) => format!("{}\n  {}", s.name, e.english()) })).collect::<Vec<_>>().join("\n\n"))
    }
}

const HELP: &str = "Says whether an assembly still fits when every part is a bit off, without a window: the smallest and the largest gap, how many of 1,000
do not fit, which size matters most, and the cheapest way out. It looks at the gaps that were picked in the window, with Tolerance stack-up.
The file is not changed.

  stack product.cad [--csv folder]

  --made usual|well|drifts|even   how sizes are spread, instead of what the file says
  --csv FOLDER                    a table for each gap, for a spreadsheet
  --assembly NAME                 which one, if there are several in the file. Without it, the one with gaps
It ends with an error if one of them does not fit, so that a script can stop there.";

/// `stack product.cad`, for scripts and for computers without a screen.
pub fn command(words: &[String]) -> Result<(), String> {
    use crate::{front::Front, set, shot};
    if words.iter().any(|w| w == "--help" || w == "-h") { println!("{HELP}"); return Ok(()); }
    let (mut file, mut which, mut out, mut made) = (None, None, None, None);
    let mut it = words.iter();
    while let Some(w) = it.next() {
        let mut next = |what: &str| it.next().filter(|n| !n.starts_with("--")).cloned().ok_or(format!("{w} wants {what} after it"));
        match w.as_str() {
            "--csv" => out = Some(PathBuf::from(next("a folder")?)),
            "--assembly" => which = Some(next("its name")?),
            "--made" => made = Some(match next("usual, well, drifts or even")?.as_str() { "usual" => Made::Usual, "well" => Made::Well, "drifts" => Made::Drifts, "even" => Made::Even, o => return Err(format!("{o} is not known here. It is usual, well, drifts or even")) }),
            _ if file.is_none() && !w.starts_with("--") => file = Some(std::path::absolute(w).unwrap_or_else(|_| w.into())),
            _ => return Err(format!("{w} is not known here.\n\n{HELP}")),
        }
    }
    let Some(file) = file else { return Err(HELP.into()) };
    if !file.is_file() { return Err(format!("There is no file {}", file.display())); }
    let homes = set::Homes::find();
    let mut f = Front::new(set::Settings::find(&homes), homes, Box::new(shot::Pocket::default()))?;
    f.app.only_looks = true;
    f.app.open_path(file.clone());
    let mut s = shot::Script::new(f, app_draw::Size { w: 1600, h: 940 }, 1.0, app_draw::Power::Thrifty);
    s.rest()?;
    let app = &mut s.f.app;
    let all: Vec<(u32, usize, String)> = app.works.iter().filter_map(|w| Some((w.id, w.asm.as_ref()?.doc.stacks.list.len(), w.part.name.clone()))).collect();
    let to = match &which { Some(n) => all.iter().find(|w| w.2 == *n), None => all.iter().max_by_key(|w| w.1) }.ok_or_else(|| which.as_ref().map_or_else(|| format!("There is no assembly in {}", file.display()), |n| format!("There is no assembly called {n} in {}", file.display())))?.clone();
    if to.1 == 0 { return Err(format!("No gap is watched in {}. Open it, click Tolerance stack-up and pick two faces.", to.2)); }
    app.go(Some(to.0));
    s.rest()?;
    s.f.app.open_stack();
    if let Some(m) = made { s.f.app.stack_edit(|q| { for s in &mut q.list { s.made = m.clone(); } true }); }
    s.rest()?;
    let app = &s.f.app;
    println!("{}", app.stack_told().unwrap_or_default());
    let (Some(a), Some(p)) = (app.asm(), app.stack()) else { return Err("It could not be worked out".into()) };
    let mut bad = vec![];
    for q in &a.doc.stacks.list {
        match p.answers.get(&q.id).map(|a| &a.1) {
            Some(Ok(r)) => {
                if (q.min.is_some() || q.max.is_some()) && !r.fits { bad.push(q.name.clone()); }
                if let (Some(d), Some(w)) = (&out, &p.world) {
                    std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
                    let path = d.join(format!("{} {}.csv", q.id, crate::files::safe(&q.name)));
                    app_doc::file::replace(&path, csv(q, r, w).as_bytes()).map_err(|e| format!("{}: {}", path.display(), e.english()))?;
                    println!("The sizes are in {}", path.display());
                }
            }
            _ => bad.push(q.name.clone()),
        }
    }
    if bad.is_empty() { Ok(()) } else { Err(format!("Does not fit: {}", bad.join(", "))) }
}
