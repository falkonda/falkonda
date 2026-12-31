//! What a person changes on the drawings, and how it follows the board.

use ecad_board::Board;
use ecad_drawing::{Anchor, Changes, Drawing, Facts, How, Scale, Thing, drawings_with, edit, usual_sheets};

const BOARD: &str = r#"(kicad_pcb (version 20241229) (generator "x") (general (thickness 1.6))
  (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user) (35 "F.Fab" user))
  (net 0 "") (net 1 "A")
  (gr_rect (start 100 50) (end 140 80) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
  (gr_circle (center 130 60) (end 134 60) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
  (footprint "MountingHole:MountingHole_3.2mm_M3" (layer "F.Cu") (at 105 75)
    (property "Reference" "H1" (at 0 0) (layer "F.Fab"))
    (pad "" np_thru_hole circle (at 0 0) (size 3.2 3.2) (drill 3.2) (layers "*.Cu" "*.Mask")))
  (footprint "R:R" (layer "F.Cu") (at 120 60)
    (property "Reference" "R1" (at 0 0) (layer "F.Fab"))
    (fp_rect (start -1 -0.6) (end 1 0.6) (stroke (width 0.1) (type solid)) (fill no) (layer "F.Fab"))
    (pad "1" smd rect (at -1 0) (size 1 1.4) (layers "F.Cu") (net 1 "A") (pinfunction "IN"))
    (pad "2" smd rect (at 1 0) (size 1 1.4) (layers "F.Cu"))))"#;

fn board(moved: &str) -> Board {
    Board::parse(BOARD.replace("(at 105 75)", moved)).unwrap()
}

fn facts(board: &Board) -> Facts<'_> {
    Facts::new(board, "a", "2026-12-31")
}

fn has(d: &Drawing, text: &str) -> bool {
    d.texts().collect::<Vec<_>>().join(" ").contains(text)
}

fn size(how: How, of: &[&str]) -> Thing {
    Thing::Size { how, of: of.iter().map(|t| (*t).to_owned()).collect(), view: "view".to_owned(), words: None, tolerance: None }
}

#[test]
fn sizes_follow_the_board() {
    let before = board("(at 105 75)");
    let (f, mut c) = (facts(&before), Changes::default());
    let first = &drawings_with(&f, &c)[0];
    edit::add(&mut c, first, size(How::Level, &["edge left bottom", "H1"]), [10.0, 0.0]);
    edit::add(&mut c, first, size(How::Straight, &["H1", "R1.1"]), [10.0, 0.0]);
    edit::add(&mut c, first, size(How::Diameter, &["edge 0.75,0.3333"]), [8.0, -8.0]);
    let two = edit::add(&mut c, first, size(How::Diameter, &["H1"]), [8.0, -8.0]);
    edit::set_words(&mut c, first, &two, Some("<> for M3"));
    edit::set_tolerance(&mut c, first, &two, Some([0.1, 0.1]));
    let d = &drawings_with(&f, &c)[0];
    assert!(d.doubts.is_empty(), "{:?}", d.doubts);
    // From 105,75 to 119,60 are 20.518 mm.
    for wanted in ["20.518", "Ø8", "Ø3.2", "for M3", "0.1"] {
        assert!(has(d, wanted), "{wanted} in {:?}", d.texts().collect::<Vec<_>>());
    }

    let after = board("(at 107 75)");
    let d = &drawings_with(&facts(&after), &c)[0];
    assert!(d.texts().any(|t| t == "7") && !has(d, "20.518"), "{:?}", d.texts().collect::<Vec<_>>());
    // The part is gone, and it is said instead of left out.
    let gone = Board::parse(BOARD.replace("\"H1\"", "\"H9\"")).unwrap();
    let d = &drawings_with(&facts(&gone), &c)[0];
    assert_eq!(d.doubts.iter().filter(|w| w.contains("H1")).count(), 3, "{:?}", d.doubts);
}

#[test]
fn moves_takes_off_and_brings_back() {
    let b = board("(at 105 75)");
    let (f, mut c) = (facts(&b), Changes::default());
    let all = drawings_with(&f, &c);
    let now = |c: &Changes| drawings_with(&f, c).swap_remove(0);
    edit::shift(&mut c, &all[0], "notes", [-20.0, 30.0]);
    let (was, is) = (all[0].piece("notes").unwrap(), now(&c));
    let is = is.piece("notes").unwrap();
    assert!((is.area.min[0] - was.area.min[0] + 20.0).abs() < 0.02 && (is.area.min[1] - was.area.min[1] - 30.0).abs() < 0.02);

    // A size only goes away from what it measures.
    edit::shift(&mut c, &all[0], "width", [50.0, 6.0]);
    let (a, b) = (all[0].piece("width").unwrap().at, now(&c).piece("width").unwrap().at);
    assert!((b[0] - a[0] - 6.0).abs() < 0.02, "{a:?} {b:?}");

    let on = now(&c);
    edit::take_off(&mut c, &on, "layers");
    assert!(now(&c).piece("layers").is_none());
    assert_eq!(now(&c).hidden[0].0, "layers");
    let on = now(&c);
    edit::bring_back(&mut c, &on, "layers");
    assert!(now(&c).piece("layers").is_some());

    edit::as_usual(&mut c, "board");
    assert_eq!(c, Changes::default());
    let same: Vec<_> = now(&c).texts().map(str::to_owned).collect();
    assert_eq!(same, all[0].texts().collect::<Vec<_>>());
}

#[test]
fn views_with_what_lies_on_them() {
    let b = board("(at 105 75)");
    let (f, mut c) = (facts(&b), Changes::default());
    let key = edit::new_sheet(&mut c, "For the case");
    let sheet = |c: &Changes| drawings_with(&f, c).into_iter().find(|d| d.key == key).unwrap();
    let view = |of: &str, area| Thing::View { of: of.to_owned(), scale: Scale::parse("2:1"), title: None, area, marked: None };
    let on = sheet(&c);
    let front = edit::add(&mut c, &on, view("front", None), [100.0, 100.0]);
    for of in ["side", "right side", "F.Cu", "back"] {
        let on = sheet(&c);
        edit::add(&mut c, &on, view(of, None), [250.0, 100.0]);
    }
    let detail = Thing::View { of: "front".into(), scale: Scale::parse("10:1"), title: None, area: Some([118.0, 58.0, 122.0, 62.0]), marked: Some(front.clone()) };
    let on = sheet(&c);
    let detail = edit::add(&mut c, &on, detail, [200.0, 60.0]);
    for of in ["parts", "holes", "layers", "pins R1"] {
        let on = sheet(&c);
        edit::add(&mut c, &on, Thing::Table { of: of.into(), title: None }, [250.0, 20.0]);
    }
    let on_front = Thing::Size { how: How::Upright, of: vec!["H1".into(), "R1".into()], view: front.clone(), words: None, tolerance: None };
    let on = sheet(&c);
    edit::add(&mut c, &on, on_front, [10.0, 0.0]);
    let on = sheet(&c);
    edit::add(&mut c, &on, Thing::Note { words: "Not here".into(), to: Some("R1".into()), view: Some(front.clone()), height: None }, [60.0, 60.0]);

    let d = sheet(&c);
    assert!(d.doubts.is_empty(), "{:?}", d.doubts);
    assert_eq!(d.title, "For the case");
    for wanted in ["15", "Not here", "IN", "10:1", "R1", "2:1"] {
        assert!(has(&d, wanted), "{wanted} in {:?}", d.texts().collect::<Vec<_>>());
    }
    let area = d.piece(&detail).unwrap().area.size();
    assert!(area[0] >= 40.0 && area[0] < 60.0, "{area:?}");

    // With the view goes its size, and the note stays without its arrow.
    let on = sheet(&c);
    edit::take_off(&mut c, &on, &front);
    let d = sheet(&c);
    assert!(d.piece("size 1").is_none() && has(&d, "Not here"), "{:?}", d.texts().collect::<Vec<_>>());
    edit::drop_sheet(&mut c, &key);
    assert_eq!(c, Changes::default());
}

#[test]
fn a_larger_paper_takes_all_along() {
    let b = board("(at 105 75)");
    let (f, mut c) = (facts(&b), Changes::default());
    let first = drawings_with(&f, &c).swap_remove(0);
    edit::add(&mut c, &first, Thing::Note { words: "Here".into(), to: None, view: None, height: None }, [first.size[0] / 2.0, 50.0]);
    for paper in ["A0", "A4"] {
        let on = drawings_with(&f, &c).swap_remove(0);
        edit::set_paper(&mut c, &on, paper);
        let d = drawings_with(&f, &c).swap_remove(0);
        assert_eq!(d.paper, paper);
        let at = d.piece("note 1").unwrap().at;
        assert!((at[0] - d.size[0] / 2.0).abs() < 1.0, "{at:?} on {:?}", d.size);
        let whole = ecad_drawing::Area { min: [0.0; 2], max: d.size };
        let view = d.piece("view").unwrap().area;
        assert!(whole.has(view.min) && whole.has(view.max), "{view:?} on {paper}");
    }
}

#[test]
fn the_file_keeps_what_it_does_not_know_and_goes_when_nothing_is_changed() {
    let text = r#"{"sheets":[{"key":"front","colour":"red","items":{"view":{"at":[1.0,2.0],"glow":true}},"added":[]}],"later":3}"#;
    let c = Changes::parse(text).unwrap();
    let again: serde_json::Value = serde_json::from_str(&c.write()).unwrap();
    assert_eq!(again["later"], 3);
    assert_eq!(again["sheets"][0]["colour"], "red");
    assert_eq!(again["sheets"][0]["items"]["view"]["glow"], true);

    let folder = std::env::temp_dir().join(format!("ecad-drawing-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("a.kicad_pcb");
    c.save(&path).unwrap();
    assert_eq!(Changes::beside(&path).unwrap(), c);
    Changes::default().save(&path).unwrap();
    assert!(!Changes::file(&path).exists());
    Changes::default().save(&path).unwrap();
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn whole_sheets_go_and_come_back() {
    let b = board("(at 105 75)");
    let (f, mut c) = (facts(&b), Changes::default());
    assert_eq!(usual_sheets(&b).iter().map(|s| s.0).collect::<Vec<_>>(), ["board", "front"]);
    edit::drop_sheet(&mut c, "front");
    assert!(drawings_with(&f, &c).iter().all(|d| d.key != "front"));
    edit::bring_sheet_back(&mut c, "front");
    assert_eq!(c, Changes::default());
}

#[test]
fn places_are_named_so_that_they_lead_back() {
    let b = board("(at 105 75)");
    let f = facts(&b);
    let near = |x: f64, y: f64| Anchor::near(&f, ecad_geom::pt((x * 1e6) as i32, (y * 1e6) as i32), 1e6).map(|a| a.0.to_string());
    assert_eq!(near(105.2, 75.1).as_deref(), Some("H1"));
    assert_eq!(near(119.1, 60.0).as_deref(), Some("R1.1"));
    assert_eq!(near(100.1, 79.9).as_deref(), Some("edge 0,1"));
    assert_eq!(near(112.0, 70.0), None);
    let middle = Anchor::parse("edge 0.75,0.3333").unwrap();
    assert_eq!(middle.round(&f).map(|r| r.1), Some(4e6));
}
