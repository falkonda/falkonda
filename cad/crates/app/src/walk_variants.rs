//! One part in several sizes, at the desk: the table, its numbers, and all sizes side by side.
use crate::num::{N, place};
use crate::walk::Desk;
use app_doc::steps::Key;
use app_doc::{At, Part};

impl Desk {
    fn part(&self) -> &Part { &self.app().work().unwrap().part }
    /// What a row comes to: grams, and whether something does not work.
    #[track_caller]
    fn row(&self, i: usize) -> (f64, bool) { let (s, new) = self.app().work().unwrap().size_of(i).unwrap_or_else(|| panic!("row {i} came to nothing")); assert!(new, "row {i} is old"); (s.mass.unwrap_or(0.0), s.bad.is_some()) }
    /// Clicks a number in the table.
    fn cell(&mut self, i: usize, param: &str) -> &mut Self { let k = place("row", &N::Doc(At::Row(i, param.into()))); let m = self.s.f.ui.rect(k).unwrap_or_else(|| panic!("{param} of row {i} is not there")).mid(); self.go(&format!("click {} {}", m.x, m.y)) }
}
/// Grams of a block of the usual aluminium.
fn grams(w: f64, l: f64, h: f64) -> f64 { w * l * h / 1000.0 * app_doc::tables::material("al6061").density }

#[test]
fn a_part_in_several_sizes() {
    let mut d = Desk::block("sizes", 60.0, 40.0, 12.0);
    // the table is found by what other programs call it, and says how to begin
    d.go("key Ctrl K; type configurations; key Enter");
    assert!(d.app().work().unwrap().table.open && d.says("New parameter"), "no table");
    // the width gets a name
    d.s.f.app.new_param(Some((At::Step(1, Key::new("w")), 60.0)));
    d.go("wait 100; type wide; key Enter");
    assert_eq!(d.part().params[0].id, "wide");
    d.go("click Add a variant; type Long; key Enter");
    assert_eq!(d.part().variants.iter().map(|q| q.name.as_str()).collect::<Vec<_>>(), ["Standard", "Long"]);
    assert_eq!(d.part().variant, Some(0));
    let one = grams(60.0, 40.0, 12.0);
    assert!((d.row(0).0 - one).abs() < 1e-6 && (d.row(1).0 - one).abs() < 1e-6, "{:?} {:?}", d.row(0), d.row(1));

    // a number of its own: only that row changes, the part on the stage does not
    d.cell(1, "wide").go("type 90; key Enter");
    d.holds(28800.0);
    assert!((d.row(0).0 - one).abs() < 1e-6 && (d.row(1).0 - grams(90.0, 40.0, 12.0)).abs() < 1e-6, "{:?}", d.row(1));
    assert!(d.says("90 × 40 × 12"), "the size of the row is not there");
    // what cannot be built says so in its row, and only there
    d.cell(1, "wide").go("type 0; key Enter");
    assert!(d.row(1).1 && !d.row(0).1);
    d.go("key Ctrl Z");
    assert_eq!(d.part().text(&At::Row(1, "wide".into())).as_deref(), Some("90"));

    // the row becomes the part, and one step back it is not any more
    d.go("click Long");
    d.holds(90.0 * 40.0 * 12.0);
    d.go("key Ctrl Z");
    d.holds(28800.0);
    assert_eq!(d.part().variant, Some(0));

    // all of them side by side, and one that is clicked is the part, without anything moving
    d.go("click See all of them");
    let w = d.app().work().unwrap();
    assert_eq!((w.table.beside.len(), w.table.items.clone()), (1, vec![1]));
    let by = w.table.beside[0].1;
    assert!(by.y < -40.0 && by.x == 0.0 && by.z == 0.0, "{by:?}");
    let p = d.on(by.x + 20.0, by.y, by.z + 12.0);
    d.go(&format!("move {} {}", p.x, p.y));
    assert_eq!(d.app().work().unwrap().table.hot, Some(1));
    d.go(&format!("click {} {}", p.x, p.y));
    d.holds(90.0 * 40.0 * 12.0);
    let q = d.on(20.0, 0.0, 12.0);
    assert!((q.x - p.x).hypot(q.y - p.y) < 1.5, "the part jumped from {p:?} to {q:?}");
    assert_eq!(d.app().work().unwrap().table.items, [0]);

    // a tool has the stage for itself
    d.go("key F");
    assert!(d.app().work().unwrap().table.items.is_empty());
    d.go("key Esc");
    assert_eq!(d.app().work().unwrap().table.items.len(), 1);
    // Escape closes the table, and the stage is as high as before
    let low = d.app().stage().h;
    d.go("key Esc");
    assert!(!d.app().work().unwrap().table.open && d.app().stage().h > low + 100.0 && d.app().work().unwrap().table.items.is_empty());
}

/// A number that is the same everywhere, sums in a row, and a row that goes.
#[test]
fn rows_have_sums_and_can_go() {
    let mut d = Desk::block("rows", 60.0, 40.0, 12.0);
    for (k, v, name) in [("w", 60.0, "wide"), ("l", 40.0, "deep")] { d.s.f.app.new_param(Some((At::Step(1, Key::new(k)), v))); d.go(&format!("wait 100; type {name}; key Enter")); }
    d.s.f.app.show_table(true);
    d.go("wait 50; click Add a variant; type Long; key Enter");
    d.cell(1, "wide").go("type deep*3; key Enter");
    assert!((d.row(1).0 - grams(120.0, 40.0, 12.0)).abs() < 1e-6, "{:?}", d.row(1));
    // a shared number still counts for both of them
    d.cell(0, "deep").go("type 50; key Enter");
    assert!(d.part().differs("deep"));
    assert!((d.row(0).0 - grams(60.0, 50.0, 12.0)).abs() < 1e-6 && (d.row(1).0 - grams(120.0, 40.0, 12.0)).abs() < 1e-6, "{:?} {:?}", d.row(0), d.row(1));
    d.holds(60.0 * 50.0 * 12.0);
    let m = d.s.f.ui.rect(place("row", &N::Doc(At::Row(0, "deep".into())))).unwrap().mid();
    d.go(&format!("right {} {}; click The same in every variant", m.x, m.y));
    assert!(!d.part().differs("deep"));
    assert!((d.row(1).0 - grams(150.0, 50.0, 12.0)).abs() < 1e-6, "{:?}", d.row(1));
    // a round that is a sum goes round in a circle: refused, and the field stays open
    d.cell(1, "deep").go("type wide/3; key Enter");
    assert!(d.app().typing.is_some() && !d.part().differs("deep"));
    d.go("key Esc");
    // the row in use goes, the other one is the part
    d.go("click Long; wait 200");
    let m = d.s.f.ui.rect(app_ui::el::key(("size", 1usize))).expect("the row is not there");
    d.go(&format!("right {} {}; click Delete", m.x + 60.0, m.mid().y));
    assert_eq!((d.part().variants.len(), d.part().variant), (1, Some(0)));
    d.holds(60.0 * 50.0 * 12.0);
}

/// The sample part has three sizes, and every one of them works.
#[test]
fn the_sample_in_its_sizes() {
    let mut d = Desk::new("sample-sizes");
    d.go("sample; click Table; wait 300");
    let is: Vec<f64> = (0..3).map(|i| { let (g, bad) = d.row(i); assert!(!bad); g }).collect();
    let k = app_doc::tables::material("al6061").density / 1000.0;
    for (g, v) in is.iter().zip([131_432.1, 139_226.8, 145_643.3]) { assert!((g - v * k).abs() < 0.01, "{is:?}"); }
}
#[test]
fn a_new_number_is_asked_for_its_name_and_then_its_value() {
    let mut d = Desk::block("fresh", 60.0, 40.0, 12.0);
    d.go("key Ctrl K; type New parameter; key Enter; type wall; key Enter; type 3; key Enter");
    assert_eq!((d.part().params[0].id.as_str(), d.param("wall")), ("wall", 3.0));
    // a name given later leaves the value alone
    d.go("double wall; type rim; key Enter; key Esc");
    assert_eq!((d.part().params[0].id.as_str(), d.param("rim")), ("rim", 3.0));
}

/// A block with a number for its width, a boss on it and corners of the boss that stand or fall with it.
fn bossed(name: &str) -> (Desk, u32) {
    use app_doc::steps::*;
    let mut d = Desk::block(name, 60.0, 40.0, 12.0);
    d.s.f.app.new_param(Some((At::Step(1, Key::new("w")), 60.0)));
    d.go("wait 100; type wide; key Enter");
    let mut boss = 0;
    d.s.f.app.alter(|p| { boss = p.add(Does::Simple(Simple { w: 10.0.into(), l: 10.0.into(), h: 20.0.into(), ..Simple::default() })); p.step_mut(boss).unwrap().name = "Boss".into(); });
    d.go("wait 300");
    let on = { let w = d.app().work().unwrap(); let s = &w.shown[0].solid; (0..s.body.edges().unwrap().len()).filter_map(|i| app_engine::pick_edge(s, i)).filter(|q| matches!(q, Pick::Edge(e) if e.near[2] > 15.0 && e.near[2] < 19.0)).collect::<Vec<_>>() };
    assert_eq!(on.len(), 4);
    d.s.f.app.alter(|p| { let r = p.add(Does::Round(Round { at: on, r: 2.0.into(), ..Round::default() })); p.step_mut(r).unwrap().name = "Corners".into(); });
    d.go("wait 300");
    (d, boss)
}
const ROUNDS: f64 = (4.0 - std::f64::consts::PI) * 4.0;
fn heavy(w: f64, boss: bool, id: &str) -> f64 { (w * 40.0 * 12.0 + if boss { (100.0 - ROUNDS) * 8.0 } else { 0.0 }) / 1000.0 * app_doc::tables::material(id).density }

/// The whole way: a table out of a spreadsheet, what it comes to, its columns, and back into the spreadsheet.
#[test]
fn a_table_from_a_spreadsheet() {
    let (mut d, boss) = bossed("spread");
    // the way is on the screen, and it is found by the name of the other program
    d.go("key Ctrl K; type excel; key Enter; wait 100");
    assert!(d.says("Paste a table") && d.says("Open a CSV file"), "{}", d.told());
    d.s.f.ui.copy("Name\twide\tBoss\tMaterial\tRemark\r\nS\t40\tyes\tSteel\tour smallest\r\nM\t60\tno\tSteel\t\r\nL\t90,5\tyes\tPETG\t\r\nBad\t0\tyes\tPETG\t\r\n".into());
    d.go("click Paste a table; wait 50");
    assert!(d.told().contains("4 sizes came in") && d.told().contains("Left out: Remark"), "{}", d.told());
    d.go("wait 1000");
    let p = d.part();
    assert_eq!((p.variants.len(), p.variant, p.off_in(1, boss), p.stuff_in(2)), (4, Some(0), true, "petg"));
    for (i, (w, b, m)) in [(40.0, true, "steel"), (60.0, false, "steel"), (90.5, true, "petg")].into_iter().enumerate() { let (g, bad) = d.row(i); assert!(!bad && (g - heavy(w, b, m)).abs() < 1e-6, "{i}: {g}"); }
    assert!(d.row(3).1 && d.says("also without Corners"));
    assert!((d.volume() - (40.0 * 480.0 + (100.0 - ROUNDS) * 8.0)).abs() < 1e-6);
    // Ctrl C and Ctrl V give back the same, whatever stands beside it
    let was = d.part().clone();
    d.go("key Ctrl C");
    let t = d.s.f.ui.pasted().unwrap();
    assert!(t.starts_with("Name\twide\tBoss\tMaterial\tMass (g)\tSize X") && t.lines().count() == 5, "{t}");
    d.go("key Ctrl V; wait 300");
    assert!(d.told().contains("4 rows taken over") && !d.told().contains("Left out"), "{}", d.told());
    assert_eq!(d.part(), &was);
    // a file, as Excel writes it here and in Germany
    let f = d.home.join("sizes.csv");
    d.app().write_sizes(&f).unwrap();
    d.s.f.app.read_sizes(&f);
    assert_eq!(d.part(), &was);
    std::fs::write(&f, b"Gr\xf6\xdfe;wide;Boss\r\nXL;120,25;nein\r\n").unwrap();
    d.s.f.app.read_sizes(&f);
    assert!(d.told().contains("write yes or no"), "{}", d.told());
    assert_eq!(d.part(), &was);
    std::fs::write(&f, "Name;wide;Boss\r\nXL;120,25;no\r\n").unwrap();
    d.s.f.app.read_sizes(&f);
    d.go("wait 600");
    assert!((d.row(4).0 - heavy(120.25, false, "steel")).abs() < 1e-6 && d.part().variants.len() == 5);
    d.go("key Ctrl Z; wait 300");
    assert_eq!(d.part(), &was);

    // cells over a number that is open
    d.s.f.ui.copy("41\n61\n".into());
    d.cell(0, "wide").go("key Ctrl V; wait 500");
    assert!((d.row(0).0 - heavy(41.0, true, "steel")).abs() < 1e-6 && (d.row(1).0 - heavy(61.0, false, "steel")).abs() < 1e-6);
    // one word is only text for the field
    d.s.f.ui.copy("45".into());
    d.cell(0, "wide").go("key Ctrl V; key Enter; wait 500");
    assert!((d.row(0).0 - heavy(45.0, true, "steel")).abs() < 1e-6);

    // a step is switched in one row, and its column goes again
    let k = d.s.f.ui.rect(app_ui::el::key(("size step", 0usize, boss))).expect("no switch").mid();
    d.go(&format!("click {} {}; wait 500", k.x, k.y));
    assert!(d.part().off_in(0, boss) && d.part().step(boss).unwrap().off && (d.row(0).0 - heavy(45.0, false, "steel")).abs() < 1e-6);
    // switched in the list of steps, it is the row in use that changes
    d.s.f.app.switch_step(boss);
    d.go("wait 300");
    assert!(!d.part().off_in(0, boss) && d.part().off_in(1, boss));
    let k = d.s.f.ui.rect(app_ui::el::key(("size stuff", 1usize))).expect("no material").mid();
    d.go(&format!("click {} {}; click Brass CW603N; wait 500", k.x, k.y));
    assert!((d.row(1).0 - heavy(61.0, false, "brass")).abs() < 1e-6 && d.part().material == "steel");
    let k = d.s.f.ui.rect(app_ui::el::key(("size col", 2usize))).expect("no column").mid();
    d.go(&format!("click {} {}", k.x, k.y));
    d.go("click The same in every variant; wait 500");
    assert!(!d.part().stuffs() && (d.row(2).0 - heavy(90.5, true, "steel")).abs() < 1e-6);
    // and comes back by the menu
    d.go("click Add a column; click Material");
    assert!(d.part().stuffs());
    d.go("click Add a column; click A step, in it or not; click Corners");
    assert_eq!(d.part().cols().len(), 4);
}

/// Everything that is pasted by mistake says so, and nothing changes.
#[test]
fn a_wrong_paste_changes_nothing() {
    let (mut d, _) = bossed("wrong-paste");
    d.s.f.app.show_table(true);
    d.go("wait 100");
    let was = d.part().clone();
    for (t, say) in [("just words", "no table"), ("", "nothing to paste"), ("Name\twide\nA\tabc\n", "A, wide"), ("Name\twide\nA\t1\nA\t2\n", "Two rows")] {
        d.s.f.ui.copy(t.into());
        d.go("click From a spreadsheet; click Paste a table; wait 50");
        assert!(d.told().contains(say), "{t:?}: {}", d.told());
        assert_eq!(d.part(), &was);
    }
    std::fs::write(d.home.join("a.csv"), b"PK\x03\x04rest").unwrap();
    let f = d.home.join("a.csv");
    d.s.f.app.read_sizes(&f);
    assert!(d.told().contains("workbook"), "{}", d.told());
}

/// Long tables only make the rows in sight, and every row can be reached.
#[test]
fn three_hundred_sizes() {
    let mut d = Desk::block("many", 60.0, 40.0, 12.0);
    d.s.f.app.new_param(Some((At::Step(1, Key::new("w")), 60.0)));
    d.go("wait 100; type wide; key Enter");
    let t: String = std::iter::once("Name\twide\n".to_string()).chain((0..300).map(|i| format!("N{i}\t{}\n", 40 + i))).collect();
    let start = std::time::Instant::now();
    d.s.f.app.take_sizes(&t);
    d.go("wait 100");
    println!("300 rows: {:.0} ms until all are there", start.elapsed().as_secs_f64() * 1e3);
    for i in [0, 7, 150, 299] { assert!((d.row(i).0 - grams(40.0 + i as f64, 40.0, 12.0)).abs() < 1e-6); }
    assert!(d.says("N2") && !d.says("N150"));
    let start = std::time::Instant::now();
    for _ in 0..20 { d.s.f.view(); }
    println!("one view: {:.2} ms", start.elapsed().as_secs_f64() * 50.0);
    let k = d.s.f.ui.rect(app_ui::el::key("sizes")).unwrap().mid();
    d.go(&format!("move {} {}; wheel 900; wait 300", k.x, k.y));
    assert!(!d.says("N2") && d.says("N25"), "it did not scroll: {}", d.told());
    d.s.f.app.add_size(None);
    d.go("wait 100; type Last; key Enter; wait 300");
    assert!(d.says("Last") && d.part().variants.len() == 301);
    d.go("wait 600");
    let start = std::time::Instant::now();
    d.cell(300, "wide").go("type 33; key Enter; wait 50");
    while d.app().work().unwrap().size_of(300).is_none() { d.go("wait 20"); }
    println!("one row of 301 changed: {:.0} ms until it is there", start.elapsed().as_secs_f64() * 1e3);
    assert!((0..300).all(|i| d.app().work().unwrap().size_of(i).is_some_and(|s| s.1)), "the others are worked out again");
    assert!((d.row(300).0 - grams(33.0, 40.0, 12.0)).abs() < 1e-6);
}

/// An assembly names a size by a number that stays: rows may move and go, and the size in it is still the same one.
#[test]
fn an_assembly_keeps_its_size() {
    use app_doc::app_joint::Place;
    use app_doc::assembly::{Assembly, Comp, Of};
    let (mut d, _) = bossed("kept-size");
    d.s.f.app.take_sizes("n\twide\tMaterial\nS\t40\tSteel\nM\t60\tBrass\nL\t90\tPETG");
    let part = d.app().work().unwrap().id;
    let of = |row| Comp { of: Of::Part(part), row, ..Comp::default() };
    let mut a = Assembly::new("Stand");
    a.insert("Small", of(Some(0)), Place::HOME);
    let big = a.insert("Big", of(Some(2)), Place::shift(0.0, 60.0, 0.0));
    let id = d.s.f.app.add_assembly(a);
    d.s.f.app.go(Some(id));
    d.go("wait 1500");
    let told = |d: &Desk| { let mut l: Vec<(String, String, i64)> = d.app().parts_told().into_iter().map(|t| (t.name.into(), t.material.into(), (t.grams.unwrap_or(0.0) * 1e3).round() as i64)).collect(); l.sort(); l };
    let g = |w, id| (heavy(w, true, id) * 1e3).round() as i64;
    let was = told(&d);
    let name = d.app().works.iter().find(|w| w.id == part).unwrap().part.name.clone();
    assert_eq!(was, [(format!("{name}, L"), "PETG, printed".into(), g(90.0, "petg")), (format!("{name}, S"), "Steel S355".into(), g(40.0, "steel"))]);
    // a size that is in use can't go, and the way to where it is used is offered
    d.s.f.app.go(Some(part));
    d.s.f.app.show_table(true);
    d.s.f.app.delete_size(2);
    assert!(d.told().contains("Stand has this size in it") && d.part().variants.len() == 3, "{}", d.told());
    // another one goes, and the rest changes its order
    d.s.f.app.delete_size(1);
    d.s.f.app.alter(|p| p.move_variant(1, 0));
    assert_eq!(d.part().variants.iter().map(|q| q.name.as_str()).collect::<Vec<_>>(), ["L", "S"]);
    d.s.f.app.go(Some(id));
    d.go("wait 1500");
    assert_eq!(told(&d), was);
    // on the screen the right one is chosen, and another one can be
    let comp = d.app().asm().unwrap().doc.mech.components().iter().find(|c| c.id == big).unwrap().id;
    d.s.f.app.asm_pick(Some(crate::asm::On::Comp(comp)), false);
    d.go("wait 100; click L; click S; wait 1000");
    assert_eq!(told(&d), [(format!("{name}, S"), "Steel S355".into(), g(40.0, "steel"))]);
    d.go("key Ctrl Z; wait 1000");
    assert_eq!(told(&d), was);
    // and after the file was written and read
    let p = app_doc::Project::read(&d.app().project().write()).unwrap();
    assert_eq!(p.items.iter().find(|i| i.id == part).unwrap().part().unwrap().size_no(2).unwrap().name, "L");
    d.s.f.app.go(Some(id));
    d.go("click L; click Open the table of sizes; wait 300");
    assert!(d.app().work().unwrap().id == part && d.app().work().unwrap().table.open);
}

/// One drawing for all sizes: a list with what they differ in, which follows the table.
#[test]
fn a_drawing_lists_all_sizes() {
    let (mut d, _) = bossed("paper-sizes");
    d.s.f.app.take_sizes("n\twide\tBoss\tMaterial\nS\t40\tyes\tSteel\nM\t60\tno\tBrass\nL\t90\tyes\tPETG");
    d.go("wait 500");
    d.s.f.app.open_paper();
    d.go("wait 800; click Tables; wait 50; click Sizes; wait 1500");
    let rows = |d: &Desk| { let s = d.app().sheet_now().unwrap().clone(); let id = s.tables.first().unwrap_or_else(|| panic!("no table: {}", d.told())).id; s.table_rows(&d.app().paper().unwrap().solids.clone().unwrap(), id) };
    let l = rows(&d);
    println!("{l:?}");
    assert_eq!(l[0], ["Size", "wide", "Boss", "Material", "Mass"]);
    assert_eq!((&l[1][..4], &l[2][..4]), (&["S", "40", "Yes", "Steel S355"].map(String::from)[..], &["M", "60", "–", "Brass CW603N"].map(String::from)[..]));
    assert!(l[1..].iter().all(|r| r[4].chars().next().is_some_and(|c| c.is_ascii_digit())), "{l:?}");
    if let Ok(to) = std::env::var("SHOTS") { d.go(&format!("wait 300; shot {to}/sizes-on-paper.png")); };
    // a change of the table is there as well
    d.s.f.app.alter(|p| { p.set_text(&At::Row(1, "wide".into()), "66").unwrap(); });
    d.go("wait 1500");
    assert_eq!(rows(&d)[2][1], "66");
    assert!(!d.says("The table Sizes reaches"), "{}", d.told());
}

/// Every size in a file of its own, those that don't work named, and one alone named after it.
#[test]
fn all_sizes_go_out_as_files() {
    let (mut d, _) = bossed("out-sizes");
    d.s.f.app.take_sizes("n\twide\tBoss\nM8/a\t40\tyes\nM8:a\t60\tno\nFlat\t0\tno");
    d.go("wait 500");
    let dir = d.home.join("out");
    std::fs::create_dir_all(&dir).unwrap();
    d.s.f.app.open_export();
    d.go("wait 300; click Another CAD program or a machine shop; wait 50");
    assert!(d.says("Only the size that shows"));
    d.go("click All 3 sizes; wait 50");
    assert!(d.says("One file for each size, named after it"));
    d.s.f.app.write_every(dir.join("Block.step"));
    d.go("wait 1500");
    let mut l: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|f| f.unwrap().file_name().to_string_lossy().into_owned()).collect();
    l.sort();
    assert_eq!(l, ["Block M8-a 2.step", "Block M8-a.step"]);
    assert!(d.told().contains("2 files are in") && d.told().contains("Not written: Flat"), "{}", d.told());
    // what is in them has the size in its name
    let t = std::fs::read_to_string(dir.join("Block M8-a 2.step")).unwrap();
    assert!(t.contains("M8:a"), "the name of the size is not in the file");
    assert_eq!(d.part().called(), format!("{} M8/a", d.part().name));
}

/// The command does the same without a window.
#[test]
fn the_command_for_all_sizes() {
    let (d, _) = bossed("command-sizes");
    std::fs::create_dir_all(&d.home).unwrap();
    let f = |n: &str| d.home.join(n).to_string_lossy().into_owned();
    std::fs::write(f("part.cad"), d.app().project().write()).unwrap();
    std::fs::write(f("in.csv"), "Name,wide,Boss\nS,40,yes\nL,90,no\n").unwrap();
    let run = |l: &[&str]| crate::sizes::command(&l.iter().map(|s| (*s).to_string()).collect::<Vec<_>>());
    assert!(run(&[&f("part.cad")]).unwrap_err().contains("only one size"));
    run(&[&f("part.cad"), "--table", &f("in.csv"), "--csv", &f("out.csv"), "--step", &f("all"), "--stl", &f("all"), "--3mf", &f("all"), "--save", &f("new.cad")]).unwrap();
    assert_eq!(std::fs::read_dir(f("all")).unwrap().count(), 6);
    let t = std::fs::read_to_string(f("out.csv")).unwrap();
    let g: f64 = app_doc::sizes::cells(&t).0[2][3].parse().unwrap();
    assert!((g - heavy(90.0, false, "al6061")).abs() < 1e-3, "{t}");
    run(&[&f("new.cad")]).unwrap();
    // a size that doesn't work is an error of the command, after everything else was done
    std::fs::write(f("bad.csv"), "Name,wide\nS,0\n").unwrap();
    let e = run(&[&f("new.cad"), "--table", &f("bad.csv")]).unwrap_err();
    assert!(e.contains("One size does not work") && e.contains("S: "), "{e}");
    assert!(run(&[&f("new.cad"), "--part", "Nobody"]).unwrap_err().contains("Nobody"));
}
