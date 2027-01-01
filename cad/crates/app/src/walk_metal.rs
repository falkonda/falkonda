//! Sheet metal, made the way somebody at the desk would, down to the file for the laser.
use crate::metal::report;
use crate::walk::Desk;
use app_doc::metal::{Curl, Form, Seat};
use app_doc::steps::{Does, Num};
use std::f64::consts::PI;

const K: f64 = 0.44;
impl Desk {
    /// A sheet of 100 by 60, 2 thick, around the middle.
    pub fn a_sheet(&mut self) -> &mut Self { self.tool("plate").go("type 2; key Tab; type 100; key Tab; type 60; key Enter; wait 300") }
    /// Its sides folded up, all four.
    pub fn a_tray(&mut self) -> &mut Self { self.a_sheet().tool("flange").go("click All sides; type 20; key Enter; wait 300") }
}

/// A side by a click on an edge, one by its narrow face, and a click takes one away again.
#[test]
fn sides_come_from_clicks() {
    let mut d = Desk::empty("sides");
    d.a_sheet();
    d.holds(12000.0);
    let v = d.volume();
    d.tool("flange");
    // the narrow face at the front stands for its edge
    d.hit(0.0, -30.0, 1.0);
    let edges = |d: &Desk| d.app().tool_step().map_or(0, |s| if let Does::Flange(q) = &s.does { q.edges.len() } else { 0 });
    assert_eq!(edges(&d), 1, "{}", d.told());
    d.go("type 20; wait 300");
    assert!(d.volume() > v + 100.0 * 15.0 * 2.0, "{}", d.volume());
    d.hit(50.0, 0.0, 1.0);
    assert_eq!(edges(&d), 2);
    assert!(d.says("Mitred"), "two sides have a corner");
    d.hit(50.0, 0.0, 12.0);
    assert_eq!(edges(&d), 1, "a click on a side lets it go");
    d.go("key Enter; wait 300");
    assert_eq!(d.app().work().unwrap().failed(), 0);
    d.go("key Ctrl Z; wait 300");
    d.holds(12000.0);
}

/// A tray unfolds to the size that the rule of the bends says, its table is right, and the file has every layer.
#[test]
fn a_tray_goes_to_the_laser() {
    let mut d = Desk::empty("tray");
    d.a_tray();
    assert_eq!(d.app().work().unwrap().failed(), 0, "{}", d.told());
    d.go("click Flat pattern; wait 1500");
    let text = report(d.app()).unwrap();
    // both outside sizes less what a bend takes away: 2 (r + t) - (r + K t) π / 2
    let less = 2.0 * 4.0 - (2.0 + K * 2.0) * PI / 2.0;
    let (w, l) = (100.0 + 2.0 * (20.0 - less), 60.0 + 2.0 * (20.0 - less));
    assert!(text.contains(&format!("{} × {}", crate::kit::fmt(w, 3), crate::kit::fmt(l, 3))), "{w} {l}: {text}");
    assert_eq!(text.matches("Up 90°").count(), 4, "{text}");
    for s in ["Flat pattern", "Save for the laser", "K factor", "Bent"] { assert!(d.says(s), "{s}"); }
    let at = d.home.join("tray.dxf");
    d.go(&format!("flat {}", at.display()));
    let dxf = std::fs::read_to_string(&at).unwrap();
    for s in ["OUTSIDE", "BEND_UP"] { assert!(dxf.contains(s), "{s}"); }
    let at = d.home.join("tray.csv");
    d.go(&format!("flat {}", at.display()));
    let csv = std::fs::read_to_string(&at).unwrap();
    assert_eq!(csv.lines().count(), 5, "{csv}");
    let w = d.app().work().unwrap();
    let edges: f64 = w.scene.items[w.laid.unwrap().item].mesh.edges.iter().filter(|e| e.sharp && e.pts.iter().all(|p| p.z.abs() < 1e-9)).map(|e| e.pts.windows(2).map(|q| q[0].dist(q[1])).sum::<f64>()).sum();
    let d2 = report(d.app()).unwrap();
    let cut: f64 = d2.split(" mm cut length").next().unwrap().rsplit(", ").next().unwrap().parse().unwrap();
    assert!((edges - cut).abs() < 0.2, "the border that is seen is {edges} long, the cut {cut}");
    // turned over, all of them go down
    d.go("click Turn over; wait 1500");
    assert_eq!(report(d.app()).unwrap().matches("Down 90°").count(), 4);
    // and another K factor counts at once: it belongs to the sheet
    d.s.f.app.edit(|p| p.set_value(&app_doc::At::Step(p.steps[0].id, app_doc::steps::Key::new("k")), 0.3).map_err(Into::into)).unwrap();
    d.go("wait 1500");
    let less = 2.0 * 4.0 - (2.0 + 0.3 * 2.0) * PI / 2.0;
    assert!(report(d.app()).unwrap().contains(&crate::kit::fmt(100.0 + 2.0 * (20.0 - less), 3)));
    // back to the part, with everything as it was
    d.go("key Esc; wait 300");
    let w = d.app().work().unwrap();
    assert!(d.app().laid().is_none() && w.laid.is_none() && w.scene.items.iter().filter(|i| i.visible).count() == 1);
}

/// The slider and Space bend it; a click on a bend picks it, Escape lets go before it leaves.
#[test]
fn the_flat_sheet_folds() {
    let mut d = Desk::empty("folds");
    d.a_tray().go("click Flat pattern; wait 1500");
    let high = |d: &Desk| { let w = d.app().work().unwrap(); w.scene.items[w.laid.unwrap().item].mesh.bounds.size().z };
    assert!((high(&d) - 2.0).abs() < 1e-6, "{}", high(&d));
    d.go("key Space; wait 1500");
    assert!((high(&d) - 20.0).abs() < 1e-3, "{}", high(&d));
    d.go("key Space; wait 1500; key Down; wait 100");
    assert_eq!(d.app().laid().unwrap().pick, Some(0));
    d.go("key Esc; wait 100");
    assert!(d.app().laid().is_some_and(|p| p.pick.is_none()));
    // a tool leaves the page
    d.tool("hole");
    assert!(d.app().laid().is_none());
}

/// A strip that was bent and measured tells the K factor.
#[test]
fn a_test_strip_tells_the_k_factor() {
    let mut d = Desk::empty("strip");
    d.a_tray().go("click Flat pattern; wait 1500");
    d.s.f.app.flat_try();
    let p = 0.38;
    let flat = 100.0 - 8.0 + (2.0 + p * 2.0) * PI / 2.0;
    d.s.f.app.flat_number("flat strip", flat);
    assert!((d.app().flat_strip().unwrap().1.unwrap() - p).abs() < 1e-9);
    d.s.f.app.flat_take_k();
    d.go("wait 1500");
    assert!(report(d.app()).unwrap().contains("K factor 0.38"));
}

/// Hems, a bent line and a step, each with the numbers on its card.
#[test]
fn hems_lines_and_steps() {
    let mut d = Desk::empty("hem");
    d.a_sheet().tool("hem").hit(0.0, -30.0, 1.0);
    for (name, k) in [("Open", Curl::Open), ("Teardrop", Curl::Drop), ("Rolled", Curl::Rolled), ("Closed", Curl::Closed)] {
        d.go(&format!("click {name}; wait 300"));
        assert!(matches!(&d.app().tool_step().unwrap().does, Does::Hem(q) if q.curl == k));
        assert_eq!(d.app().work().unwrap().failed(), 0, "{name}: {}", d.told());
    }
    d.go("key Enter; wait 300");
    // an open line seen from the side
    let mut d = Desk::sketch("line");
    d.go("key L").click(-20.0, 20.0).click(-20.0, 0.0).click(20.0, 0.0).click(20.0, 20.0).go("key Esc; key Esc; key Enter; wait 300").tool("plate").go("click Bent line; wait 300");
    assert!(matches!(&d.app().tool_step().unwrap().does, Does::Plate(q) if q.form == Form::Path && q.of != 0), "{}", d.told());
    d.go("key Enter; wait 300; click Flat pattern; wait 1500");
    assert_eq!(report(d.app()).unwrap().matches("90°").count(), 2);
    // where a side stands is a click
    let mut d = Desk::empty("seat");
    d.a_sheet().tool("flange").hit(0.0, -30.0, 1.0).go("click Adjacent; wait 300");
    assert!(matches!(&d.app().tool_step().unwrap().does, Does::Flange(q) if q.seat == Seat::Beyond));
}

/// What a press cannot do is told, and one click mends it.
#[test]
fn a_bend_that_is_too_tight_is_told() {
    let mut d = Desk::empty("tight");
    d.a_tray();
    d.s.f.app.edit(|p| { let Does::Plate(q) = &mut p.step_mut(p.steps[0].id).unwrap().does else { return Err("no sheet".into()) }; q.rule.r = Num::from(0.3); Ok(()) }).unwrap();
    d.go("wait 300; click Flat pattern; wait 1500");
    let c = d.app().laid().unwrap().cares.clone();
    assert!(c.iter().any(|c| c.kind == app_engine::metal::Trouble::Tight), "{c:?}");
    let (_, does) = c.iter().find_map(|c| d.app().flat_help(c)).unwrap();
    (does.0)(&mut d.s.f.app);
    d.go("wait 1500");
    assert!(d.app().laid().unwrap().cares.iter().all(|c| c.kind != app_engine::metal::Trouble::Tight));
}

/// A screw hole in a sheet fits the screw, not its head.
#[test]
fn a_hole_in_a_sheet_fits_the_screw() {
    let mut d = Desk::empty("holed");
    d.a_sheet().go("key H; click M4").hit(-30.0, 0.0, 2.0).go("key Enter; wait 300");
    let w = app_doc::tables::screw("M4").unwrap().clear;
    d.holds(12000.0 - PI * w * w / 4.0 * 2.0);
}

/// A ball is no sheet, and says so in words.
#[test]
fn what_is_no_sheet_says_so() {
    let mut d = Desk::empty("ball");
    d.tool("ball").go("type 20; key Enter; wait 300");
    d.s.f.app.open_flat(None);
    d.go("wait 300");
    assert!(report(d.app()).is_err());
    d.go("key Esc; wait 100");
    assert!(d.app().laid().is_none());
}
