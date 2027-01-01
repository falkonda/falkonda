//! A whole product at the desk: a parking barrier with its circuit board, the real program on it, a motor, and an arm that presses its
//! switches.
use crate::asm::Asm;
use crate::walk::Desk;
use app_doc::app_joint::{Connector, Kind, Place, Vec3 as V3};
use app_doc::assembly::{Assembly, Comp, Of};
use app_doc::file::{Project, What};
use app_doc::runs::{Feels, Runs};
use app_doc::steps::{Does, Simple};
use app_doc::{Part, circuit::PLATE};
use std::path::{Path, PathBuf};

fn board() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/barrier/barrier.kicad_pcb") }
fn block(name: &str, stuff: &str, at: [f64; 2], size: [f64; 3]) -> Part {
    let mut p = Part::new(name);
    p.material = stuff.into();
    p.add(Does::Simple(Simple { x: at[0].into(), y: at[1].into(), w: size[0].into(), l: size[1].into(), h: size[2].into(), ..Simple::default() }));
    p
}
/// A post of steel, an arm of aluminium that lies flat at 0°, and the board on the ground behind them. Nothing is tied to the board yet.
pub fn barrier() -> Project {
    let mut p = Project::new("Barrier");
    let post = p.add(What::Part(block("Post", "steel", [0.0, 0.0], [40.0, 40.0, 130.0])));
    let arm = p.add(What::Part(block("Arm", "al6061", [180.0, 0.0], [420.0, 12.0, 30.0])));
    let r = app_board::read(&board(), None).unwrap();
    let mut b = Part::new("Board");
    b.material = PLATE.into();
    b.add(Does::Circuit(r.circuit()));
    let b = p.add(What::Part(b));
    let mut a = Assembly::new("Barrier");
    let comp = |of| Comp { of: Of::Part(of), ..Comp::default() };
    let post = a.insert("Post", comp(post), Place::HOME);
    let arm = a.insert("Arm", comp(arm), Place::shift(0.0, -28.0, 95.0));
    let b = a.insert("Board", comp(b), Place::shift(0.0, 70.0, 5.0));
    a.mech.set_ground(b, true).unwrap();
    a.mech.tie(Kind::Turning.between(Connector::along(post, V3::new(0.0, -21.0, 110.0), -V3::Y), Connector::along(arm, V3::new(0.0, 7.0, 15.0), -V3::Y)).name("Arm turns").limits(-2.0, 95.0)).unwrap();
    assert!(a.mech.solve().ok);
    p.add(What::Assembly(a));
    p
}
/// With what presses the switches.
fn tied(p: &mut Project) {
    let Some(What::Assembly(a)) = p.items.last_mut().map(|i| &mut i.what) else { panic!() };
    let joint = (a.mech.joints()[0].id.number(), 0);
    let at = |to: &str, from: f64, till: f64| Feels { to: to.into(), joint, from, till, gives: None };
    a.runs = Runs { feels: vec![at("SW2", -5.0, 0.5), at("SW3", 88.0, 100.0)], ..Runs::default() };
}
impl Desk {
    fn product(&self) -> &Asm { self.app().asm().expect("no assembly is open") }
    fn barrier(name: &str, ties: bool) -> Self {
        let mut d = Self::new(name);
        d.bring_barrier(ties);
        d
    }
    pub fn bring_barrier(&mut self, ties: bool) {
        let mut p = barrier();
        if ties { tied(&mut p); }
        std::fs::create_dir_all(&self.home).unwrap();
        let f = self.home.join("barrier.cad");
        p.save_to(&f).unwrap();
        self.go(&format!("open {}; wait 1500", f.display()));
        if self.app().asm().is_none() { let id = self.app().works.iter().find(|w| w.asm.is_some()).unwrap().id; self.s.f.app.go(Some(id)); self.go("wait 1500"); }
        assert_eq!(self.product().doc.mech.components().len(), 3);
    }
    fn arm(&self) -> f64 { self.product().doc.mech.joints()[0].values()[0].now }
}

#[test]
fn it_opens_and_closes_on_the_stage() {
    let mut d = Desk::barrier("run-barrier", true);
    let was = d.product().doc.mech.to_text();
    d.go("click Simulate; wait 500");
    // the only motor and the only joint find each other
    assert_eq!(d.product().doc.runs.leads.len(), 1, "{}", d.told());
    assert!(d.says("M1 moves") && d.told().contains("the joint Arm turns") && d.says("Arm turns") && d.says("barrier.elf"), "{}", d.told());
    if let Ok(to) = std::env::var("SHOTS") { d.go(&format!("shot {to}/run-ties.png")); }
    d.go("run 0.3");
    assert!(d.says("It runs") && d.app().run_told().unwrap().contains("barrier ready"), "{:?}", d.app().run_told());
    d.go("press SW1; run 0.5");
    let mid = d.arm();
    assert!(mid > 15.0 && mid < 85.0, "{mid}");
    if let Ok(to) = std::env::var("SHOTS") { d.go(&format!("shot {to}/run-goes.png")); }
    d.go("run 1.0");
    assert!(d.arm() > 87.0, "{:?}", d.app().run_told());
    d.go("run 3.0");
    assert!(d.arm() < 2.0 && d.app().run_told().unwrap().contains("closed"), "{:?}", d.app().run_told());
    // what is kept is how it stood before, and there it stands again
    assert_eq!(d.product().kept().mech.to_text(), was);
    d.go("key Esc");
    assert!(!d.product().runs() && d.product().run.is_some() && d.says("Close"));
    assert_eq!(d.product().doc.mech.to_text(), was);
    d.go("key Esc");
    assert!(d.product().run.is_none());
}

#[test]
fn it_shows_only_where_it_is_of_use() {
    let mut d = Desk::barrier("run-shows", false);
    assert!(d.app().can_run() && d.says("Simulate"));
    // without its board the arm still swings
    let ids: Vec<_> = d.product().doc.mech.components().iter().map(|c| c.id).collect();
    d.s.f.app.asm_edit(|a| { a.remove(&[ids[2]]); Ok(()) });
    d.go("wait 100");
    assert!(d.app().can_run() && d.says("Simulate"));
    // where all stands on the ground there is nothing to move
    let j = d.product().doc.mech.joints()[0].id;
    d.s.f.app.asm_edit(|a| { a.remove_joint(j); for c in &ids[..2] { a.mech.set_ground(*c, true).map_err(|e| e.why)?; } Ok(()) });
    d.go("wait 100");
    assert!(!d.app().can_run() && d.s.place("Simulate", 0).is_none());
    d.go("key Ctrl Z; wait 100");
    assert!(d.app().can_run());
}

/// A post with a pendulum of steel, a crate in its way with a small one on top, and nothing of electronics.
pub fn swing() -> Project {
    let mut p = Project::new("Swing");
    let table = p.add(What::Part(block("Table", "al6061", [0.0, 0.0], [400.0, 200.0, 20.0])));
    let bar = p.add(What::Part(block("Pendulum", "steel", [0.0, 0.0], [20.0, 20.0, 150.0])));
    let crate_ = p.add(What::Part(block("Crate", "pla", [0.0, 0.0], [40.0, 40.0, 40.0])));
    let small = p.add(What::Part(block("Small crate", "pla", [0.0, 0.0], [20.0, 20.0, 20.0])));
    let mut a = Assembly::new("Swing");
    let comp = |of| Comp { of: Of::Part(of), ..Comp::default() };
    let table = a.insert("Table", comp(table), Place::HOME);
    let bar = a.insert("Pendulum", comp(bar), Place::shift(-60.0, 0.0, 30.0));
    a.insert("Crate", comp(crate_), Place::shift(-20.0, 0.0, 20.0));
    a.insert("Small crate", comp(small), Place::shift(-20.0, 0.0, 60.0));
    a.mech.set_ground(table, true).unwrap();
    let j = a.mech.tie(Kind::Turning.between(Connector::along(table, V3::new(-60.0, 0.0, 170.0), V3::Y), Connector::along(bar, V3::new(0.0, 0.0, 140.0), V3::Y)).name("Pendulum swings")).unwrap();
    a.mech.go(j.val(0), 80.0).unwrap();
    p.add(What::Assembly(a));
    p
}
impl Desk {
    pub fn bring_swing(&mut self) {
        std::fs::create_dir_all(&self.home).unwrap();
        let f = self.home.join("swing.cad");
        swing().save_to(&f).unwrap();
        self.go(&format!("open {}; wait 1500", f.display()));
        if self.app().asm().is_none() { let id = self.app().works.iter().find(|w| w.asm.is_some()).unwrap().id; self.s.f.app.go(Some(id)); self.go("wait 1500"); }
        assert_eq!(self.product().doc.mech.components().len(), 4);
    }
    fn origin(&self, i: usize) -> V3 { let m = &self.product().doc.mech; m.world(m.components()[i].id).at }
}
/// Without a circuit board: a pendulum knocks a crate over, all of it by clicks.
#[test]
fn parts_knock_each_other_over() {
    let mut d = Desk::new("run-swing");
    d.bring_swing();
    let was = d.product().doc.mech.to_text();
    let shot = |d: &mut Desk, n: &str| if let Ok(to) = std::env::var("SHOTS") { d.go(&format!("shot {to}/swing-{n}.png")); };
    d.go("click Simulate; wait 300");
    assert!(d.says("Contact") && d.says("Parts push each other") && !d.says("Motors") && !d.says("Looking at the board"), "{}", d.told());
    d.go("click Add a loose part; wait 200; click All without a joint; wait 200");
    assert!(d.says("Crate is loose") && d.says("Small crate is loose") && d.product().doc.runs.loose.len() == 2, "{}", d.told());
    shot(&mut d, "before");
    d.go("run 0.1");
    let told = d.app().run_told().unwrap();
    assert!(told.contains("push each other with"), "{told}");
    // it lies there quietly until the pendulum comes
    assert!((d.origin(2) - V3::new(-20.0, 0.0, 20.0)).norm() < 0.02, "{:?}", d.origin(2));
    d.go("run 0.25");
    shot(&mut d, "goes");
    d.go("run 1.5");
    shot(&mut d, "after");
    let told = d.app().run_told().unwrap();
    println!("{told}");
    assert!(d.origin(2).dist(V3::new(-20.0, 0.0, 20.0)) > 10.0, "{told}");
    assert!(!told.contains("stood in each other") && d.says("Contact forces"), "{told}");
    d.go("key Esc; wait 200");
    assert_eq!(d.product().doc.mech.to_text(), was);
    // without contact the crates stay, and the pendulum goes through
    d.go("click Parts push each other; wait 200");
    assert!(!d.product().doc.runs.touch && !d.says("Add a loose part"));
    d.go("run 0.6");
    assert!(d.origin(2).dist(V3::new(-20.0, 0.0, 20.0)) < 1e-9);
}
/// Whatever somebody does in the middle of it, nothing of the simulation gets into the project.
#[test]
fn it_bears_rough_hands() {
    let mut d = Desk::barrier("run-rough", true);
    d.go("click Simulate; wait 500");
    let was = d.product().doc.mech.to_text();
    let up = |d: &mut Desk| { d.go("run 0.3; press SW1; run 0.5"); assert!(d.arm() > 15.0, "{:?}", d.app().run_told()); };
    let back = |d: &Desk, what: &str| { assert!(!d.product().runs(), "{what}"); assert_eq!(d.product().doc.mech.to_text(), was, "{what}"); };
    // the other tools wait, and its buttons stand in one place only
    up(&mut d);
    assert!(d.s.place("Pause", 0).is_some() && d.s.place("Pause", 1).is_none());
    d.go("click Insert; wait 200");
    assert!(d.product().runs() && !d.says("Fit to window"), "{}", d.told());
    // saved in the middle, the arm lies as it did
    d.go("key Ctrl S; wait 300");
    let f = d.home.join("barrier.cad");
    let kept = Project::open(&f).unwrap();
    let kept = kept.items.iter().find_map(|i| match &i.what { What::Assembly(a) => Some(a), _ => None }).unwrap();
    assert_eq!(kept.mech.to_text(), was);
    // by itself it goes by the clock on the wall; Space holds it and lets it go on
    let rest = |d: &mut Desk| for _ in 0..40 { std::thread::sleep(std::time::Duration::from_millis(10)); d.go("wait 10"); };
    d.go("key Space; wait 100");
    rest(&mut d);
    let at = d.arm();
    rest(&mut d);
    assert!(d.product().runs() && d.says("Go on") && d.arm() == at, "{at} {}", d.arm());
    // it never runs after the clock, however long it stood; how far the arm gets depends on the computer
    let (time, clock) = (d.app().run_time().unwrap().0, std::time::Instant::now());
    d.go("key Space");
    while (d.arm() - at).abs() < 2.0 && clock.elapsed().as_secs() < 60 { std::thread::sleep(std::time::Duration::from_millis(10)); d.go("wait 10"); }
    let (moved, went) = (d.arm() - at, d.app().run_time().unwrap().0 - time);
    let by = clock.elapsed().as_secs_f64();
    assert!(moved.abs() >= 2.0, "{at} {}", d.arm());
    assert!(went > 0.0 && went < by + 0.05, "{went} s of the product in {by} s");
    // away to the start screen and back: it stands as before
    let id = d.app().here;
    d.go("home; wait 300");
    d.s.f.app.go(id);
    d.go("wait 300");
    back(&d, "another tab");
    for (what, keys) in [("undo", "key Ctrl Z"), ("delete", "key Del"), ("escape", "key Esc")] {
        d.s.f.app.open_run();
        d.go("wait 300");
        up(&mut d);
        d.go(keys).go("wait 300");
        assert!(d.arm().abs() < 1e-6 || d.product().runs(), "{what}: {}", d.arm());
        d.s.f.app.run_stop();
        assert_eq!(d.product().doc.mech.components().len(), 3, "{what}");
        back(&d, what);
    }
}
/// Without its board, or with a program that is none, it says so and the window goes on.
#[test]
fn what_is_missing_is_said() {
    let mut d = Desk::barrier("run-missing", true);
    let bad = d.home.join("bad.elf");
    std::fs::write(&bad, [0x55u8; 900]).unwrap();
    d.go("click Simulate; wait 500");
    let bad = bad.display().to_string();
    d.s.f.app.asm_edit(|a| { a.runs.programs = [("U1".into(), bad)].into(); Ok(()) });
    let e = d.s.run("run 0.2").unwrap_err();
    println!("a bad program: {e}");
    assert!(e.contains("no program"), "{e}");
    assert!(!d.product().runs() && d.product().run.as_ref().unwrap().why.is_some(), "{}", d.told());
}

/// The example of the guide without a window: a table with every look at it, and the file as it was.
#[test]
fn the_command_runs_the_example() {
    let dir = std::env::temp_dir().join(format!("cad-run-command-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["barrier.cad", "barrier.kicad_pcb", "barrier.elf"] { std::fs::copy(board().with_file_name(f), dir.join(f)).unwrap(); }
    let (file, table) = (dir.join("barrier.cad"), dir.join("run.csv"));
    let was = std::fs::read(&file).unwrap();
    let words = |s: &str| -> Vec<String> { std::iter::once(file.display().to_string()).chain(s.split_whitespace().map(str::to_string)).collect() };
    let run = crate::asm::running::command;
    let mut all = words("wait 0.2 press SW1 wait 1.3 --table");
    all.push(table.display().to_string());
    if let Ok(to) = std::env::var("SHOTS") { all.extend(["--shot".into(), format!("{to}/run-command.png")]); }
    run(&all).unwrap();
    let t = std::fs::read_to_string(&table).unwrap();
    // the same again, to the last digit
    run(&all).unwrap();
    assert_eq!(std::fs::read_to_string(&table).unwrap(), t);
    println!("{}\n{}", t.lines().next().unwrap(), t.lines().last().unwrap());
    let angles: Vec<f64> = t.lines().skip(1).map(|l| l.split(',').nth(1).unwrap().parse().unwrap()).collect();
    assert!(angles.len() == 151 && angles[0].abs() < 4.0 && angles.iter().copied().fold(0.0, f64::max) > 87.0, "{t}");
    assert_eq!(std::fs::read(&file).unwrap(), was);
    // what is wrong ends it with words
    for (bad, says) in [("press", "wants"), ("wait minus", "not a number"), ("wait NaN", "not a number"), ("jump", "not known"), ("press SW7 wait 0.1", "SW7")] {
        let e = run(&words(bad)).unwrap_err();
        assert!(e.contains(says), "{bad}: {e:?}");
    }
    assert!(run(&["/nowhere/at/all.cad".into()]).is_err());
    std::fs::remove_dir_all(&dir).ok();
}

/// Writes the example of the guide anew: `cargo test -p app --lib walk_run::write -- --ignored`.
#[test]
#[ignore]
fn write() {
    let mut p = barrier();
    tied(&mut p);
    let text = p.write().replace(&format!("{}/", board().parent().unwrap().display()), "");
    std::fs::write(board().with_extension("cad"), text).unwrap();
}
