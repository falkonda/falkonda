//! Moulds, at the desk: from a tub with a hole in its side to the pieces as files.
use crate::walk::Desk;
use app_doc::mould::{Cast, Mould};
use app_doc::steps::{Blend, Does, On, Outline, Simple};
use app_engine::Molded;

fn cut() -> Simple { Simple { result: Blend::Cut, ..Default::default() } }
impl Desk {
    /// A tub that is open at the top, 60 × 40 × 24 with walls of 3 mm, and a hole of 8 mm through its front if it is wanted.
    pub fn tub(name: &str, hole: bool) -> Self { let mut d = Self::new(name); d.put_tub(hole); d }
    pub fn put_tub(&mut self, hole: bool) {
        self.go("home; click New project; type Tub; key Enter");
        self.s.f.app.alter(|p| {
            p.material = "abs".into();
            p.add(Does::Simple(Simple { w: 60.0.into(), l: 40.0.into(), h: 24.0.into(), flip: true, ..Default::default() }));
            p.add(Does::Simple(Simple { w: 54.0.into(), l: 34.0.into(), h: 21.0.into(), ..cut() }));
            if hole { p.add(Does::Simple(Simple { shape: Outline::Circle, on: On::Front, y: (-11.0).into(), d: 8.0.into(), h: 40.0.into(), ..cut() })); }
        });
        self.go("wait 300");
        self.s.rest().unwrap();
    }
    #[track_caller]
    fn cast(&self) -> (&Mould, &Molded) {
        let w = self.app().work().unwrap();
        let (id, q) = w.moulds().next().expect("there is no mould");
        (q, w.mould_of(id).unwrap_or_else(|| panic!("{:?}", w.built.as_ref().and_then(|b| b.step(id)).map(|d| &d.is))))
    }
    fn names(&self) -> Vec<String> { let w = self.app().work().unwrap(); w.shown.iter().map(|s| w.body_name(s.solid.id).english().to_string()).collect() }
    fn then(&mut self, s: &str) -> &mut Self { self.go(s); self.s.rest().unwrap(); self }
}

#[test]
fn a_tub_gets_its_mould() {
    let mut d = Desk::tub("mould-tub", true);
    d.then("click Mould; wait 1500");
    assert_eq!(d.app().tool().map(|t| t.id), Some("mould"), "{}", d.told());
    assert_eq!(d.names(), ["Body 1", "Upper half", "Lower half", "Slide"]);
    for s in ["Close the mould", "All pieces come apart without touching the part. This was tried out.", "Slides at most", "Injection"] { assert!(d.says(s), "{s}"); }
    assert_eq!(d.s.cut(), Vec::<String>::new());
    // it stands open: every piece is away from where it was made
    let w = d.app().work().unwrap();
    assert!(w.open && w.lift == 1.0 && w.scene.items.len() == 4, "{} {}", w.lift, w.scene.items.len());
    for s in &w.shown[1..] { assert!(w.mould_moves(s.solid.id, 1.0).unwrap().norm() > 10.0); }
    d.then("click Close the mould; wait 1500");
    assert!(d.app().work().unwrap().lift == 0.0 && d.says("Open the mould"));

    // silicone has trays, and every one of its sides can be chosen
    d.then("click Silicone; wait 500");
    assert_eq!(d.cast().0.cast, Cast::Silicone);
    assert_eq!(d.names()[3..], ["Slide", "Tray for the upper half", "Tray for the lower half"]);
    d.then("click Printed; wait 500");
    assert_eq!(d.names().len(), 4);
    assert!(d.cast().1.hits == 0 && d.cast().1.off.abs() < 1e-6);

    // what was chosen stays, and one step back takes the whole mould away
    d.then("key Enter; wait 300");
    assert!(d.app().tool().is_none() && d.names().len() == 4);
    d.then("key Ctrl Z; wait 300");
    assert_eq!(d.names(), ["Body 1"]);
    d.then("key Ctrl Y; wait 300");
    assert_eq!(d.names().len(), 4);
}

/// The part changes, and the mould goes with it. Without the part there is none.
#[test]
fn the_mould_follows_its_part() {
    let mut d = Desk::tub("mould-follow", false);
    d.then("click Mould; wait 300; key Enter; wait 300");
    let was = d.cast().1.size;
    d.s.f.app.alter(|p| if let Does::Simple(q) = &mut std::sync::Arc::make_mut(&mut p.steps[0]).does { q.w = 90.0.into(); });
    d.then("wait 300");
    let now = d.cast().1.size;
    assert!(now.x > was.x + 29.0, "{was:?} {now:?}");
    // cancelled while it is being made, nothing stays behind
    let mut d = Desk::tub("mould-cancel", false);
    d.then("click Mould; wait 300; key Esc; wait 300");
    assert!(d.app().work().unwrap().moulds().next().is_none() && d.names() == ["Body 1"]);
}

/// Without a slide the hole holds on. The reason stands there, and its button mends it.
#[test]
fn one_click_allows_a_slide() {
    let mut d = Desk::tub("mould-stuck", true);
    d.s.f.app.start_mould(Mould { slides: 0.0.into(), open: app_doc::mould::Toward::Up, ..Mould::default() });
    d.then("wait 300");
    assert!(d.says("Allow 2 slides"), "{}", d.told());
    d.then("click Allow 2 slides; wait 300");
    assert_eq!(d.cast().1.slides.len(), 1);
}

#[test]
fn can_it_be_made_leads_there_and_the_pieces_go_out() {
    let mut d = Desk::tub("mould-from", false);
    d.then("click Can it be made?; wait 200; click Injection moulding; wait 300");
    d.press_id("make mould");
    d.then("wait 500");
    assert_eq!(d.app().tool().map(|t| t.id), Some("mould"), "{}", d.told());
    let to = d.home.join("out");
    let id = d.app().work().unwrap().moulds().next().unwrap().0;
    let say = crate::moulds::report(d.app().work().unwrap(), Some(&to)).unwrap();
    assert!(say.contains("Nothing touches"), "{say}");
    let mut l: Vec<String> = std::fs::read_dir(&to).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
    l.sort();
    assert_eq!(l, ["Tub mould lower half.step", "Tub mould lower half.stl", "Tub mould upper half.step", "Tub mould upper half.stl"]);
    // the file is the half: it is read again and weighs the same
    let was = d.app().work().unwrap().shown.iter().find(|s| s.solid.id.step == id && s.solid.id.piece == 0).unwrap().solid.body.mass().unwrap().volume;
    let mut e = Desk::new("mould-read");
    e.then(&format!("open {}; wait 500", to.join("Tub mould upper half.step").display()));
    assert!((e.volume() / was - 1.0).abs() < 1e-6);
}
