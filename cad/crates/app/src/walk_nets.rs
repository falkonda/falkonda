//! Meshes at the desk: opened as they are, looked over, repaired, made lighter, smoothed, cut, joined, made solid and saved again.
use crate::walk::Desk;
use crate::walk_bring::{bring_plate, file, reads, until};
use app_doc::steps::*;

const PLATE: f64 = 40.0 * 20.0 * 5.0;
/// Area of the bore with its 48 corners.
fn bore() -> f64 { 24.0 * 25.0 * (std::f64::consts::TAU / 48.0).sin() }

impl Desk {
    fn triangles(&self) -> Vec<usize> { self.app().work().unwrap().shown.iter().filter_map(|s| Some(s.solid.body.mesh()?.t.len())).collect() }
    fn until_it_reads(&mut self, words: &str) -> &mut Self { let from = std::time::Instant::now(); until(self, words, |d| { let ok = words.split('|').any(|w| reads(d, w)); if !ok && from.elapsed().as_secs() > 20 { panic!("{words} is not in {:?}, {:?}", d.words(), d.triangles()); } ok }); self.s.rest().unwrap(); self }
    fn words(&self) -> Vec<String> { self.s.f.ui.tree.n.iter().filter_map(|e| if let app_ui::el::Kind::Text(q) = &e.kind { Some(q.spans.iter().map(|s| s.text.as_str()).collect()) } else { None }).collect() }
    /// The step made last.
    fn net(&self) -> &Meshed { let Does::Meshed(q) = &self.app().work().unwrap().part.steps.last().unwrap().does else { panic!("not a step for meshes") }; q }
}
/// The plate as a mesh, with one triangle missing.
fn broken(name: &str) -> Desk {
    let mut d = Desk::empty(name);
    bring_plate(&mut d, false);
    assert!(d.triangles().is_empty() && d.says("Solid"));
    d.go("click Mesh");
    until(&mut d, "a mesh", |d| d.triangles().len() == 1);
    d.s.rest().unwrap();
    d
}

#[test]
fn a_broken_file_is_repaired_and_saved() {
    let mut d = broken("net-mend");
    // the card says what is wrong, and the stage shows where
    d.until_it_reads("Found: 1 hole");
    assert_eq!(crate::nets::marks(d.app(), &crate::theme::LIGHT).len(), 3);
    let n = d.triangles()[0];
    d.go("key Esc");
    // the tools for it are in the bar now, those for faces are not
    assert!(d.app().lacks("mend").is_none() && d.app().lacks("round").is_some());
    d.tool("mend");
    d.until_it_reads("Now nothing is wrong with it");
    d.go("key Enter");
    d.holds(PLATE - bore() * 5.0);
    assert!(d.triangles()[0] >= n);
    let to = d.home.join("again.stl");
    d.go("key Ctrl E; click An older slicer");
    d.s.f.app.write_export(to.clone());
    d.s.rest().unwrap();
    until(&mut d, "the file", |_| to.exists());
    let back = app_mesh::read(app_mesh::Kind::Stl, &std::fs::read(&to).unwrap()).unwrap();
    assert_eq!(back.bodies.iter().map(|b| b.mesh.triangles.len()).sum::<usize>(), d.triangles()[0]);
}

#[test]
fn fewer_and_smoother_triangles() {
    let mut d = Desk::empty("net-fewer");
    d.tool("ball").go("type 40; key Enter").tool("tomesh").go("key Enter");
    let n = d.triangles()[0];
    d.tool("fewer").go("click 25 %");
    d.until_it_reads("On average");
    assert!(d.net().count && d.triangles()[0] <= n / 4 && d.triangles()[0] > n / 6, "{:?} of {n}", d.triangles());
    d.go("click Accuracy; type 0.5; key Enter");
    assert!(!d.net().count && d.triangles()[0] < n / 10, "{:?} of {n}", d.triangles());
    d.go("key Ctrl Z");
    assert_eq!(d.triangles(), [n]);
    d.tool("calm").go("click Set a limit");
    d.until_it_reads("On average");
    assert!(d.net().most.is_some());
    d.go("key Enter");
    assert_eq!(d.triangles(), [n]);
    assert_eq!(d.steps().len(), 3);
}

#[test]
fn cut_joined_and_made_solid() {
    let mut d = broken("net-solid");
    d.go("key Esc").tool("mend").go("key Enter");
    let v = d.volume();
    // a solid that touches it joins it
    d.tool("block").go("type 5; key Tab; type 10; key Tab; type 10; key Enter");
    assert_eq!(d.triangles().len(), 1, "{:?} {}", d.steps(), d.told());
    assert!(d.volume() > v);
    d.go("key Ctrl Z").tool("split").go("key Enter");
    assert!((d.volume() - v).abs() < 1e-6);
    d.go("key Ctrl Z").tool("unmesh").go("key Enter");
    assert!(d.triangles().is_empty());
    // its bore is round again
    assert!((d.volume() - (PLATE - std::f64::consts::PI * 125.0)).abs() < 1.0, "{}", d.volume());
    assert!(d.app().lacks("round").is_none() && d.app().lacks("mend") == Some("Needs a mesh first".into()));
}

#[test]
fn found_by_other_names() {
    let d = Desk::empty("net-names");
    for (words, id) in [("decimate", "fewer"), ("watertight", "mend"), ("fix stl", "mend"), ("denoise", "calm"), ("stl to step", "unmesh"), ("tessellate", "tomesh")] {
        let best = crate::table::TOOLS.iter().max_by(|a, b| crate::find::of_tool(words, a).total_cmp(&crate::find::of_tool(words, b))).unwrap();
        assert_eq!(best.id, id, "{words}");
    }
    for id in ["mend", "fewer", "calm", "unmesh", "tomesh"] { assert!(d.app().lacks(id).is_some(), "{id}"); }
}

#[test]
fn a_heavy_file_stays_a_mesh() {
    let mut d = Desk::empty("net-open");
    // one side of something, with waves in it
    const N: usize = 330;
    let mut s = String::from("o scan\n");
    for y in 0..=N { for x in 0..=N { s += &format!("v {x} {y} {}\n", (x as f64 * 0.1).sin() * (y as f64 * 0.07).cos() * 5.0); } }
    for y in 0..N { for x in 0..N { let a = y * (N + 1) + x + 1; let b = a + N + 1; s += &format!("f {a} {} {}\nf {a} {} {b}\n", a + 1, b + 1, b + 1); } }
    let p = file(&d, "scan.obj", s.as_bytes());
    d.s.f.app.open_path(p);
    until(&mut d, "a mesh", |d| d.triangles() == [2 * N * N]);
    d.until_it_reads("too many triangles for faces").go("key Esc").tool("fewer").go("type 5000; key Enter");
    until(&mut d, "fewer triangles", |d| (4000..=5000).contains(&d.triangles()[0]));
}

/// Real files at the desk, with the time each step takes: `FILES="a.stl b.stl" cargo test … real_files -- --ignored --nocapture`.
#[test]
#[ignore]
fn real_files() {
    for f in std::env::var("FILES").unwrap().split_whitespace() {
        let mut d = Desk::empty("net-real");
        let mut lap = std::time::Instant::now();
        let mut took = || { let t = lap.elapsed().as_secs_f64(); lap = std::time::Instant::now(); format!("{t:.1} s") };
        d.s.f.app.open_path(f.into());
        until(&mut d, "the file", |d| d.says("Triangles"));
        d.go("click Mesh");
        until(&mut d, "a mesh", |d| !d.triangles().is_empty());
        d.s.rest().unwrap();
        print!("{f}: {} triangles in {} bodies, open {}", d.triangles().iter().sum::<usize>(), d.triangles().len(), took());
        d.go("key Esc").tool("mend");
        d.until_it_reads("nothing is wrong with it|What is left");
        print!(", repair {}", took());
        d.go("key Enter").tool("fewer").go("click 5 %");
        d.until_it_reads("On average");
        println!(", to {} and measured {}, {}", d.triangles().iter().sum::<usize>(), took(), d.app().work().unwrap().shown.iter().map(|s| s.solid.body.sheet).any(|s| s).then_some("still open").unwrap_or("closed"));
    }
}
