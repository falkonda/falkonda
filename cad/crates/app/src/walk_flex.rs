//! A finished body is bent, twisted, tapered and stretched at the desk, with the arrows on the stage and the numbers on the card.
use crate::num::N;
use crate::walk::Desk;
use app_doc::At;
use app_doc::steps::*;

const BAR: f64 = 100.0 * 20.0 * 10.0;

impl Desk {
    fn flex(&self) -> &Flex { self.app().work().unwrap().part.steps.iter().rev().find_map(|s| if let Does::Flex(q) = &s.does { Some(q) } else { None }).expect("nothing is bent") }
    /// Pulls the arrow of a number by so many pixels along its way.
    fn arrow_of(&mut self, k: &str, px: f32) -> &mut Self {
        let g = crate::tools::grips(self.app()).into_iter().find(|g| matches!(&g.n, N::Doc(At::Step(_, q)) if q.0 == k)).unwrap_or_else(|| panic!("no arrow for {k}"));
        let w = self.app().work().unwrap();
        let far = w.eye().pixel(g.at);
        let (a, b) = (w.seen_at(g.at), w.seen_at(g.at + g.dir * (far * 46.0)));
        let v = (b - a).unit();
        // the arrow is taken at its tip
        let p = a + v * 30.0;
        self.go(&format!("drag {} {} {} {}", p.x, p.y, v.x * px, v.y * px))
    }
    fn bends(&self) -> f64 { self.app().work().unwrap().vals.num(&self.flex().turn).unwrap() }
}

#[test]
fn a_bar_is_bent_by_its_arrows() {
    let mut d = Desk::block("flex", 100.0, 20.0, 10.0);
    // it stands in the bar as soon as there is a body, and finds its direction by itself
    d.go("click Bend or twist");
    assert_eq!((d.flex().axis.clone(), d.bends()), (Axis::X, 90.0));
    assert!(d.says("Exact: every face is precisely the form it should be."));
    let b = d.app().work().unwrap().bounds();
    // it bends over its thin side, upwards
    assert!(b.size().z > 50.0 && (b.size().y - 20.0).abs() < 1e-6, "{b:?}");
    d.arrow_of("turn", -60.0);
    assert!(d.bends() < 85.0, "{}", d.bends());
    d.arrow_of("from", 60.0).arrow_of("upto", 60.0);
    let w = d.app().work().unwrap();
    let (from, upto) = (w.vals.num(&d.flex().from).unwrap(), w.vals.num(&d.flex().upto).unwrap());
    assert!(from > 3.0 && upto > 3.0 && from + upto < 95.0, "{from} {upto}");
    // and back to the end, but not beyond it
    d.arrow_of("from", -400.0);
    assert_eq!(d.app().work().unwrap().vals.num(&d.flex().from).unwrap(), 0.0);
    d.go("click The whole body");
    assert_eq!(d.app().work().unwrap().vals.num(&d.flex().upto).unwrap(), 0.0);
    d.go("key Enter");
    d.holds(BAR);
    // its numbers can be changed later, and one step back brings all of it back
    d.go("double Bent body");
    assert!(d.app().tool().is_some_and(|t| t.id == "flex" && t.edit));
    d.go("click Inside; key Enter");
    assert!(d.volume() > BAR);
    d.go("key Ctrl Z");
    d.holds(BAR);
    d.go("key Ctrl Z");
    d.holds(BAR);
    assert_eq!(d.app().work().unwrap().part.steps.len(), 1);
}

#[test]
fn twisted_tapered_and_stretched() {
    let mut d = Desk::block("flex-ways", 100.0, 20.0, 10.0);
    d.tool("flex").go("click Twist");
    assert!(d.says("Smooth: less than 0.000001 mm from the exact form."));
    d.arrow_of("turn", 50.0);
    assert!(d.bends() != 90.0);
    d.go("key Enter");
    d.holds(BAR);
    d.go("double Twist; click Taper; click One direction; type 40; key Enter; key Enter");
    d.holds(BAR * 0.7);
    d.go("double Taper; click Stretch");
    d.arrow_of("more", 40.0);
    assert!(d.volume() > BAR * 1.1, "{}", d.volume());
    d.go("type -50; key Enter; key Enter");
    d.holds(BAR / 2.0);
}

#[test]
fn it_says_from_which_angle_on_it_hits_itself() {
    let mut d = Desk::block("flex-hit", 100.0, 20.0, 10.0);
    d.tool("flex").go("type 400; key Enter");
    assert!(d.says("The body would run into itself from 360° on"));
    d.go("click Use 359°; key Enter");
    d.holds(BAR);
    // a round on it goes along when the bend changes
    let p = d.app().work().unwrap().bounds();
    assert!(p.size().z < 60.0);
    let mut d = Desk::block("flex-hole", 100.0, 20.0, 10.0);
    d.go("key H; click Own size; click Simple").hit(0.0, 0.0, 10.0).go("key Enter");
    let was = d.volume();
    assert!(was < BAR);
    d.tool("flex").go("key Enter");
    assert!((d.volume() / was - 1.0).abs() < 1e-3);
}

/// Bend of the sheet tools has the better name, but there is no sheet.
#[test]
fn the_search_finds_what_can_be_used() {
    let mut d = Desk::block("flex-find", 100.0, 20.0, 10.0);
    d.go("key Ctrl K; type bend; key Enter");
    assert!(d.app().tool().is_some_and(|t| t.id == "flex"), "{}", d.told());
}
