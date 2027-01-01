//! The program beside the app that opens and writes files of other CAD programs. It runs on its own, so that a broken file can
//! never take the app along, and so that the app can stop it at any time.
//!
//! ```text
//! cad-exchange open part.f3d part.cad
//! cad-exchange open part.stl part.cad [mm|cm|m|inch] [flat|mesh]
//! cad-exchange save fusion|solidworks part.cad part.f3d
//! ```
//! What it says while it works are lines with tabs between their words: `first` (the shapes alone are in this file already), `at` (step, of how many, its name), `step` (what became
//! of it, its name, why), `drawing` (what is drawn in a DWG file is in this DXF file), `note`, and at the end `done` (the solids are those of the file: yes or no, and one sentence). An
//! error goes to the other output, and the program ends with 1.
use app_doc::file::{Project, What, replace};
use app_exchange::near::Near;
use app_exchange::parts::project;
use app_exchange::{How, Kind, glance, open_after, save};
use ecad_say::word;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const HELP: &str = "cad-exchange open part.f3d|all.f3z|part.sldprt|all.sldasm|part.FCStd|part.igs|part.dwg|part.3dm|part.x_t|part.sat part.cad\ncad-exchange open part.stl|part.obj|part.3mf|part.ply part.cad [mm|cm|m|inch] [flat|mesh]\ncad-exchange save fusion|solidworks part.cad part.f3d|part.sldprt";

/// One line. When nobody listens any more, the work is of no use.
fn say(words: &[&str]) {
    let line = words.iter().map(|w| w.replace(['\t', '\n', '\r'], " ")).collect::<Vec<_>>().join("\t");
    let mut o = std::io::stdout().lock();
    if writeln!(o, "{line}").and_then(|()| o.flush()).is_err() { std::process::exit(2); }
}

fn read(from: &str, to: &str) -> Result<(), String> {
    let early = format!("{to}.first");
    let r = read_both(from, to, &early);
    let _ = std::fs::remove_file(early);
    r
}
fn read_both(from: &str, to: &str, early: &str) -> Result<(), String> {
    let bytes = std::fs::read(from).map_err(|e| e.to_string())?;
    let name = Path::new(from).file_stem().map_or("Part".into(), |s| s.to_string_lossy().into_owned());
    let (near, far) = (Near::new(Path::new(from)), Mutex::new(BTreeMap::<String, BTreeSet<String>>::new()));
    let find = |p: &str| {
        let at = near.find(p)?;
        if let (Some(d), Some(n), Ok(mut l)) = (near.from_elsewhere(&at), at.file_name(), far.lock()) { l.entry(d).or_default().insert(n.to_string_lossy().into_owned()); }
        std::fs::read(at).ok()
    };
    if app_exchange::dwg::is_one(&bytes) { return drawn(&bytes, &name, to); }
    // Somebody who opens a file wants to see it. How it was made may take a while longer.
    let apart = app_exchange::Apart::default();
    if let Ok((p, _)) = glance(&bytes, &name, &find, &apart).and_then(|o| project(&name, o)) && replace(Path::new(early), p.write().as_bytes()).is_ok() { say(&["first", early]); }
    let o = open_after(&bytes, &name, &find, &|i, n, step| say(&["at", &i.to_string(), &n.to_string(), step]), &apart).map_err(|e| e.to_string())?;
    let (p, report) = project(&name, o).map_err(|e| e.to_string())?;
    replace(Path::new(to), p.write().as_bytes())?;
    tell(&report);
    // The same name in another folder may be another part, so it is said.
    for (d, l) in far.into_inner().unwrap_or_default() { say(&["note", String::from(match l.len() { 1 => ecad_say::say!("{} was taken from the folder \"{d}\".", l.iter().next().map_or("", |n| n)), n => ecad_say::say!("{n} files were taken from the folder \"{d}\".") }).as_str()]); }
    say(&["done", if report.exact { "yes" } else { "no" }, &report.short()]);
    Ok(())
}
fn tell(report: &app_exchange::Report) {
    for l in &report.steps {
        let (what, why) = match &l.how { How::Same => ("same", ""), How::Unsure => ("unsure", ""), How::Partly(w) => ("partly", &**w), How::Solid(w) => ("solid", &**w), How::Piece(w) => ("piece", &**w), How::Behind => ("behind", ""), How::Left(w) => ("left", &**w), How::Lost(w) => ("lost", &**w) };
        match &l.part { Some(p) => say(&["step", what, &l.name, why, p]), None => say(&["step", what, &l.name, why]) }
    }
    for n in &report.notes { say(&["note", n]); }
}
/// A drawing of AutoCAD: its solids are the project, and what is drawn lies beside it as DXF.
fn drawn(bytes: &[u8], name: &str, to: &str) -> Result<(), String> {
    let d = app_exchange::dwg::open(bytes, name).map_err(|e| e.to_string())?;
    if let Some(dxf) = &d.dxf { let at = format!("{to}.dxf"); replace(Path::new(&at), dxf)?; say(&["drawing", &at]); }
    for n in &d.notes { say(&["note", n]); }
    let Some(o) = d.part else { say(&["done", if d.notes.is_empty() { "yes" } else { "no" }, word!("There is a drawing in it, and no solid.")]); return Ok(()) };
    let (p, report) = project(name, o).map_err(|e| e.to_string())?;
    replace(Path::new(to), p.write().as_bytes())?;
    tell(&report);
    say(&["done", if report.exact && d.notes.is_empty() { "yes" } else { "no" }, &report.short()]);
    Ok(())
}

/// Triangles: solids with exact round faces behind them, or with `flat` only flat ones.
fn mesh(from: &str, to: &str, how: &[&str]) -> Result<(), String> {
    let end = Path::new(from).extension().map_or(String::new(), |e| e.to_string_lossy().into_owned());
    let kind = app_mesh::Kind::of(&end).ok_or(HELP)?;
    let (mut unit, mut round, mut net) = (None, true, false);
    for h in how { if *h == "flat" { round = false; } else if *h == "mesh" { net = true; } else { unit = Some(app_mesh::UNITS.iter().position(|u| u.0 == *h).ok_or(HELP)?); } }
    let m = app_mesh::read(kind, &std::fs::read(from).map_err(|e| e.to_string())?)?;
    let unit = app_mesh::UNITS[unit.unwrap_or_else(|| m.guess())];
    let d = if net { app_mesh::kept(&m, unit.1).map(|d| app_mesh::Opened { text: app_doc::steps::MESH.to_string() + &d.text, ..d }) } else { app_mesh::open(&m, unit.1, round) }.ok_or("There is no shape in it.")?;
    let file = Path::new(from);
    let name = file.file_stem().map_or("Part".into(), |s| s.to_string_lossy().into_owned());
    let mut p = app_doc::Part::new(&name);
    let step = p.add(app_doc::Does::File(app_doc::steps::File { name: file.file_name().map_or(String::new(), |s| s.to_string_lossy().into_owned()), data: std::sync::Arc::new(d.text.clone()), seen: true }));
    p.name_solids(step, &d.solids.iter().map(|(b, count)| app_doc::stepfile::Said { name: m.bodies[*b].name.clone(), color: m.bodies[*b].color.map(app_doc::pic::Wear::Paint), faces: vec![], count: *count, stuff: None }).collect::<Vec<_>>());
    let mut all = Project::new(&name);
    all.add(What::Part(p));
    replace(Path::new(to), all.write().as_bytes())?;
    if d.gaps > 0 { say(&["note", &format!("Gaps closed: {}.", d.gaps)]); }
    if d.skin { say(&["note", "It has no inside, so it is a surface."]); } else if d.thin > 0 { say(&["note", &format!("Skins without an inside, left out: {}.", d.thin)]); }
    if let Some(o) = d.off { say(&["note", &format!("Made simpler by up to {o:.3} mm.")]); }
    say(&["done", if d.off.is_none() && d.thin == 0 { "yes" } else { "no" }, &format!("{}: {}, faces: {}, round ones: {}, from {} triangles in {}.", if net { "Meshes" } else if d.skin { "Surfaces" } else { "Solids" }, d.solids.len(), d.faces(), d.round, d.triangles, unit.0)]);
    Ok(())
}

fn write(kind: &str, from: &str, to: &str) -> Result<(), String> {
    let kind = Kind::WRITTEN.into_iter().find(|k| k.word() == kind).ok_or(HELP)?;
    let p = Project::read(&std::fs::read_to_string(from).map_err(|e| e.to_string())?)?;
    let Some(What::Part(part)) = p.items.first().map(|i| &i.what) else { return Err(word!("There is no part in this project.").into()) };
    let s = save(part, kind).map_err(|e| e.to_string())?;
    replace(Path::new(to), &s.bytes)?;
    for n in &s.notes { say(&["note", n]); }
    say(&["done", "yes", if s.whole { word!("Its steps are in the file, too.") } else { word!("It holds the exact shape.") }]);
    Ok(())
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if matches!(a.first().map(String::as_str), Some("--version")) { println!("cad-exchange {}", env!("CARGO_PKG_VERSION")); return; }
    // Taking a file apart can take seconds without a step to name. A sign of life shows who listens that it goes on.
    static OVER: AtomicBool = AtomicBool::new(false);
    std::thread::spawn(|| while !OVER.load(Ordering::Relaxed) { std::thread::sleep(Duration::from_millis(200)); say(&["alive"]); });
    let run = move || match &a.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["open", from, to, how @ ..] if Path::new(from).extension().is_some_and(|e| app_mesh::Kind::of(&e.to_string_lossy()).is_some()) => mesh(from, to, how),
        ["open", from, to] => read(from, to),
        ["save", kind, from, to] => write(kind, from, to),
        _ => Err(HELP.into()),
    };
    // Deep trees of shapes need more room than a program gets by itself, and so do the threads that help.
    let _ = rayon::ThreadPoolBuilder::new().stack_size(256 << 20).build_global();
    let r = std::thread::Builder::new().stack_size(256 << 20).spawn(run).map_err(|e| e.to_string()).and_then(|t| t.join().unwrap_or_else(|_| Err(word!("Something in this file is not understood.").into())));
    OVER.store(true, Ordering::Relaxed);
    if let Err(e) = r { eprintln!("{e}"); std::process::exit(1); }
}
