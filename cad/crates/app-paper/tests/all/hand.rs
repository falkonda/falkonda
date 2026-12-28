use crate::common::*;
use app_paper::*;

fn sheet(b: &Body) -> (Solids, Sheet) { let all = Solids::new(std::slice::from_ref(b)); let s = Sheet::propose(&all, &Wish::default()); (all, s) }

#[test]
fn one_click_asks_for_what_the_line_is() {
    let b = plate();
    let all = Solids::new(std::slice::from_ref(&b));
    let mut s = Sheet::new(Paper::A3, false);
    let v = s.add(What::From(Look::ABOVE), v2(200.0, 150.0));
    let p = s.draw(&all);
    let shown = &p.views[0];
    let at = |x: f64, y: f64| { let q = shown.paper(v2(x, y)); let Some(Item { of: Tag::Line { of, .. }, .. }) = p.pick(q, 1.0) else { panic!("nothing at {x} {y}") }; all.line_ref(&shown.look, *of, v2(x, y), 0.5).unwrap() };
    let bore = at(38.0, 30.0);
    assert!(matches!(s.guess(&all, v, &bore), Ok(Measure::Hole { .. })), "{:?}", s.guess(&all, v, &bore));
    let side = at(40.0, 0.0);
    assert!(matches!(s.guess(&all, v, &side), Ok(Measure::Distance { a, b, .. }) if a == b));
    // from the bore to the side: straight, wherever it is to stand
    assert!(matches!(s.between(&all, v, &bore, &side, None), Ok(Measure::Distance { .. })));
    assert!(matches!(s.between(&all, v, &side, &side, None), Ok(Measure::Distance { a, b, .. }) if a == b));
    let up = at(120.0, 30.0);
    assert!(matches!(s.between(&all, v, &up, &side, None), Ok(Measure::Angle { .. })), "{:?}", s.between(&all, v, &up, &side, None));
}

#[test]
fn a_view_finds_a_free_place() {
    let b = plate();
    let (all, mut s) = sheet(&b);
    let before = s.draw(&all).views.len();
    let main = s.views[0].id;
    let (id, room) = s.put(&all, What::From(Look::BACK));
    let d = s.draw(&all);
    assert_eq!(d.views.len(), before + 1);
    let on = d.views.iter().find(|v| v.view == id).unwrap().on;
    if room { for v in d.views.iter().filter(|v| v.view != id) { assert!(!v.on.meets(&on), "{:?} {on:?}", v.on); } }
    // through the bore, seen from below
    let (cut, _) = s.cut_at(&all, main, v2(30.0, 30.0), None).unwrap();
    assert!(s.troubles(&all).is_empty() && matches!(s.view(cut).unwrap().what, What::Section { .. }));
    // a click anywhere in the bore means the bore, and the same cut is not made twice, from the other side neither
    let same = |s: &Sheet| s.views.iter().filter(|v| matches!(v.what, What::Section { .. })).count();
    let (mut t, had) = (s.clone(), same(&s));
    let (a, _) = t.cut_at(&all, main, v2(31.0, 32.0), None).unwrap();
    assert!(!matches!(&t.view(a).unwrap().what, What::Section { cut, .. } if cut.through[0].at.part == Part::Place));
    while t.cut_at(&all, main, v2(29.0, 28.0), None).is_ok() { assert!(same(&t) <= had + 2); }
    // and from the other side
    s.aim(&all, cut, v2(0.0, 1.0));
    let (at, of) = (s.view(cut).unwrap().at, s.view(main).unwrap().at);
    assert!((at.x - of.x).abs() < 1e-9 && (at.y - of.y).abs() > 1.0 && s.troubles(&all).is_empty(), "{at:?} {of:?}");
    // where no plane meets the part there is nothing to cut
    let n = s.views.len();
    assert!(s.cut_at(&all, main, v2(3000.0, 3000.0), None).is_err());
    assert_eq!(s.views.len(), n);
}

#[test]
fn views_never_lie_on_each_other() {
    let b = plate();
    let (all, mut s) = sheet(&b);
    let (main, was) = (s.views[0].id, s.paper);
    // one cut after the other, until the paper has to grow
    for x in [38.0, 60.0, 80.0, 100.0] {
        let (id, _, room) = s.roomy(&all, |s| s.cut_at(&all, main, v2(x, 30.0), None)).unwrap();
        assert!(room);
        let d = s.draw(&all);
        let on = |i: ViewId| d.views.iter().find(|v| v.view == i).unwrap().on;
        for v in d.views.iter().filter(|v| v.view != id) { assert!(!v.on.meets(&on(id)), "{:?} lies on {:?}", on(id), v.on); }
        assert!(d.sizes.iter().all(|q| !q.tight));
    }
    assert!(s.paper > was);
}

#[test]
fn other_paper_keeps_what_was_done() {
    let b = plate();
    let (all, mut s) = sheet(&b);
    // untouched: laid out anew, and then as good as if it had been asked for
    s.title.title = "Plate".into();
    let mut t = s.clone();
    t.change(&all, Paper::A2, false, None, true);
    let new = Sheet::propose(&all, &Wish { paper: Some(Paper::A2), upright: Some(false), third: true, ..Wish::default() });
    assert_eq!((t.views.clone(), t.scale, t.title.title.as_str()), (new.views, new.scale, "Plate"));
    // worked on: nothing goes
    let v = s.views[0].id;
    let id = s.measure(v, Measure::Note { of: None, text: "Mine".into() });
    let n = (s.views.len(), s.sizes.len());
    let half = s.scale * 0.5;
    s.change(&all, Paper::A2, true, Some(half), true);
    assert_eq!((s.views.len(), s.sizes.len(), s.scale, s.third, s.upright), (n.0, n.1, half, true, true));
    assert!(s.get(id).is_some() && s.troubles(&all).is_empty());
}
