//! The rules of a company: every fault put in by hand is found, nothing else is, and what can be mended is mended by one click.
use app_paper::*;
use crate::common::*;
use crate::files::dxf;
use std::collections::BTreeSet;
use std::sync::Arc;

fn rules() -> Rules {
    Rules {
        name: "Example".into(), papers: vec![Paper::A4, Paper::A3, Paper::A2], scales: vec![5.0, 2.0, 1.0, 0.5, 0.2, 0.1], unit: Some(Unit::Mm), third: Some(false), pen: Some(0.5), letters: Some(3.5),
        general: vec![General::Medium, General::Fine], finest: Some(0.01), fits: vec!["H7".into(), "g6".into(), "h9".into()], surfaces: Some("Ra 3.2".into()), edges: Some("−0.3".into()),
        need: vec![Need::Cell(Cell::Title), Need::Cell(Cell::Number), Need::Cell(Cell::Material), Need::Cell(Cell::By), Need::Cell(Cell::Date), Need::Own("Checked by".into())],
        number: Some("AB-####".into()), materials: vec!["S235JR".into(), "EN AW-6082".into()], coats: vec![Coat { of: Sort::Visible, name: "KONTUR".into(), color: 2, line: Stroke::Continuous }],
    }
}
fn hands() -> Hands { Hands { by: "M. Example".into(), date: "2027-01-01".into() } }
/// A part with its drawing, on which nothing breaks a rule.
fn good(mut b: Body) -> (Solids, Sheet) {
    b.material = "S235JR".into();
    let all = Solids::new(&[b]);
    let mut s = Sheet::propose(&all, &Wish::default());
    s.rules = Some(Arc::new(rules()));
    (s.title.number, s.title.by, s.title.date) = ("AB-0042".into(), "M. Example".into(), "2026-12-31".into());
    s.set_more("Checked by", "N. Example");
    (all, s)
}
fn told(s: &Sheet, all: &Solids) -> Vec<String> { s.breaches(all, &hands()).iter().map(|b| b.what.english().to_string()).collect() }

#[test]
fn a_good_drawing_breaks_nothing() {
    let mut parts: Vec<(String, Body)> = zoo().into_iter().filter(|z| z.1.edges.len() < 400).map(|(n, b)| (n.to_string(), b)).collect();
    for t in [0.3, 0.6, 1.1] { parts.push((format!("wedge {t}"), wedge(t))); }
    parts.push(("flange".into(), flange(&[90.0, 210.0, 330.0])));
    parts.push(("axle".into(), axle()));
    let mut n = 0;
    for (name, b) in parts {
        let (all, mut s) = good(b);
        // what is too large or too small for these scales is its own business
        if !rules().scales.iter().any(|x| (x / s.scale - 1.0).abs() < 1e-9) || s.views.iter().any(|v| v.scale.is_some_and(|x| !rules().scales.contains(&x))) { continue; }
        assert_eq!(told(&s, &all), Vec::<String>::new(), "{name}");
        let was = s.clone();
        assert_eq!(s.mend_all(&all, &hands()), 0);
        assert_eq!(s, was, "{name}: nothing to mend changes nothing");
        n += 1;
    }
    assert!(n >= 8, "{n}");
}

/// Ten faults by hand, and some more. Each is found, by its own words, and no other.
#[test]
fn every_fault_is_found_and_no_other() {
    type Put = fn(&mut Sheet, &Solids);
    let first = |s: &Sheet| s.sizes.iter().find(|q| matches!(q.what, Measure::Distance { .. })).unwrap().id;
    let fit: Put = |s, _| { let i = s.sizes.iter().position(|q| matches!(q.what, Measure::Hole { .. })).unwrap(); s.sizes[i].tolerance = Tolerance::Fit { code: "H8".into(), limits: false }; };
    let faults: Vec<(&str, Put, Option<&str>)> = vec![
        ("The paper is A0", |s, all| s.change(all, Paper::A0, false, Some(s.scale), false), Some("A")),
        ("The scale is", |s, all| s.change(all, s.paper, s.upright, Some(0.25), s.third), Some("")),
        ("Sizes are in inches", |s, all| s.set_unit(all, Unit::Inch, false), Some("")),
        ("It is drawn in the third angle", |s, all| s.change(all, s.paper, s.upright, Some(s.scale), true), Some("")),
        ("Visible lines are 0.35 mm thick", |s, _| s.pen = 0.35, Some("")),
        ("General tolerances are ISO 2768-c", |s, _| s.general = General::Coarse, Some("")),
        ("Other surfaces are “Ra 12.5”", |s, _| s.title.surfaces = "Ra 12.5".into(), Some("")),
        ("Nothing is said about other edges", |s, _| s.title.edges.clear(), Some("")),
        ("The field “Drawing number” is empty", |s, _| s.title.number.clear(), None),
        ("The field “Checked by” is empty", |s, _| s.set_more("Checked by", " "), None),
        ("The field “Date” is empty", |s, _| s.title.date.clear(), Some("")),
        ("The field “Drawn by” is empty", |s, _| s.title.by.clear(), Some("")),
        ("The drawing number is “ab 42”", |s, _| s.title.number = "ab 42".into(), None),
        ("The drawing number is “ab 0042”", |s, _| s.title.number = "ab 0042".into(), Some("")),
        ("The material is Unobtainium", |s, _| s.title.material = "Unobtainium".into(), None),
        ("The material is en aw 6082", |s, _| s.title.material = "en aw 6082".into(), Some("")),
        ("A size has the fit H8", fit, None),
        ("A tolerance is 0.004 mm wide", |s, _| { let i = s.sizes.iter().position(|q| matches!(q.what, Measure::Distance { .. })).unwrap(); s.sizes[i].tolerance = Tolerance::Both(0.002); }, None),
        ("A view is drawn", |s, _| s.views[0].scale = Some(0.4), Some("")),
        ("General tolerances are “ISO 2768-v”", |s, _| s.title.tolerances = "ISO 2768-v".into(), Some("")),
    ];
    for (what, put, mends) in faults {
        for b in [drilled(), plate()] {
            let (all, mut s) = good(b);
            assert_eq!(told(&s, &all), Vec::<String>::new());
            first(&s);
            put(&mut s, &all);
            let l = s.breaches(&all, &hands());
            assert_eq!(l.len(), 1, "{what}: {:?}", told(&s, &all));
            assert!(l[0].what.english().starts_with(what), "{what}: {}", l[0].what.english());
            assert!(!l[0].why.english().is_empty());
            assert_eq!(l[0].fix.is_some(), mends.is_some(), "{what}");
            let Some(f) = &l[0].fix else { assert_eq!(s.mend_all(&all, &hands()), 0); continue };
            assert!(!f.name().english().is_empty());
            s.mend(&all, f);
            assert_eq!(told(&s, &all), Vec::<String>::new(), "{what}: mended");
            assert!(s.draw(&all).troubles.is_empty(), "{what}");
        }
    }
}

/// All at once: every one is listed, one click mends what can be mended, and the rest stays in the list.
#[test]
fn all_at_once() {
    let (all, mut s) = good(plate());
    s.change(&all, Paper::A0, false, Some(0.25), true);
    (s.pen, s.general, s.unit) = (1.0, General::VeryCoarse, Unit::Inch);
    (s.title.surfaces, s.title.edges, s.title.number, s.title.by, s.title.date, s.title.material) = ("".into(), "+1".into(), "".into(), "".into(), "".into(), "Cheese".into());
    assert_eq!(told(&s, &all).len(), 10, "{:?}", told(&s, &all));
    assert!(s.mend_all(&all, &hands()) >= 10);
    assert_eq!(told(&s, &all).into_iter().collect::<BTreeSet<_>>(), ["The field “Drawing number” is empty", "The material is Cheese"].map(String::from).into());
    // and it still lies on its paper
    let d = s.draw(&all);
    for v in &d.views { assert!(v.on.min.x > 0.0 && v.on.min.y > 0.0 && v.on.max.x < d.w && v.on.max.y < d.h, "{:?}", v.on); }
    assert!(d.sizes.len() >= 4);
}

/// In an assembly the part is named that is made of something else.
#[test]
fn materials_of_an_assembly() {
    let mut l = unit();
    for b in &mut l { b.material = "S235JR".into(); }
    l[1].material = "Cheese".into();
    let all = Solids::new(&l);
    let mut s = Sheet::propose(&all, &Wish::default());
    s.rules = Some(Arc::new(Rules { materials: rules().materials, ..Rules::default() }));
    let t = told(&s, &all);
    assert_eq!(t, [format!("{} is made of Cheese", l[1].name)]);
}

/// A field a rule asks for has its place on the paper, and one can click on it.
#[test]
fn an_asked_field_has_a_place() {
    let (all, mut s) = good(plate());
    s.set_more("Checked by", "");
    let b = s.breaches(&all, &hands());
    let On::Field(i) = b[0].on else { panic!("{:?}", b[0].on) };
    let r = s.field_box(i as usize);
    assert_eq!(s.cell_at(r.mid()), Some(i));
    assert!(s.draw(&all).items.iter().any(|i| matches!(&i.draw, Draw::Text(t) if t.text == "Checked by" && r.has(t.at))));
}

#[test]
fn layers_of_a_dxf_are_those_of_the_company() {
    let (all, mut s) = good(bracket());
    let plain = { let mut t = s.clone(); t.rules = None; t };
    let (a, b) = (dxf(&plain.draw(&all).dxf()), dxf(&s.draw(&all).dxf()));
    assert!(b.layers.contains(&"KONTUR".into()) && !b.layers.contains(&"VISIBLE".into()), "{:?}", b.layers);
    let n = |d: &crate::files::Dxf, l: &str| d.all.iter().filter(|t| t.layer == l).count();
    assert_eq!(n(&a, "VISIBLE"), n(&b, "KONTUR"));
    assert_eq!(n(&a, "HIDDEN"), n(&b, "HIDDEN"));
    // two sorts on one layer: each keeps its own line
    let two = |line| Rules { coats: vec![Coat { of: Sort::Visible, name: "Maße 1".into(), color: 2, line: Stroke::Continuous }, Coat { of: Sort::Hidden, name: "Maße 1".into(), color: 4, line }], ..Rules::default() };
    s.rules = Some(Arc::new(two(Stroke::Hidden)));
    let t = s.draw(&all).dxf();
    let d = dxf(&t);
    assert_eq!(d.layers.iter().filter(|l| *l == "Masse_1").count(), 1, "{:?}", d.layers);
    assert_eq!(n(&d, "Masse_1"), n(&a, "VISIBLE") + n(&a, "HIDDEN"));
    assert!(t.contains("  8\r\nMasse_1\r\n  6\r\nHIDDEN\r\n"));
    assert!(two(Stroke::Hidden).faults().len() >= 2);
    // dashes on a layer with solid lines are drawn one by one
    s.rules = Some(Arc::new(two(Stroke::Continuous)));
    assert!(n(&dxf(&s.draw(&all).dxf()), "Masse_1") > n(&d, "Masse_1"));
    // for the laser too
    let all = Solids::new(&[plate()]);
    let o = Outline { outside: vec![vec![Trace::circle(v2(0.0, 0.0), 5.0)]], ..Outline::default() };
    assert!(o.dxf_on(&[Coat { of: Sort::Outside, name: "CUT".into(), color: 3, line: Stroke::Continuous }]).contains("\r\nCUT\r\n"));
    assert!(o.dxf().contains("OUTSIDE") && !all.is_empty());
}

#[test]
fn in_a_file_and_back() {
    let r = rules();
    assert_eq!(Rules::from_text(&r.to_text()).unwrap(), r);
    assert_eq!(Rules::from_text(&Rules::default().to_text()).unwrap(), Rules::default());
    let (all, s) = good(plate());
    let t = s.to_text();
    assert!(t.starts_with("paper 3"));
    assert_eq!(Sheet::from_text(&t).unwrap(), s);
    assert!(Sheet::from_text(&t).unwrap().breaches(&all, &hands()).is_empty());
    // by hand, with notes, another order and lines of Windows
    let own = "\u{feff}# ours\r\nrules 1\r\n\r\nmaterial \"S235JR\"\r\n  letters 5 \r\nname \"We\"\r\n# and more\r\npapers A4 A3\r\nend\r\n";
    let q = Rules::from_text(own).unwrap();
    assert_eq!((q.letters, q.papers.len(), &q.name[..], q.materials.len()), (Some(5.0), 2, "We", 1));
    for bad in ["", "rules 2\nend\n", "sheet\n", "rules 1\n", "rules 1\nend\nname \"a\"\n", "rules 1\npapers A9\nend", "rules 1\npapers\nend", "rules 1\nscales 0\nend", "rules 1\nlayer visible \"a\" 300 hidden\nend", "rules 1\nlayer roof \"a\" 3 hidden\nend", "rules 1\nneed title\nend", "rules 1\npen 0.5 0.7\nend"] { assert!(Rules::from_text(bad).is_err(), "{bad}"); }
    // damaged at random
    let t = r.to_text();
    let mut rnd = Rnd(5);
    for _ in 0..3000 { let mut c: Vec<char> = t.chars().collect(); for _ in 0..3 { let i = (rnd.next() * c.len() as f64) as usize; match (rnd.next() * 3.0) as u32 { 0 => { c.remove(i); } 1 => c.insert(i, ['"', ' ', '9', '\n', '-', 'x'][(rnd.next() * 6.0) as usize]), _ => { let k = (i + 7) % c.len(); c.swap(i, k); } } } if let Ok(q) = Rules::from_text(&c.into_iter().collect::<String>()) { q.faults(); } }
}

/// What a sheet does already is a good beginning: with its own rules nothing breaks one, except fields that are empty.
#[test]
fn rules_from_a_drawing() {
    for b in [plate(), bracket(), shaft()] {
        let (all, mut s) = good(b);
        s.rules = Some(Arc::new(Rules::of(&s, &all)));
        assert_eq!(told(&s, &all), Vec::<String>::new());
        assert!(s.rules.as_ref().unwrap().faults().is_empty());
    }
    let clash = Rules { pen: Some(0.25), letters: Some(3.5), unit: Some(Unit::Inch), papers: vec![Paper::A4], ..Rules::default() };
    assert_eq!(clash.faults().len(), 2);
}

/// Mending takes the nearest paper and scale with which everything fits, and not simply the largest.
#[test]
fn mending_changes_as_little_as_possible() {
    for b in [plate(), bracket(), wedge(0.6)] {
        let all = Solids::new(std::slice::from_ref(&b));
        let good = Sheet::propose(&all, &Wish { paper: Some(Paper::A3), ..Wish::default() });
        let hands = Hands { by: String::new(), date: "2027-01-01".into() };
        let mut s = good.clone();
        s.set_rules(&all, Some(Arc::new(Rules { papers: vec![Paper::A4, Paper::A2, Paper::A1, Paper::A0], ..Rules::default() })));
        let l = s.breaches(&all, &hands);
        s.mend(&all, l.iter().find_map(|b| b.fix.as_ref()).unwrap());
        assert!(s.paper <= Paper::A2 && s.scale == good.scale, "{:?} at {}", s.paper, s.scale);
        // another scale: the next one, on the same paper
        let mut s = good.clone();
        s.set_rules(&all, Some(Arc::new(Rules { scales: vec![0.5 * s.scale, 0.1 * s.scale, 20.0 * s.scale], ..Rules::default() })));
        s.mend_all(&all, &hands);
        assert_eq!((s.paper, s.scale), (good.paper, 0.5 * good.scale));
    }
}

/// A new drawing begins on a paper that the company uses.
#[test]
fn a_new_drawing_takes_their_paper() {
    for b in [plate(), bracket(), wedge(0.6), axle()] {
        let all = Solids::new(std::slice::from_ref(&b));
        for papers in [vec![Paper::A2, Paper::A1], vec![Paper::A4, Paper::A0], vec![Paper::A4]] {
            let s = Sheet::propose(&all, &Wish { rules: Some(Arc::new(Rules { papers: papers.clone(), ..Rules::default() })), ..Wish::default() });
            assert!(papers.contains(&s.paper) && s.draw(&all).sizes.iter().all(|q| !q.tight), "{papers:?}: {:?}", s.paper);
        }
    }
}
