//! Frames from profiles, used the way somebody at the desk would: from an empty part to a table with its cut list, with clicks and keys.
use crate::walk::Desk;
use app_doc::frames::Meet;
use app_doc::steps::Does;
use app_engine::cuts::List;

impl Desk {
    /// A ready table with the frame still in hand.
    pub fn a_table(&mut self) -> &mut Self { self.go("home; click New project; key Enter").tool("frame").go("click Table; wait 600; key Enter; wait 1500") }
    fn saw_list(&self) -> List { self.app().cut_list() }
    /// The rows as somebody reads them: how many, how long, and at which angles.
    fn rows(&self) -> Vec<String> { self.saw_list().rows.iter().map(|r| format!("{} × {} {}", r.count(), app_engine::cuts::mm(r.cut.len), r.ends().english())).collect() }
    fn frame(&self) -> &app_doc::frames::Frame { self.app().work().unwrap().part.steps.iter().find_map(|s| if let Does::Frame(f) = &s.does { Some(f) } else { None }).expect("no frame") }
}

#[test]
fn a_table_from_an_empty_part() {
    let mut d = Desk::new("frame-table");
    d.a_table().go("key Enter; wait 1500");
    println!("{:?} {}", d.rows(), d.told());
    assert_eq!(d.saw_list().rows.iter().map(|r| r.count()).sum::<usize>(), 8, "{:?}", d.rows());
    d.tool("cutlist").go("wait 600");
    assert!(d.says("Cut list"), "no page");
    let was = d.rows();
    d.go("key Esc; wait 100");
    d.s.f.app.edit(|p| p.set_text(&app_doc::At::Param("height".into()), "900")).unwrap();
    d.go("wait 1500");
    println!("{was:?} {:?}", d.rows());
    assert_ne!(was, d.rows());
    assert_eq!(was[0], d.rows()[0], "the rails stay");
}

/// Slicing a whole table takes minutes. It ends as soon as its page is closed, and does not go on behind it.
#[test]
fn slicing_ends_with_its_page() {
    let mut d = Desk::new("frame-slice");
    d.a_table().go("key Enter; wait 1000");
    let a = &mut d.s.f.app;
    a.open_print();
    let stop = loop {
        if let Some(o) = a.worker.wait(20) { a.got(o); }
        a.print_tick(0.02);
        if let Some(s) = a.print_stop() { break s; }
    };
    for part in [0.01, 0.2] {
        let t = std::time::Instant::now();
        while a.prints().and_then(|p| p.slicing()).is_some_and(|s| s.0 < part) && t.elapsed().as_secs() < 20 { std::thread::sleep(std::time::Duration::from_millis(20)); }
    }
    assert!(a.prints().and_then(|p| p.slicing()).is_some(), "it was done already");
    a.close_print();
    // the layer that was begun is finished first: 5 s with four cores, over 10 s on a loaded one; all of it takes minutes
    let t = std::time::Instant::now();
    while stop.strong_count() > 0 { assert!(t.elapsed().as_secs() < 60, "it goes on"); if let Some(o) = a.worker.wait(5) { a.got(o); } }
    println!("stopped after {:?}", t.elapsed());
}

/// Only one page is open at a time, whichever comes first.
#[test]
fn the_cut_list_and_other_pages_make_room_for_each_other() {
    let mut d = Desk::new("frame-pages");
    d.a_table();
    // a small one in thin tube, as every page works on the whole of it
    d.s.f.app.alter(|p| { for (n, v) in [("width", "120"), ("depth", "100"), ("height", "60")] { p.set_text(&app_doc::At::Param(n.into()), v).unwrap(); } let id = p.steps.iter().find(|s| matches!(s.does, Does::Frame(_))).unwrap().id; if let Does::Frame(f) = &mut p.step_mut(id).unwrap().does { f.size = "20 × 20 × 2".into(); } });
    d.go("key Enter; wait 1000");
    let pages: [(&str, fn(&mut crate::app::App), fn(&crate::app::App) -> bool); 7] = [
        ("print", |a| a.open_print(), |a| a.prints().is_some()), ("mill", |a| a.open_mill(), |a| a.mills().is_some()), ("make", |a| a.open_make(), |a| a.makes().is_some()),
        ("flatten", |a| a.open_cloth(), |a| a.cloths().is_some()),
        ("paper", |a| a.open_paper(), |a| a.paper().is_some()), ("trial", |a| a.open_trial(None), |a| a.test().is_some()),
        ("form", |a| a.new_form(app_doc::steps::On::Top, kern_math::Vec3::ZERO), |a| a.shaping().is_some()),
    ];
    for (name, open, there) in pages {
        d.s.f.app.open_cuts();
        d.go("wait 100");
        assert!(d.app().cuts.is_some(), "no list before {name}");
        open(&mut d.s.f.app);
        d.go("wait 300");
        assert!(there(d.app()) && d.app().cuts.is_none(), "{name} did not take the place of the list: {}", d.told());
        d.s.f.app.open_cuts();
        d.go("wait 300");
        assert!(!there(d.app()) && d.app().cuts.is_some(), "the list did not take the place of {name}");
        d.go("key Esc; wait 100");
        assert!(d.app().cuts.is_none());
    }
}
/// A bar whose length cannot be told is marked in the list, and there is a line that says what to do.
#[test]
fn a_length_that_is_not_certain_is_marked() {
    use app_doc::steps::{Bow, Curve, Stop};
    let mut d = Desk::new("frame-doubt");
    d.go("home; click New project; key Enter");
    let w = d.s.f.app.work_mut().unwrap();
    let mut c = Curve { how: Bow::Net, stops: [[0.0, 0.0], [1000.0, 0.0], [900.0, 20.0], [0.0, 500.0]].iter().map(|p| Stop { x: p[0].into(), y: p[1].into(), z: 0.0.into(), ..Default::default() }).collect(), ..Default::default() };
    for (a, b) in [(0, 1), (0, 2), (0, 3)] { c.rod(a, b); }
    let k = w.part.add(Does::Curve(c));
    w.part.add(Does::Frame(app_doc::frames::Frame { of: vec![k], meet: Meet::Butt, ..Default::default() }));
    w.changed();
    d.s.f.app.ask(false);
    d.go("wait 1500");
    d.s.f.app.open_cuts();
    d.go("wait 300");
    let said = |d: &Desk| d.s.f.ui.tree.n.iter().filter_map(|e| if let app_ui::el::Kind::Text(q) = &e.kind { Some(q.spans.iter().map(|s| s.text.as_str()).collect::<String>()) } else { None }).collect::<Vec<_>>();
    let l = said(&d);
    assert_eq!(l.iter().filter(|s| s.starts_with("≈ ")).count(), 2, "{l:?}");
    assert!(l.iter().any(|s| s.contains("Measure the bar before you saw it")), "{l:?}");
    if let Ok(f) = std::env::var("FRAME_SHOT") { d.go(&format!("shot {f}")); }
}
#[test]
fn a_corner_goes_on_to_be_butted() {
    let mut d = Desk::new("frame-corner");
    d.a_table();
    assert!(d.frame().joints.is_empty());
    d.hit(0.0, 0.0, 720.0).go("wait 200; click The upright one runs through; wait 1500");
    println!("{:?}", d.frame().joints);
    assert_eq!(d.frame().joints.len(), 1);
    assert_eq!(d.frame().joints[0].how, Meet::Butt);
    d.go("key Enter; wait 900");
    println!("{:?}", d.rows());
    assert_eq!(d.saw_list().rows.iter().map(|r| r.count()).sum::<usize>(), 8);
}

#[test]
fn lines_clicked_in_space() {
    let mut d = Desk::new("frame-net");
    d.go("home; click New project; key Enter").tool("net").hit(-60.0, 0.0, 0.0).hit(40.0, 0.0, 0.0).hit(40.0, 60.0, 0.0).go("key Esc; wait 200");
    let c = |d: &Desk| d.app().work().unwrap().part.steps.iter().find_map(|s| if let Does::Curve(c) = &s.does { Some(c.clone()) } else { None }).unwrap();
    println!("{:?} {}", d.steps(), d.told()); assert_eq!((c(&d).stops.len(), c(&d).rods.len()), (3, 2), "{:?}", c(&d));
    // from a point that is there to a new one, and back to the first
    d.hit(-60.0, 0.0, 0.0).hit(-60.0, 60.0, 0.0).hit(40.0, 60.0, 0.0).go("key Esc; wait 200");
    assert_eq!((c(&d).stops.len(), c(&d).rods.len()), (4, 4), "{:?}", c(&d));
    d.go("key Enter; wait 600").tool("frame").go("wait 900; key Enter; wait 900");
    println!("{:?} {}", d.rows(), d.told());
    assert_eq!(d.saw_list().rows.iter().map(|r| r.count()).sum::<usize>(), 4);
}

#[test]
fn plates_in_corners_and_on_ends() {
    let mut d = Desk::new("frame-plates");
    d.a_table().go("key Enter; wait 900").tool("endcap").go("wait 900; key Enter; wait 900");
    println!("{:?} {}", d.saw_list().plates.iter().map(|p| (p.name.clone(), p.bodies.len())).collect::<Vec<_>>(), d.told());
    assert_eq!(d.saw_list().plates.iter().map(|p| p.bodies.len()).sum::<usize>(), 4, "one under each leg");
    d.tool("gusset").go("click All 12 corners; wait 1500; key Enter; wait 900");
    println!("{:?} {}", d.saw_list().plates.iter().map(|p| (p.name.clone(), p.bodies.len())).collect::<Vec<_>>(), d.told());
    assert_eq!(d.saw_list().plates.iter().map(|p| p.bodies.len()).sum::<usize>(), 4 + 12, "three in each of four corners");
}

#[test]
fn the_cut_list_stands_on_the_drawing() {
    let mut d = Desk::new("frame-paper");
    d.a_table().go("key Enter; wait 1500");
    d.s.f.app.open_paper();
    d.go("wait 1500");
    let p = d.app().paper().expect("no drawing").drawn.as_ref().unwrap();
    let words: Vec<String> = p.page.items.iter().filter_map(|i| if let app_paper::Draw::Text(t) = &i.draw { Some(t.text.clone()) } else { None }).collect();
    // three rows, not eight
    assert_eq!(words.iter().filter(|w| *w == "Square tube 40 × 40 × 3").count(), 3);
    println!("{words:?}");
    for w in ["Length", "Ends", "Square tube 40 × 40 × 3", "1240", "740", "700", "45° and 45°", "square", "Steel S235"] { assert!(words.iter().any(|q| q == w), "{w} is not in {words:?}"); }

    // each number once, although the bars at the sides hide behind others from the front
    let of = |n: u32| p.page.items.iter().filter(|i| i.of == app_paper::Tag::Part(n)).filter(|i| matches!(&i.draw, app_paper::Draw::Text(t) if t.text == (n + 1).to_string())).count();
    println!("{:?}", [of(0), of(1), of(2)]);
    // nothing is filled that is larger than the side of a bar
    let area = |e: &[kern_math::Vec2]| (0..e.len()).map(|i| e[i].cross(e[(i + 1) % e.len()])).sum::<f64>().abs() / 2.0;
    let most = p.page.items.iter().filter_map(|i| if let app_paper::Draw::Fill { edge, .. } = &i.draw { Some(area(edge)) } else { None }).fold(0.0, f64::max);
    assert!(most > 1.0 && most < 1240.0 * 40.0 / 2500.0, "{most}");
    assert!(d.app().sheet_now().unwrap().views.iter().filter(|v| v.numbers).count() == 2);

    // the same as a table of its own, which follows the part and the units of the sheet
    d.go("click Tables; wait 50; click Cut list; wait 300");
    let id = d.sheet().tables.first().unwrap_or_else(|| panic!("no table: {}", d.told())).id;
    let rows = |d: &Desk| d.sheet().table_rows(d.app().paper().unwrap().solids.as_ref().unwrap(), id);
    let tube = "Square tube 40 × 40 × 3";
    assert_eq!(rows(&d), [["No.", "Profile", "Length", "Ends", "Count"], ["1", tube, "1240", "45° and 45°", "2"], ["2", tube, "740", "45° and 45°", "2"], ["3", tube, "700", "square", "4"]]);
    d.s.f.app.edit(|p| p.set_text(&app_doc::At::Param("height".into()), "900")).unwrap();
    d.go("wait 2000");
    assert!(rows(&d).iter().any(|r| r[2] == "880" && r[4] == "4"), "{:?}", rows(&d));
}
