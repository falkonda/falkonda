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
