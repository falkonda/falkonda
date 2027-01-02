//! Hands without any sense: clicks, drags, keys, words and window sizes at random, begun from every card there is. Nothing of it may end the
//! program, hang it, lose work on the way to the disk, or be lost between undo and redo.
//!
//! `cargo test` plays a few. For more: `WILD=0..500 STEPS=60 cargo test --release -p app --lib walk_wild::hunt -- --ignored --nocapture`
//! (`ONLY=round` for some cards). What goes wrong is played again with fewer and fewer steps and printed as short as it gets.
use crate::walk::Desk;
use crate::walk_cards::CARDS;
use app_doc::file::Project;
use app_ui::el::Kind;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Mutex, Once};
use std::time::Instant;

const SIZES: [&str; 9] = ["1600x940", "1280x720", "960x600", "3840x2160", "720x480", "400x300", "300x900", "120x90", "1x1"];
const KEYS: &str = "abcdefghijklmnopqrstuvwxyz0123456789 ,.-+/?[]";
const NAMED: [&str; 14] = ["Enter", "Esc", "Tab", "Left", "Right", "Up", "Down", "Home", "End", "Del", "Backspace", "Space", "F1", "F2"];
/// What people type, by mistake too.
const WORDS: [&str; 24] = ["5", "12", "0", "-3", "0.001", "1e9", "-1e9", "99999999999999999999", "1/0", "a", "2*", "(((", "w/2", "3 mm", "1 in", "1,5", "NaN", "inf", "ß漢字🙂", "x", "round", "\\", "\"", "12 12"];

struct Dice(u64);
impl Dice {
    fn any(&mut self, n: usize) -> usize { self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((self.0 >> 33) % n.max(1) as u64) as usize }
    fn of<'a>(&mut self, l: &[&'a str]) -> &'a str { l[self.any(l.len())] }
}

/// Where the last mistake was made, also one on another thread.
static WHERE: Mutex<String> = Mutex::new(String::new());
fn listen() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let old = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |p| {
            let own = p.location().is_some_and(|l| l.file().ends_with("walk_wild.rs"));
            if !own && let Ok(mut w) = WHERE.lock() && w.is_empty() { *w = format!("{} | {}", p.location().map_or(String::new(), |l| format!("{}:{}", l.file(), l.line())), p.payload().downcast_ref::<String>().map(String::as_str).or(p.payload().downcast_ref::<&str>().copied()).unwrap_or("").replace('\n', " ")); }
            if std::env::var_os("LOUD").is_some() { old(p); }
        }));
    });
}

/// The next thing that is done. Words of the script, so that it can be written down and played again.
fn next(d: &Desk, r: &mut Dice) -> String {
    let (w, h) = (d.s.size.w as usize, d.s.size.h as usize);
    match r.any(100) {
        0..45 => {
            let ui = &d.s.f.ui;
            let l: Vec<_> = ui.tree.n.iter().enumerate().filter(|(i, e)| (e.on.click.is_some() || e.on.raw.is_some() || e.on.drag.is_some() || matches!(e.kind, Kind::Field(_))) && !e.r.meet(e.seen).is_empty() && ui.in_front(*i)).map(|e| e.1.r.meet(e.1.seen).mid()).collect();
            if l.is_empty() { return "key Esc".into(); }
            let p = l[r.any(l.len())];
            format!("{} {} {}{}", r.of(&["click", "click", "click", "click", "click", "double", "right"]), p.x, p.y, r.of(&["", "", "", "", " +shift", " +ctrl"]))
        }
        45..58 => format!("{} {} {}{}", r.of(&["click", "click", "click", "double", "right", "move"]), r.any(w), r.any(h), r.of(&["", "", " +shift"])),
        58..64 => format!("{} {} {} {} {}", r.of(&["drag", "drag", "turn", "pull"]), r.any(w), r.any(h), r.any(400) as i64 - 200, r.any(400) as i64 - 200),
        64..66 => format!("wheel {}", r.any(1200) as i64 - 600),
        66..74 => format!("key {}{}", r.of(&["", "", "", "Shift ", "Ctrl ", "Alt ", "Ctrl Shift "]), KEYS.chars().nth(r.any(KEYS.len())).filter(|c| *c != ' ').unwrap_or('e')),
        74..82 => format!("key {}{}", r.of(&["", "", "", "Shift ", "Ctrl "]), r.of(&NAMED)),
        82..90 => format!("type {}", r.of(&WORDS)),
        90..95 => format!("tool {}", crate::table::TOOLS[r.any(crate::table::TOOLS.len())].id),
        95..97 => r.of(&["key Ctrl Z", "key Ctrl Y"]).into(),
        97 => format!("size {}", r.of(&SIZES)),
        _ => format!("wait {}", r.any(3000)),
    }
}

/// What has to be so at any moment.
fn sound(d: &Desk) -> Result<(), String> {
    if let Some(e) = d.s.f.ui.tree.n.iter().find(|e| ![e.r.x, e.r.y, e.r.w, e.r.h].iter().all(|v| v.is_finite())) { return Err(format!("a box has no place: {:?}", e.r)); }
    if d.told().contains("Something went wrong inside") { return Err("it stumbled".into()); }
    if let Some(w) = d.app().work() && { let c = &w.scene.cam; !(c.yaw + c.pitch + c.h + c.fov + c.t.x + c.t.y + c.t.z).is_finite() } { return Err("the camera is nowhere".into()); }
    // what is not one step back by now takes everything that follows into it
    let a = d.app();
    if !d.s.f.ui.pressed() && a.grab.is_none() && a.typing.is_none() && a.live.is_none() && a.session().is_none() && a.page().is_none() && let Some(w) = a.work() && w.past.is_open() && !w.holds() && w.asm.as_ref().is_none_or(|q| q.play.is_none() && q.pull.is_none()) { return Err("a change was begun and never ended".into()); }
    Ok(())
}

/// What has to be so when the hands rest: what is saved comes back as it was, and undo and redo lead to where one was.
fn whole(d: &mut Desk) -> Result<(), String> {
    d.s.run("size 1600x940")?;
    for _ in 0..12 { d.s.run("key Esc")?; }
    let p = d.app().project();
    let text = p.write();
    let q = Project::read(&text).map_err(|e| format!("what was saved cannot be opened: {}", e.english()))?;
    if q.write() != text { return Err("what was saved comes back different".into()); }
    let Some(w) = d.app().work() else { return Ok(()) };
    if w.holds() || d.app().session().is_some() { return Ok(()); }
    let id = w.id;
    let mut n = 0;
    while n < 200 && d.app().work().is_some_and(|w| w.past.can_undo()) { d.s.f.app.go_back(true); n += 1; }
    d.s.rest()?;
    for _ in 0..n { d.s.f.app.go_back(false); }
    d.s.rest()?;
    sound(d)?;
    if !d.app().works.iter().any(|w| w.id == id) { return Err("undo closed the part".into()) }
    let now = d.app().project().write();
    if now != text {
        let i = now.chars().zip(text.chars()).take_while(|(a, b)| a == b).count();
        let near = |t: &str| t.chars().skip(i.saturating_sub(60)).take(120).collect::<String>().replace('\n', " ");
        return Err(format!("{n} times back and forward again is not where it was | {} instead of {}", near(&now), near(&text)));
    }
    Ok(())
}

fn does(d: &mut Desk, line: &str) -> Result<(), String> {
    if let Some(id) = line.strip_prefix("tool ") {
        // the bar offers tools only on a part that nothing covers
        let a = &mut d.s.f.app;
        if a.work().is_some() && a.sheet.is_none() && a.session().is_none() { a.start(crate::table::tool(id).id); a.dirty = true; }
        return d.s.rest();
    }
    match d.s.run(line) { Err(e) if e.starts_with("no such key") => Ok(()), r => r }
}

/// Where hands can begin: every card of every tool, then the pages and assemblies.
fn begins(i: usize) -> (&'static str, fn(&mut Desk)) { if let Some(c) = CARDS.get(i) { (c.0, c.1) } else { PLACES[i - CARDS.len()] } }
fn places() -> usize { CARDS.len() + PLACES.len() }
/// A rack of sheets, or the gearbox, in place of the empty desk.
fn on(d: &mut Desk, page: &str) { *d = Desk::rack(&format!("at-{page}"), 1); if !page.is_empty() { d.go(&format!("key Ctrl K; type {page}; wait 100; key Enter; wait 800")); } }
fn of_part(d: &mut Desk, page: &str) { d.go("click New project; key Enter; key Ctrl K; type Box; wait 100; key Enter; wait 200; key Enter; wait 300; key Esc"); if !page.is_empty() { d.go(&format!("key Ctrl K; type {page}; wait 100; key Enter; wait 800")); } }
const PLACES: &[(&str, fn(&mut Desk))] = &[
    ("at home", |d| { d.go("wait 300"); }),
    ("at an assembly", |d| on(d, "")),
    ("at gears", |d| { *d = crate::walk_linking::gearbox("at-gears"); }),
    ("at nest", |d| on(d, "Nest")),
    ("at drawing", |d| on(d, "Drawing")),
    ("at can it be made", |d| of_part(d, "Can it be made")),
    ("at print", |d| of_part(d, "3D print")),
    ("at mill", |d| of_part(d, "Mill")),
    ("at strength", |d| of_part(d, "Strength")),
    ("at drawing of a part", |d| of_part(d, "Drawing")),
    ("at form", |d| { d.go("click New project; key Enter"); d.tool("form").go("wait 300"); }),
    ("at form on a part", |d| { of_part(d, ""); d.tool("form").hit(0.0, 0.0, 20.0).go("wait 300"); }),
    ("at form on a face", |d| { of_part(d, ""); d.hit(0.0, 0.0, 20.0).go("wait 100"); d.tool("form").go("wait 300"); }),
    ("at picture", |d| { *d = Desk::at_page("at-picture"); }),
    ("at video", |d| { *d = Desk::at_video("at-video"); }),
    ("at speaking", |d| { *d = Desk::at_video("at-speaking"); d.s.f.app.voice_speak(); d.go("wait 100"); }),
    ("at settings", |d| { of_part(d, ""); d.go("key Ctrl ,; wait 100"); }),
    ("at instructions", |d| { *d = crate::walk_linking::gearbox("at-instructions"); d.go("key Ctrl K; type Assembly instructions; wait 100; key Enter; wait 1500"); }),
    ("at instructions with a cable", |d| { d.bring_case(); d.bring_cable(); d.go("key Esc; key Esc; key Esc; key Ctrl K; type Assembly instructions; wait 100; key Enter; wait 1500"); }),
    ("at stack-up", |d| { *d = crate::walk_stack::watched("at-stack-up"); }),
    ("at stack-up of a crank", |d| { *d = crate::walk_stack::crank("at-stack-crank").0; }),
];

/// Plays a list of steps, or makes one up. Gives the steps and what went wrong.
fn play(card: usize, name: &str, given: Option<&[String]>, mut dice: Dice, steps: usize) -> (Vec<String>, Option<String>) {
    WHERE.lock().unwrap().clear();
    let mut done: Vec<String> = vec![];
    let mut d = Desk::new(name);
    // a click may well open the page with the picture, and nobody looks at that here
    (d.s.f.app.pic_most, d.s.f.app.pic_rough) = (1, true);
    let r = catch_unwind(AssertUnwindSafe(|| -> Result<(), String> {
        // the cards have a test of their own
        if catch_unwind(AssertUnwindSafe(|| begins(card).1(&mut d))).is_err() { return if card < CARDS.len() { Ok(()) } else { Err("this place is not there".into()) }; }
        for i in 0..given.map_or(steps, <[String]>::len) {
            let line = given.map_or_else(|| next(&d, &mut dice), |g| g[i].clone());
            done.push(line.clone());
            if std::env::var_os("LOUD").is_some() { eprintln!("  {line}"); }
            let from = Instant::now();
            d.s.held = [0.0; 2];
            does(&mut d, &line)?;
            sound(&d)?;
            let took = from.elapsed().as_secs_f64();
            // the kernel may take its time in the background, and the window has to stay awake meanwhile
            let still = d.s.held[0].max(took - d.s.held[1]);
            if still > 5.0 { return Err(format!("the window stands still for {still:.0} seconds")); }
            // a picture that is being made without a graphics card takes as long as it takes
            if took > 120.0 && d.app().page().is_none() { return Err(format!("{took:.0} seconds for one step")); }
        }
        whole(&mut d)
    }));
    let bad = match r { Ok(Ok(())) => None, Ok(Err(e)) => Some(e), Err(_) => Some("it ended".into()) };
    let _ = catch_unwind(AssertUnwindSafe(move || drop(d)));
    let at = WHERE.lock().unwrap().clone();
    (done, bad.map(|b| if at.is_empty() { b } else { at }))
}

/// Leaves out steps as long as the same goes wrong.
fn shorter(card: usize, name: &str, mut l: Vec<String>, bad: &str) -> Vec<String> {
    // the words of a mistake may hold numbers that change with fewer steps
    let kind = |s: &str| s.split(" | ").next().unwrap_or(s).chars().filter(|c| s.contains(".rs:") || !c.is_ascii_digit()).collect::<String>();
    let same = |l: &[String]| play(card, name, Some(l), Dice(0), 0).1.is_some_and(|b| kind(&b) == kind(bad));
    let from = Instant::now();
    let mut n = l.len().div_ceil(2);
    loop {
        let mut i = 0;
        while i < l.len() && from.elapsed().as_secs() < 240 {
            let mut m = l.clone();
            m.drain(i..(i + n).min(l.len()));
            if same(&m) { l = m; } else { i += n; }
        }
        if n == 1 || from.elapsed().as_secs() >= 240 { return l; }
        n = n.div_ceil(2);
    }
}

fn wild(seeds: impl Iterator<Item = u64>, steps: usize, short: bool) -> Vec<String> {
    listen();
    let only = std::env::var("ONLY").unwrap_or_default();
    let cards: Vec<usize> = (0..places()).filter(|i| begins(*i).0.starts_with(&only)).collect();
    let mut bad: Vec<String> = vec![];
    let mut seen = std::collections::HashSet::new();
    for seed in seeds {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 77);
        // one after another, so that a few hundred seeds see all of them
        let card = cards[(seed as usize * 7 + seed as usize / cards.len()) % cards.len()];
        dice.any(2);
        let name = format!("wild-{seed}");
        let (l, b) = play(card, &name, None, dice, steps);
        if let Some(b) = b {
            let known = !seen.insert(b.split(" | ").next().unwrap_or(&b).to_string());
            let l = if short && !known { shorter(card, &name, l, &b) } else if known { vec!["(as before)".into()] } else { l };
            let t = format!("seed {seed}, card \"{}\": {b}\n    {}", begins(card).0, l.join("; "));
            eprintln!("{t}");
            bad.push(t);
        }
    }
    bad
}

#[test]
fn nothing_that_is_pressed_ends_the_program() {
    let bad = wild(0..12, 30, false);
    assert!(bad.is_empty(), "{} mistakes:\n{}", bad.len(), bad.join("\n"));
}

/// The long hunt, see above.
#[test]
#[ignore]
fn hunt() {
    let w = std::env::var("WILD").unwrap_or("0..200".into());
    let (a, b) = w.split_once("..").expect("WILD=0..200");
    let bad = wild(a.parse().unwrap()..b.parse().unwrap(), std::env::var("STEPS").ok().and_then(|s| s.parse().ok()).unwrap_or(60), true);
    assert!(bad.is_empty(), "{} mistakes:\n{}", bad.len(), bad.join("\n"));
}

/// Plays steps that were written down: `PLAY="block|key H; click 800 500"`.
#[test]
#[ignore]
fn again() {
    listen();
    let p = std::env::var("PLAY").expect("PLAY=\"card|steps\"");
    let (card, l) = p.split_once('|').expect("PLAY=\"card|steps\"");
    let card = (0..places()).find(|c| begins(*c).0 == card).expect("no such card");
    let l: Vec<String> = l.split("; ").map(str::to_string).collect();
    let (_, bad) = play(card, "again", Some(&l), Dice(0), 0);
    assert!(bad.is_none(), "{}", bad.unwrap_or_default());
}

const CUBE: &[u8] = b"mtllib a.mtl\no a\nv 0 0 0\nv 10 0 0\nv 10 10 0\nv 0 10 0\nv 0 0 10\nv 10 0 10\nv 10 10 10\nv 0 10 10\nvn 0 0 1\nf 4 3 2 1\nf 5/1/1 6//1 7 8\nf 1 2 6 5\nf 2 3 7 6\nf -6 -5 -1 -2\nf 4 1 5 8\n";
const CORNER: &[u8] = b"ply\nformat ascii 1.0\nelement vertex 4\nproperty float x\nproperty float y\nproperty float z\nelement face 4\nproperty list uchar int vertex_indices\nend_header\n0 0 0\n10 0 0\n0 10 0\n0 0 10\n3 0 2 1\n3 0 1 3\n3 1 2 3\n3 0 3 2\n";

/// One file, hurt a little: cut off, holes in it, parts twice, bytes and numbers changed.
fn hurt(b: &[u8], r: &mut Dice) -> Vec<u8> {
    let mut v = b.to_vec();
    for _ in 0..1 + r.any(3) {
        if v.is_empty() { break; }
        let (i, n) = (r.any(v.len()), 1 + r.any(400));
        let j = (i + n).min(v.len());
        match r.any(8) {
            0 => v.truncate(i),
            1 => { v.drain(i..j); }
            2 => { let q = v[i..j].to_vec(); v.splice(i..i, q); }
            3 => for _ in 0..1 + r.any(8) { let k = r.any(v.len()); v[k] = r.any(256) as u8; },
            4 => { let q = r.any(v.len()); let q = v[q..(q + n).min(v.len())].to_vec(); v.splice(i..j, q); }
            _ => {
                // another number in the place of one
                let digit = |c: &u8| c.is_ascii_digit() || matches!(c, b'.' | b'-');
                let Some(a) = v[i..].iter().position(digit).map(|k| k + i) else { continue };
                let e = v[a..].iter().position(|c| !digit(c)).map_or(v.len(), |k| k + a);
                let w = r.of(&["0", "-1", "1e308", "-1e308", "1e-300", "NaN", "inf", "4294967295", "4294967296", "-9223372036854775808", "99999999999999999999999", "0.0000001", "", "7", "abc", "1000000"]);
                v.splice(a..e, w.bytes());
            }
        }
    }
    v
}

/// Files of every kind that this program reads, made by itself. Each is hurt in many ways and opened.
/// `FILES=0..300 KIND=cad cargo test --release -p app --lib walk_wild::files -- --ignored --nocapture`; `KEEP=folder` keeps those that go wrong, and
/// `MORE=folder` takes the files of a folder besides.
#[test]
#[ignore]
fn files() {
    listen();
    let w = std::env::var("FILES").unwrap_or("0..200".into());
    let (a, b) = w.split_once("..").map(|(a, b)| (a.parse::<u64>().unwrap(), b.parse::<u64>().unwrap())).expect("FILES=0..200");
    let kind = std::env::var("KIND").unwrap_or_default();
    let dir = std::env::temp_dir().join(format!("cad-hurt-{}-{a}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut all: Vec<(String, Vec<u8>)> = vec![];
    {
        let mut d = Desk::new(&format!("hurt-made-{a}"));
        for (i, (_, setup)) in CARDS.iter().enumerate().filter(|c| c.0 as u64 % 7 == a % 7) {
            if catch_unwind(AssertUnwindSafe(|| { setup(&mut d); d.go("key Esc; key Esc; key Esc"); })).is_err() { continue; }
            all.push(("cad".into(), d.app().project().write().into_bytes()));
            if i % 5 != 0 { continue; }
            for (end, id) in [("step", "step"), ("stl", "stl"), ("3mf", "print"), ("dxf", ""), ("svg", "")] {
                let p = dir.join(format!("made.{end}"));
                let _ = std::fs::remove_file(&p);
                let _ = catch_unwind(AssertUnwindSafe(|| -> Result<(), String> {
                    if id.is_empty() { d.s.f.app.open_paper(); d.s.run(&format!("paper {}", p.display()))?; d.s.run("key Esc")?; return d.s.run("key Esc"); }
                    d.s.f.app.set.export = id.into();
                    d.s.f.app.open_export();
                    d.s.rest()?;
                    d.s.run(&format!("write {}", p.display()))
                }));
                if let Ok(b) = std::fs::read(&p) { all.push((end.into(), b)); }
            }
        }
    }
    all.push(("obj".into(), CUBE.into()));
    all.push(("ply".into(), CORNER.into()));
    all.push(("kicad_pcb".into(), include_bytes!("../../app-board/tests/sensor.kicad_pcb").to_vec()));
    all.push(("cad".into(), include_bytes!("../../app-engine/tests/old/arcs.cad").to_vec()));
    if let Some(m) = std::env::var_os("MORE") { for e in std::fs::read_dir(m).unwrap().flatten() { let p = e.path(); if let (Some(x), Ok(b)) = (p.extension(), std::fs::read(&p)) { all.push((x.to_string_lossy().to_lowercase(), b)); } } }
    all.retain(|f| f.0.starts_with(&kind));
    let mut count = std::collections::BTreeMap::new();
    for f in &all { *count.entry(f.0.clone()).or_insert(0) += 1; }
    eprintln!("made {count:?}");
    let mut seen: std::collections::BTreeMap<String, usize> = Default::default();
    let mut slow = (0.0, String::new());
    for seed in a..b {
        let mut r = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 5);
        r.any(2);
        let (end, whole_one) = &all[r.any(all.len())];
        let p = dir.join(format!("hurt-{seed}.{end}"));
        std::fs::write(&p, hurt(whole_one, &mut r)).unwrap();
        WHERE.lock().unwrap().clear();
        let from = Instant::now();
        let ok = catch_unwind(AssertUnwindSafe(|| -> Result<(), String> {
            let mut d = Desk::new(&format!("hurt-{seed}"));
            d.s.run(&format!("open {}", p.display()))?;
            sound(&d)?;
            d.s.run("wait 500")?;
            sound(&d)?;
            whole(&mut d)
        }));
        let took = from.elapsed().as_secs_f64();
        if took > slow.0 { slow = (took, p.display().to_string()); }
        let bad = match ok { Ok(Ok(())) if took > 20.0 => Some(format!("{took:.0} seconds")), Ok(Ok(())) => None, Ok(Err(e)) => Some(e), Err(_) => Some("it ended".into()) };
        if let Some(b) = bad {
            let at = WHERE.lock().unwrap().clone();
            let b = if at.is_empty() { b } else { at };
            let n = seen.entry(b.split(" | ").next().unwrap_or(&b).to_string()).or_default();
            *n += 1;
            if *n == 1 { eprintln!("{end} {seed}: {b}"); if let Some(k) = std::env::var_os("KEEP") { let _ = std::fs::create_dir_all(&k); let _ = std::fs::copy(&p, std::path::Path::new(&k).join(p.file_name().unwrap())); } }
        }
        let _ = std::fs::remove_file(&p);
    }
    eprintln!("slowest: {:.1} s, {}", slow.0, slow.1);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(seen.is_empty(), "{} mistakes: {seen:#?}", seen.len());
}
