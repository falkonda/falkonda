//! Flat parts on sheets, the way somebody at the desk would lay them out: from an assembly to the files for the laser.
use crate::nest::Page;
use crate::walk::Desk;
use app_doc::Part;
use app_doc::app_joint::Place;
use app_doc::app_sketch::Sketch;
use app_doc::assembly::{Assembly, Comp, Of};
use app_doc::file::{Project, What};
use app_doc::steps::{Blend, Does, Drawing, Extrude, Outline, Simple, Sketch as Drawn};
use kern_math::Vec2;

fn part(name: &str, stuff: &str) -> Part { let mut p = Part::new(name); p.material = stuff.into(); p }
fn plate(p: &mut Part, at: [f64; 2], s: [f64; 3], r: f64) { p.add(Does::Simple(Simple { x: at[0].into(), y: at[1].into(), w: s[0].into(), l: s[1].into(), h: s[2].into(), r: r.into(), ..Simple::default() })); }
fn disc(p: &mut Part, d: f64, h: f64) { p.add(Does::Simple(Simple { shape: Outline::Circle, d: d.into(), h: h.into(), ..Simple::default() })); }
fn bore(p: &mut Part, at: [f64; 2], d: f64) { p.add(Does::Simple(Simple { shape: Outline::Circle, x: at[0].into(), y: at[1].into(), d: d.into(), h: 60.0.into(), flip: true, result: Blend::Cut, ..Simple::default() })); }
fn corner(p: &mut Part, l: &[[f64; 2]], h: f64) {
    let mut s = Sketch::new();
    let at: Vec<_> = l.iter().map(|q| s.add_point(Vec2::new(q[0], q[1])).unwrap()).collect();
    for i in 0..at.len() { s.line(at[i], at[(i + 1) % at.len()]).unwrap(); }
    let of = p.add(Does::Sketch(Drawn { draw: Drawing(s), ..Default::default() }));
    p.add(Does::Extrude(Extrude { of, h: h.into(), ..Default::default() }));
}
/// A rack out of 3 mm steel with a cover of acrylic, a post that is no sheet, and screws. `n` times as many small parts.
pub fn rack(n: usize) -> Project {
    let mut p = Project::new("Rack");
    let mut l: Vec<(u32, String, usize)> = vec![];
    let mut put = |p: &mut Project, q: Part, n: usize| { let name = q.name.clone(); let id = p.add(What::Part(q)); l.push((id, name, n)); };
    let mut q = part("Side", "s235"); plate(&mut q, [0.0, 0.0], [420.0, 300.0, 3.0], 20.0); for x in [-105.0, 105.0] { bore(&mut q, [x, 0.0], 130.0); } for (x, y) in [(-190.0, -130.0), (190.0, -130.0), (-190.0, 130.0), (190.0, 130.0)] { bore(&mut q, [x, y], 9.0); } put(&mut p, q, 2);
    let mut q = part("Shelf", "s235"); plate(&mut q, [0.0, 0.0], [380.0, 200.0, 3.0], 5.0); for x in [-150.0, -75.0, 0.0, 75.0, 150.0] { bore(&mut q, [x, 0.0], 30.0); } put(&mut p, q, 3);
    let mut q = part("Gusset", "s235"); corner(&mut q, &[[0.0, 0.0], [90.0, 0.0], [90.0, 14.0], [14.0, 90.0], [0.0, 90.0]], 3.0); bore(&mut q, [22.0, 22.0], 8.0); put(&mut p, q, 6 * n);
    let mut q = part("Bracket", "s235"); corner(&mut q, &[[0.0, 0.0], [70.0, 0.0], [70.0, 22.0], [22.0, 22.0], [22.0, 55.0], [0.0, 55.0]], 3.0); bore(&mut q, [58.0, 11.0], 6.0); bore(&mut q, [11.0, 44.0], 1.2); put(&mut p, q, 8 * n);
    let mut q = part("Ring", "s235"); disc(&mut q, 100.0, 3.0); bore(&mut q, [0.0, 0.0], 62.0); put(&mut p, q, 2 * n);
    let mut q = part("Tab", "s235"); plate(&mut q, [0.0, 0.0], [34.0, 16.0, 3.0], 4.0); bore(&mut q, [0.0, 0.0], 5.0); put(&mut p, q, 8 * n);
    let mut q = part("Cover", "pmma"); plate(&mut q, [0.0, 0.0], [300.0, 180.0, 4.0], 12.0); bore(&mut q, [0.0, 60.0], 20.0); put(&mut p, q, 1);
    let mut q = part("Post", "steel"); plate(&mut q, [0.0, 0.0], [40.0, 40.0, 130.0], 0.0); put(&mut p, q, 1);
    let mut q = part("Screw M5", "steel"); disc(&mut q, 9.0, 3.0); put(&mut p, q, 4);
    let mut a = Assembly::new("Rack");
    let mut k = 0.0;
    for (id, name, n) in l { for _ in 0..n { a.insert(&name, Comp { of: Of::Part(id), ..Comp::default() }, Place::shift(0.0, 0.0, 10.0 * k)); k += 1.0; } }
    p.add(What::Assembly(a));
    p
}
impl Desk {
    pub fn rack(name: &str, n: usize) -> Self {
        let mut d = Self::new(name);
        std::fs::create_dir_all(&d.home).unwrap();
        let f = d.home.join("rack.cad");
        rack(n).save_to(&f).unwrap();
        if let Ok(to) = std::env::var("SHOTS") { std::fs::copy(&f, format!("{to}/rack-{n}.cad")).unwrap(); }
        d.go(&format!("open {}; wait 1500", f.display()));
        if d.app().asm().is_none() { let id = d.app().works.iter().find(|w| w.asm.is_some()).unwrap().id; d.s.f.app.go(Some(id)); d.go("wait 1500"); }
        // the tests need no long search
        d.s.f.app.set.cut.secs = 2.0;
        d.go("key Esc; wait 200");
        d.pic_of(&format!("rack-{n}"));
        d
    }
    fn nest(&self) -> &Page { self.app().nests().expect("the page is open") }
    fn nest_told(&self) -> String { crate::nest::report(self.app(), None).unwrap() }
    /// Whether a text on the screen holds these words.
    fn tells(&self, words: &str) -> bool { self.s.f.ui.tree.n.iter().any(|e| matches!(&e.kind, app_ui::el::Kind::Text(q) if q.spans.iter().map(|s| s.text.as_str()).collect::<String>().contains(words))) }
    fn pic_of(&mut self, name: &str) { if let Ok(to) = std::env::var("SHOTS") { self.go(&format!("shot {to}/{name}.png")); } }
}

/// From the button beside the assembly to files on the disk, with nothing chosen on the way.
#[test]
fn an_assembly_goes_onto_sheets() {
    let mut d = Desk::rack("nest-rack", 2);
    assert!(d.says("Nest"), "a beginner finds it beside the assembly");
    d.go("click Nest; wait 300");
    d.pic_of("nest");
    let told = d.nest_told();
    for s in ["Flat parts", "Side", "Gusset", "Not on a sheet", "Post", "Cutting time", "Laser", "Sheet used", "Save 2 files"] { assert!(d.says(s), "{s} is not there: {told}"); }
    assert_eq!(d.nest().lots.len(), 3, "steel, acrylic and the screws, which are left out: {told}");
    let l = &d.nest().lots[0];
    let q = l.done.as_ref().unwrap();
    // 2 sides, 3 shelves, 12 gussets, 16 brackets, 4 rings and 16 tabs; the screws are bought
    assert_eq!((q.nest.parts(), q.nest.sheets.len(), l.thick), (53, 1, 3.0), "{told}");
    assert!(q.nest.sheets[0].spots.iter().any(|s| s.inside.is_some()), "small parts lie in the large holes: {told}");
    // a hole of 1.2 mm in 3 mm steel is not cut well, and that is said
    assert!(d.tells("smaller than this machine cuts well") || d.tells("Show it"), "{told}");
    // the files
    let to = d.home.join("out");
    let all = crate::nest::report(d.app(), Some(&to)).unwrap();
    let files: Vec<_> = std::fs::read_dir(&to).unwrap().map(|f| f.unwrap().path()).collect();
    assert_eq!(files.len(), 2, "{all}");
    let steel = files.iter().find(|f| f.to_string_lossy().contains("S235")).unwrap();
    let text = std::fs::read_to_string(steel).unwrap();
    for s in ["OUTER", "INNER", "POLYLINE"] { assert!(text.contains(s), "{s}"); }
    d.go("key Esc; wait 300");
    assert!(d.app().nests().is_none() && d.app().asm().is_some());
}

/// Two hundred parts out of a real assembly, none touching another, by a check of its own.
#[test]
fn two_hundred_parts() {
    let mut d = Desk::rack("nest-many", 8);
    d.go("click Nest; wait 300");
    let q = d.nest().lots[0].done.clone().unwrap();
    assert!(q.nest.parts() >= 197, "{}", d.nest_told());
    assert_eq!(app_nest::wrong(&q.nest, &q.ask), vec![]);
    d.pic_of("nest-200");
}

/// What is chosen on the page changes the sheet at once.
#[test]
fn choices_count() {
    let mut d = Desk::rack("nest-choices", 1);
    d.go("click Nest; wait 300");
    let laser = d.nest().lots[0].done.clone().unwrap();
    // water needs far longer
    d.go("click Water; wait 300");
    let water = d.nest().lots[0].done.clone().unwrap();
    assert!(water.bill.secs > 3.0 * laser.bill.secs, "{} and {}", water.bill.secs, laser.bill.secs);
    d.go("click Laser; wait 300");
    // names are engraved
    let marks = |d: &Desk| d.nest().lots[0].done.as_ref().unwrap().jobs[0].mark;
    assert!(marks(&d) < 1e-9);
    d.go("click Engrave names; wait 300");
    assert!(marks(&d) > 500.0);
    d.pic_of("nest-names");
    // one more of everything, and one part left out
    d.s.f.app.nest_number("nest sets", 2.0);
    let i = d.nest().flats.iter().position(|f| f.name == "Side").unwrap();
    d.s.f.app.nest_toggle(i);
    d.go("wait 300");
    let n = d.nest().lots[0].done.as_ref().unwrap().nest.parts();
    assert_eq!(n, 2 * (3 + 6 + 8 + 2 + 8), "{}", d.nest_told());
    assert!(d.says("left out"));
    // prices
    d.s.f.app.nest_number("nest price", 4000.0);
    d.s.f.app.nest_number("nest hour", 1200.0);
    d.go("wait 300");
    let b = d.nest().lots[0].done.as_ref().unwrap().bill;
    assert!(b.sheets >= 4000.0 && b.machine > 0.0 && d.says("Cost"), "{b:?}");
    // what is left is kept, and used up first the next time
    assert!(d.says("Left over"), "{}", d.nest_told());
    d.go("click Keep it; wait 200");
    assert!(d.says("noted") && d.app().set.cut.rests.len() == 1);
    d.go("key Esc; wait 200; click Nest; wait 300");
    let q = d.nest().lots[0].done.clone().unwrap();
    assert!(q.ask.stock[q.nest.sheets[0].stock].rest, "{}", d.nest_told());
    assert!(d.tells("Kept piece"));
}

/// Watching it cut, looking at one part, and going from sheet to sheet.
#[test]
fn looking_around() {
    let mut d = Desk::rack("nest-look", 1);
    d.go("click Nest; wait 300; key Space; wait 4000");
    assert!(d.nest().play.is_some());
    d.pic_of("nest-play");
    d.go("key Esc; wait 100");
    assert!(d.nest().play.is_none());
    d.go("click Bracket; wait 200");
    assert!(d.nest().sel.is_some() && d.says("Openings"));
    d.pic_of("nest-part");
    d.go("key Right; wait 200");
    assert_eq!(d.nest().at, (1, 0), "the cover of acrylic");
    assert!(d.says("Acrylic (PMMA), 4 mm") && d.nest().sel.is_none(), "the bracket lies on another sheet");
    d.go("dark; wait 100");
    d.pic_of("nest-dark");
    // a part that does not fit says so
    d.s.f.app.nest_set(|c| (c.w, c.h) = (250.0, 150.0));
    d.go("wait 300");
    assert!(d.tells("does not fit on a sheet"), "{}", d.nest_told());
}

/// A single part, and one that is no sheet.
#[test]
fn a_part_alone() {
    let mut d = Desk::block("nest-one", 90.0, 60.0, 4.0);
    d.go("wait 500; key Esc; wait 300");
    assert!(d.says("Cut from sheets") || d.says("Nest"), "{}", d.told());
    d.go("click Nest; wait 300");
    assert_eq!(d.nest().lots[0].done.as_ref().unwrap().nest.parts(), 1);
    d.pic_of("one");
    assert!(d.says("Aluminium 6061-T6, 4 mm"));
    d.go("key Esc; wait 200; key Ctrl K; type sigmanest; wait 200");
    assert!(d.says("Nest"), "found by the name of another program");
    let mut d = Desk::block("nest-cube", 40.0, 40.0, 40.0);
    d.go("wait 500; key Esc; wait 300");
    assert!(!d.says("Nest"));
    d.s.f.app.start("nest");
    d.go("wait 300");
    assert!(d.says("Nothing here is flat") && d.tells("a piece of a bar"));
}
