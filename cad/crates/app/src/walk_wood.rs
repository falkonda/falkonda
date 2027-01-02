//! Furniture and boxes, used the way somebody at the desk would: from an empty part to a cabinet with its list, its holes and its files.
use crate::walk::Desk;
use app_doc::steps::Does;
use app_doc::wood::{Bind, Cabinet, Chest, Grain};
use app_engine::cuts::mm;

impl Desk {
    fn planks(&self) -> std::rc::Rc<app_engine::boards::Boards> { self.app().board_list() }
    /// The rows as somebody reads them.
    fn told_boards(&self) -> Vec<String> { self.planks().rows.iter().map(|r| format!("{} × {}: {} × {} × {}", r.count(), r.name().english(), mm(r.panel.l), mm(r.panel.w), mm(r.panel.t))).collect() }
    fn a_cabinet(&self) -> Cabinet { self.app().work().unwrap().part.steps.iter().find_map(|s| if let Does::Cabinet(f) = &s.does { Some(f.clone()) } else { None }).expect("no cabinet") }
    fn a_chest(&self) -> Chest { self.app().work().unwrap().part.steps.iter().find_map(|s| if let Does::Chest(f) = &s.does { Some(f.clone()) } else { None }).expect("no box") }
}
fn shot(name: &str) -> String { std::env::var("WOOD_SHOTS").map_or(String::new(), |d| format!("; shot {d}/{name}.png")) }

#[test]
fn a_cabinet_from_an_empty_part() {
    let mut d = Desk::empty("wood-cabinet");
    d.go(&format!("wait 300{}; click A cabinet; wait 2500{}", shot("0-empty"), shot("1-card")));
    println!("{:?} {}", d.steps(), d.told());
    assert_eq!(d.a_cabinet().w.0, "800");
    d.go(&format!("key Enter; wait 1500{}", shot("2-made")));
    println!("{:#?}", d.told_boards());
    assert!(d.planks().count() >= 8, "{:?}", d.told_boards());
    // the way to the list stands in the panel of the part
    d.go(&format!("click Cut list; wait 800{}", shot("3-list")));
    assert!(d.says("Sheets and fittings") && d.says("Left side"), "no boards on the page: {}", d.told());
    d.go(&format!("click Left side; wait 300{}", shot("4-holes")));
    assert!(d.says("Show where they are"), "{}", d.told());
    d.go("click Show where they are; wait 300");
    assert!(d.app().cuts.is_none() && !d.app().work().unwrap().sel.is_empty());
    // a wider one gets wider boards, and nothing else changes
    let was = d.planks().rows.len();
    let id = d.app().work().unwrap().part.steps[0].id;
    d.s.f.app.edit(|p| p.set_text(&app_doc::At::Step(id, app_doc::steps::Key::new("w")), "1000")).unwrap();
    d.go("wait 2000");
    println!("{:#?}", d.told_boards());
    assert_eq!(was, d.planks().rows.len());
    assert!(d.told_boards().iter().any(|r| r.contains("964")), "the bottom lies between two sides of 18: {:?}", d.told_boards());
}

#[test]
fn a_laser_cut_box_and_a_drawer() {
    let mut d = Desk::empty("wood-box");
    d.go(&format!("click A wooden box; wait 1500; click Laser cut; wait 1500{}", shot("5-box")));
    assert_eq!((d.a_chest().t.0.as_str(), d.a_chest().bond.how), ("6", Bind::Finger));
    d.go("click Drawer; wait 1500");
    assert_eq!((d.a_chest().t.0.as_str(), d.a_chest().bond.how), ("12", Bind::Dowel));
    d.go(&format!("click Dovetailed; wait 1500{}; click Laser cut; wait 1200; key Enter; wait 1200", shot("6-dovetail")));
    assert_eq!((d.a_chest().t.0.as_str(), d.a_chest().bond.how), ("6", Bind::Finger), "back to what it began with");
    println!("{:#?}", d.told_boards());
    assert_eq!(d.planks().count(), 5);
    // its files, and what stands in them
    let to = std::env::temp_dir().join(format!("wood-files-{}", std::process::id()));
    std::fs::create_dir_all(&to).unwrap();
    d.go(&format!("cuts {}/box.dxf; cuts {0}/box.csv", to.display()));
    let mut l: Vec<String> = std::fs::read_dir(&to).unwrap().map(|f| f.unwrap().file_name().to_string_lossy().into_owned()).collect();
    l.sort();
    println!("{l:#?}");
    assert_eq!(l.iter().filter(|n| n.ends_with(".dxf")).count(), d.planks().rows.len());
    for n in l.iter().filter(|n| n.ends_with(".dxf")) { let s = std::fs::read_to_string(to.join(n)).unwrap(); assert_eq!(s.matches("POLYLINE").count(), 1, "{n}: one line around"); assert!(s.contains("CUT_OUTSIDE")); }
    std::fs::remove_dir_all(&to).unwrap();
    // what was made last is what the next one begins with
    d.go("tool chest; wait 1200; click Drawer; wait 1200; key Enter; wait 1200; key Esc; tool chest; wait 1200");
    assert_eq!(d.app().last.chest.t.0, "12");
}

#[test]
fn boards_drawn_by_hand_are_joined() {
    let mut d = Desk::empty("wood-joint");
    d.s.f.app.change(false, |p| {
        use app_doc::steps::{Blend, Num, Simple, To};
        let mut put = |x: f64, w: f64, l: f64, h: f64| { let b = Simple { w: Num::from(w), l: Num::from(l), x: Num::from(x), h: Num::from(h), to: To::Far, result: Blend::New, ..Default::default() }; p.add(Does::Simple(b)); };
        put(0.0, 18.0, 300.0, 400.0);
        put(209.0, 400.0, 300.0, 18.0);
        p.material = "plywood".into();
        Ok(())
    }).unwrap();
    d.go("wait 800").tool("joinery").go(&format!("wait 1200{}", shot("7-joint")));
    println!("{:?} {}", d.steps(), d.told());
    assert!(d.says("They meet in one place. Click its dot to choose another joint there."), "{}", d.told());
    d.hit(9.0, 0.0, 9.0).go(&format!("wait 300{}; click Groove; wait 1200", shot("8-joint-menu")));
    let odd = |d: &Desk| d.app().work().unwrap().part.steps.iter().find_map(|s| if let Does::Joinery(j) = &s.does { Some(j.odd.len()) } else { None }).unwrap();
    assert_eq!(odd(&d), 1, "{}", d.told());
    d.go("key Enter; wait 800");
    println!("{:#?}", d.told_boards());
    assert!(d.planks().rows.iter().any(|r| r.panel.pockets.len() == 1), "{:?}", d.told_boards());
    // a band on the front edge of the shelf, which then looks for its like
    d.tool("edgeband");
    assert!(!d.app().tool_ready());
    d.hit(200.0, -150.0, 9.0).go(&format!("wait 800{}", shot("9-band")));
    assert!(d.app().tool_ready(), "{}", d.told());
    d.go("click All around this board; wait 800; key Enter; wait 800");
    println!("{:?}", d.planks().bands());
    assert!(d.planks().bands().iter().map(|b| b.1).sum::<f64>() > 1.0, "{:?}", d.planks().bands());
}

/// The grain of a board runs along the sheet, whatever else may be turned.
#[test]
fn the_sheets_keep_to_the_grain() {
    let mut d = Desk::empty("wood-nest");
    d.go("click A cabinet; wait 2500; key Enter; wait 1000").tool("nest").go(&format!("wait 9000{}", shot("10-nest")));
    let n = d.app().nests().expect("no page");
    assert!(n.ready && !n.lots.is_empty(), "{}", d.told());
    let mut all = 0;
    for l in &n.lots {
        let Some(q) = &l.done else { panic!("not done") };
        for s in q.nest.sheets.iter().flat_map(|s| &s.spots) { let t = s.at.turn.to_degrees().rem_euclid(180.0); assert!(!(0.01..179.99).contains(&t), "{} is turned by {t}", q.ask.parts[s.part].name); all += 1; }
    }
    println!("{all} {}", d.planks().count());
    assert_eq!(all, d.planks().count());
}

#[test]
fn somebody_turns_the_grain() {
    let mut d = Desk::empty("wood-grain");
    d.go("click A cabinet; wait 2500; key Enter; wait 1000");
    let (b, l, w) = { let p = d.planks(); let r = p.rows.iter().find(|r| r.name().contains("Left side")).unwrap(); (r.bodies[0], r.panel.l, r.panel.w) };
    d.s.f.app.pick_at(Some(crate::work::Picked { what: crate::work::Sel::Body(b), at: None }), false);
    d.go(&format!("wait 300{}; click Across; wait 800", shot("11-body")));
    assert_eq!(d.app().work().unwrap().part.look(b).grain, Grain::Wide, "{}", d.told());
    let p = d.planks();
    let r = p.rows.iter().find(|r| r.bodies.contains(&b)).unwrap();
    assert!((r.panel.l - w).abs() < 0.01 && (r.panel.w - l).abs() < 0.01, "{:?}", d.told_boards());
}
/// The files of a cabinet hold exactly the holes its list counts, each side of a board in a file of its own.
#[test]
fn every_hole_stands_in_a_file() {
    let mut d = Desk::empty("wood-holes");
    d.go("click A cabinet; wait 2500; key Enter; wait 1000");
    let to = std::env::temp_dir().join(format!("wood-holes-{}", std::process::id()));
    std::fs::create_dir_all(&to).unwrap();
    d.go(&format!("cuts {}/c.dxf", to.display()));
    let files: Vec<(String, String)> = std::fs::read_dir(&to).unwrap().map(|f| f.unwrap().path()).map(|p| (p.file_stem().unwrap().to_string_lossy().into_owned(), std::fs::read_to_string(p).unwrap())).collect();
    std::fs::remove_dir_all(&to).unwrap();
    let list = d.planks();
    let mut all = 0;
    for (i, r) in list.rows.iter().enumerate() {
        use app_engine::boards::Side;
        let of = |under: bool| files.iter().find(|f| f.0.starts_with(&format!("c {} ", i + 1)) && f.0.ends_with("underside") == under).map_or("", |f| &f.1[..]);
        // a line says its layer once; the table of layers says it with another code before it
        let drilled = |s: &str| s.matches("  8\r\nDRILL").count();
        let p = &r.panel;
        let through = p.holes.iter().filter(|h| h.deep.is_none() && matches!(h.side, Side::Top | Side::Under)).count();
        let blind = |s: Side| p.holes.iter().filter(|h| h.deep.is_some() && h.side == s).count();
        println!("{} {through} {} {}", r.name().english(), blind(Side::Top), blind(Side::Under));
        assert!(of(false).contains("CUT_OUTSIDE"), "{}", r.name().english());
        assert_eq!(drilled(of(false)), through + blind(Side::Top), "{}", r.name().english());
        assert_eq!(drilled(of(true)), blind(Side::Under), "{}", r.name().english());
        all += through + blind(Side::Top) + blind(Side::Under);
    }
    assert!(all > 50, "{all}");
}

/// In a small window, dark, every word of the cards and the list can still be read.
#[test]
fn a_small_dark_window() {
    let mut d = Desk::empty("wood-small");
    d.go(&format!("size 1100x720; dark; click A cabinet; wait 2000{}", shot("12-dark")));
    assert_eq!(d.s.cut(), Vec::<String>::new());
    d.go(&format!("key Enter; wait 800; click Cut list; wait 800; click Left side; wait 300{}", shot("13-dark-list")));
    assert_eq!(d.s.cut(), Vec::<String>::new());
    d.go("key Esc; wait 300").tool("chest").go(&format!("wait 1200{}", shot("14-dark-box")));
    assert_eq!(d.s.cut(), Vec::<String>::new());
}
