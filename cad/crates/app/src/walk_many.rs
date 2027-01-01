//! Patterns in a sketch at the desk: made, changed beside them and by hand, left out, raised, and turned into lines.
use crate::sketch::{Session, Thing};
use crate::walk::Desk;
use app_doc::app_sketch::{Entity, Point2};
use app_doc::steps::{Does, Repeat};
use app_doc::{At, Key};
use std::f64::consts::PI;

impl Desk {
    fn now(&self) -> &Session { self.app().session().expect("no sketch is open") }
    #[track_caller]
    fn row1(&self) -> &Repeat { let [r] = &self.now().repeats[..] else { panic!("{} patterns, said: {}", self.now().repeats.len(), self.told()) }; r }
    /// A plate of 60 by 40 with a hole of 6 at 10, 10, which is picked.
    fn holed(&mut self) -> &mut Self { self.go("key R").click(0.0, 0.0).go("type 60; key Tab; type 40; key Enter; key Esc; key C").click(10.0, 10.0).go("type 6; key Enter; key Esc; key Esc").click(13.0, 10.0) }
    fn repeater(&mut self) -> &mut Self { self.s.f.app.pencil(Some("repeat")); self.go("wait 20") }
    #[track_caller]
    fn with(&mut self, k: &'static str, v: &str) -> &mut Self { let (s, id) = (self.now().step, self.row1().id); self.s.f.app.edit(|p| p.set_text(&At::Step(s, Key(k, id)), v).map_err(Into::into)).unwrap(); self.go("wait 100") }
    /// The middles of all round holes, from left to right.
    fn holes(&self) -> Vec<(f64, f64)> {
        let k = &self.now().know;
        let mut l: Vec<(f64, f64)> = k.full.entities().iter().filter_map(|e| if let Entity::Circle { c, r } = &e.what { ((*r - 3.0).abs() < 1e-9).then(|| k.full.point(*c)).flatten() } else { None }).map(|p| ((p.x * 1e4).round() / 1e4 + 0.0, (p.y * 1e4).round() / 1e4 + 0.0)).collect();
        assert_eq!(l.len(), k.regions.list.iter().filter(|r| (r.area - 9.0 * PI).abs() < 1e-6).count());
        l.sort_by(|a, b| a.partial_cmp(b).unwrap());
        l
    }
    fn haul(&mut self, a: (f64, f64), b: (f64, f64)) -> &mut Self {
        let f = self.app().flat().unwrap();
        let (p, q) = (f.px(Point2::new(a.0, a.1)), f.px(Point2::new(b.0, b.1)));
        self.go(&format!("drag {} {} {} {}", p.x, p.y, q.x - p.x, q.y - p.y))
    }
}

#[test]
fn holes_in_a_row_stay_changeable() {
    let mut d = Desk::sketch("many1");
    d.holed().repeater();
    // what was picked is repeated at once, and the pattern is picked
    let id = d.row1().id;
    assert_eq!(d.now().sel, [Thing::Repeat(id)], "{}", d.told());
    assert!(d.now().tool.is_none() && d.says("Pattern") && d.says("How many") && d.says("Between the rows") == (d.row1().rows.0 != "1"));
    assert_eq!(d.holes().len(), d.row1().many.0.parse::<usize>().unwrap());
    d.with("many", "4").with("apart", "12");
    assert_eq!(d.holes(), [(10.0, 10.0), (22.0, 10.0), (34.0, 10.0), (46.0, 10.0)]);
    // the copies are not drawn themselves: nothing more to hold, and the original leads them
    assert_eq!(d.now().sk.entities().len(), 5);
    let c = d.now().sk.constraints().iter().find(|c| c.value == 6.0).unwrap().id;
    d.s.f.app.sk_set(c, 8.0, true).unwrap();
    assert_eq!(d.now().know.regions.list.iter().filter(|r| (r.area - 16.0 * PI).abs() < 1e-6).count(), 4);
    d.go("key Ctrl Z; wait 50");
    // rows, turned directions and the whole length
    d.with("rows", "2").with("beside", "15");
    assert_eq!(d.holes().len(), 8);
    assert!(d.holes().contains(&(46.0, 25.0)) && d.says("Between the rows"));
    d.go("click First to last; wait 50");
    assert!(d.row1().total && d.says("Whole length"), "{}", d.told());
    d.with("apart", "36");
    assert!(d.holes().contains(&(46.0, 25.0)), "{:?}", d.holes());
    // a copy is pulled to where it should be
    d.haul((49.0, 10.0), (43.0, 10.0));
    assert_eq!(d.row1().apart.0, "30", "{}", d.told());
    d.go("key Ctrl Z; wait 50");
    assert_eq!(d.row1().apart.0, "36");
    // one is left out and comes back
    d.twice(49.0, 25.0);
    assert_eq!((d.row1().skip.clone(), d.holes().len()), (vec![(3, 1)], 7), "{}", d.told());
    d.twice(49.0, 25.0);
    assert_eq!((d.row1().skip.len(), d.holes().len()), (0, 8));
    // the plate with all holes, which follows when there are more of them
    d.go("key Esc").click(55.0, 35.0).go("key E; type 2; key Enter; wait 400");
    d.holds(2.0 * (2400.0 - 8.0 * 9.0 * PI));
    let step = d.app().work().unwrap().part.steps[0].id;
    d.s.f.app.edit(|p| p.set_text(&At::Step(step, Key("many", id)), "5").map_err(Into::into)).unwrap();
    d.go("wait 500");
    d.holds(2.0 * (2400.0 - 10.0 * 9.0 * PI));
}

#[test]
fn a_ring_around_a_point_that_is_clicked() {
    let mut d = Desk::sketch("many2");
    // with nothing picked the tool asks what
    d.go("key C").click(0.0, 0.0).go("type 60; key Enter").click(20.0, 0.0).go("type 6; key Enter; key Esc; key Esc").repeater();
    assert!(d.now().tool.is_some() && d.now().repeats.is_empty());
    d.go("key Enter");
    assert_eq!(d.told(), "Pick what should be repeated first");
    d.click(23.0, 0.0).go("click Repeat it; click Circular; wait 50");
    assert!(d.row1().ring && d.says("How far round") && d.says("Around"), "{}", d.told());
    d.with("many", "6");
    assert_eq!(d.holes().len(), 6);
    assert!(d.holes().contains(&(-20.0, 0.0)), "{:?}", d.holes());
    // half of it, first to last
    d.with("over", "180");
    assert!(d.holes().contains(&(-20.0, 0.0)) && d.holes().iter().all(|p| p.1 >= 0.0), "{:?}", d.holes());
    // around another place
    d.go("click the origin; wait 50");
    assert!(d.now().tool.is_some());
    d.with("over", "360").go("wait 50");
    d.go("key Esc; key Esc; key C").click(60.0, 0.0).go("type 10; key Enter; key Esc; key Esc");
    let id = d.row1().id;
    d.s.f.app.pick_thing(Some(Thing::Repeat(id)), false, None);
    d.go("wait 50; click the origin; wait 50").click(65.0, 0.0);
    assert!(d.row1().on != 0 && d.now().sel == [Thing::Repeat(id)] && d.now().tool.is_none(), "{}", d.told());
    assert!(d.holes().contains(&(100.0, 0.0)), "{:?}", d.holes());
    // its middle goes, and it turns about the origin again
    d.go("key Esc").click(65.0, 0.0).go("key Del; wait 50");
    assert!(d.row1().on == 0 && d.holes().contains(&(-20.0, 0.0)), "{}", d.told());
    // the original goes, and the pattern with it
    d.click(23.0, 0.0).go("key Del; wait 50");
    assert!(d.now().repeats.is_empty() && d.holes().is_empty(), "{}", d.told());
    d.go("key Ctrl Z; wait 50");
    assert_eq!(d.holes().len(), 6);
}

#[test]
fn raised_alone_and_made_into_lines() {
    let mut d = Desk::sketch("many3");
    d.holed().repeater().with("many", "3").with("apart", "15");
    d.go("key E; type 5; key Enter; wait 400");
    d.holds(5.0 * 3.0 * 9.0 * PI);
    let step = d.app().work().unwrap().part.steps[0].id;
    let id = { let Does::Sketch(k) = &d.app().work().unwrap().part.steps[0].does else { panic!() }; k.repeats[0].id };
    d.s.f.app.edit(|p| p.set_text(&At::Step(step, Key("many", id)), "4").map_err(Into::into)).unwrap();
    d.go("wait 500");
    d.holds(5.0 * 4.0 * 9.0 * PI);

    let mut d = Desk::sketch("many4");
    d.holed().repeater().with("many", "3").with("apart", "15");
    d.go("click Turn into lines; wait 50");
    assert!(d.now().repeats.is_empty() && d.now().sk.entities().len() == 7, "{}", d.told());
    assert_eq!(d.holes(), [(10.0, 10.0), (25.0, 10.0), (40.0, 10.0)]);
    d.go("key Ctrl Z; wait 50");
    assert_eq!((d.now().repeats.len(), d.now().sk.entities().len()), (1, 5));
    // deleting it leaves the original
    let id = d.row1().id;
    d.s.f.app.pick_thing(Some(Thing::Repeat(id)), false, None);
    d.go("key Del; wait 50");
    assert_eq!((d.now().repeats.len(), d.holes().len()), (0, 1));
}

#[test]
fn a_number_that_cannot_be_is_said_where_it_stands() {
    let mut d = Desk::sketch("many5");
    d.holed().repeater().with("many", "0");
    assert_eq!(d.now().know.wrong.len(), 1);
    assert_eq!(d.holes().len(), 1);
    d.with("many", "3");
    assert!(d.now().know.wrong.is_empty() && d.holes().len() == 3);
}
