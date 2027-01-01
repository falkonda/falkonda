//! Frames and title blocks of a company: its name and sign above the usual block, or a whole frame of its own.
use app_paper::*;
use crate::common::*;
use std::sync::Arc;

fn told(d: &Drawing) -> Vec<String> { d.items.iter().filter_map(|i| if let Draw::Text(t) = &i.draw { Some(t.text.clone()) } else { None }).collect() }
fn has(d: &Drawing, w: &str) -> bool { told(d).iter().any(|t| t == w) }
fn at(d: &Drawing, w: &str) -> Rect { d.items.iter().find_map(|i| if let Draw::Text(t) = &i.draw && t.text == w { Some(Rect::of(t.frame())) } else { None }).unwrap_or_else(|| panic!("{w} in {:?}", told(d))) }
fn square(x: f64, y: f64, a: f64) -> Vec<kern_math::Vec2> { vec![v2(x, y), v2(x + a, y), v2(x + a, y + a), v2(x, y + a)] }
fn line(x: f64, y: f64, u: f64, v: f64) -> (Trace, f64) { (Trace::line(v2(x, y), v2(u, v)), 0.5) }
fn frame(x: f64, y: f64, u: f64, v: f64) -> Vec<(Trace, f64)> { vec![line(x, y, u, y), line(u, y, u, v), line(u, v, x, v), line(x, v, x, y)] }
fn word(x: f64, y: f64, t: &str) -> Word { Word { at: v2(x, y), text: t.into(), h: 3.5, turn: 0.0, side: 0.0, room: 0.0 } }

/// A frame of A3 as a company has it: a border of 10 mm, and a block of 200 by 30 in the corner with four fields.
fn own() -> Page {
    let mut l = frame(10.0, 10.0, 410.0, 287.0);
    l.extend(frame(210.0, 257.0, 410.0, 287.0));
    l.extend([line(210.0, 272.0, 410.0, 272.0), line(310.0, 257.0, 310.0, 287.0)]);
    Page::of(l, vec![word(212.0, 268.0, "{title}"), word(312.0, 268.0, "<DWG NO>"), word(212.0, 283.0, "Rev. {rev}, {Customer}"), word(312.0, 283.0, "{scale}"), word(212.0, 262.0, "ACME Ltd.")]).unwrap()
}

#[test]
fn a_company_has_its_name_sign_and_fields_above_the_block() {
    let s = Solids::new(&[plate()]);
    let t = Template { name: "ACME".into(), company: "ACME Ltd.".into(), logo: Logo::new(vec![square(0.0, 0.0, 40.0), square(10.0, 10.0, 20.0)]), more: vec![("Customer".into(), String::new()), ("Checked by".into(), "QA".into())], pages: vec![] };
    let mut p = Sheet::propose(&s, &Wish { template: Some(Arc::new(t)), ..Wish::default() });
    let d = p.draw(&s);
    assert!(has(&d, "ACME Ltd.") && has(&d, "Customer") && has(&d, "QA"), "{:?}", told(&d));
    assert!(d.troubles.is_empty() && p.missing(&s).is_empty() && d.sizes.iter().all(|q| !q.tight));
    // the sign has its hole: a ring, with nothing in the middle
    let logo: Vec<_> = d.items.iter().filter(|i| i.of == Tag::Frame).filter_map(|i| if let Draw::Fill { edge, .. } = &i.draw { Some(edge) } else { None }).collect();
    let area = |l: &[kern_math::Vec2]| (0..l.len()).map(|i| l[i].cross(l[(i + 1) % l.len()])).sum::<f64>().abs() / 2.0;
    let b = Rect::of(logo.iter().flat_map(|l| l.iter().copied()));
    near(logo.iter().map(|l| area(l)).sum::<f64>(), 0.75 * b.w() * b.h(), 1e-6, "the ring");
    // no view and no size stands on the larger block
    let top = at(&d, "ACME Ltd.").min.y - 4.0;
    for v in &d.views { assert!(!(v.on.max.y > top && v.on.max.x > d.w - 190.0), "{:?} {top}", v.on); }
    // the value of a field belongs to the drawing, its name to the template
    assert_eq!(p.more(), [("Customer".to_string(), String::new()), ("Checked by".into(), "QA".into())]);
    p.set_more("Customer", "Mill 7");
    assert!(has(&p.draw(&s), "Mill 7"));
    assert_eq!(p.title.more, [("Customer".to_string(), "Mill 7".to_string())]);
}

#[test]
fn a_frame_of_ones_own_is_filled_in() {
    let s = Solids::new(&[plate()]);
    let t = Arc::new(Template { name: "Own".into(), pages: vec![own()], ..Template::default() });
    let mut p = Sheet::propose(&s, &Wish { template: Some(t), paper: Some(Paper::A3), upright: Some(false), ..Wish::default() });
    p.title.number = "77-12".into();
    p.title.revision = "C".into();
    p.set_more("Customer", "Mill 7");
    let d = p.draw(&s);
    for w in ["Part", "77-12", "Rev. C, Mill 7", &p.cell(Cell::Scale, &s), "ACME Ltd."] { assert!(has(&d, w), "{w} in {:?}", told(&d)); }
    // nothing of the usual block is there
    for w in ["Drawing number", "First angle", "General tolerances"] { assert!(!has(&d, w)); }
    assert_eq!(p.page().unwrap().inner, Rect::new(10.0, 10.0, 400.0, 277.0));
    assert_eq!(p.page().unwrap().keep, [Rect::new(210.0, 257.0, 200.0, 30.0)]);
    assert!(d.troubles.is_empty() && d.sizes.iter().all(|q| !q.tight), "{:?}", d.troubles);
    for v in &d.views { assert!(!v.on.meets(&Rect::new(210.0, 257.0, 200.0, 30.0)), "{:?}", v.on); }
    // a click on a field is a click into it
    assert_eq!(p.cell_at(v2(315.0, 265.0)), Cell::ALL.iter().position(|c| *c == Cell::Number).map(|i| i as u8));
    // on paper it has no frame for, the usual one is there
    p.change(&s, Paper::A2, false, None, false);
    assert!(p.page().is_none() && has(&p.draw(&s), "Drawing number"));
}

#[test]
fn words_that_are_too_long_get_smaller_in_their_field() {
    let s = Solids::new(&[plate()]);
    let t = Arc::new(Template { pages: vec![own()], ..Template::default() });
    let mut p = Sheet::propose(&s, &Wish { template: Some(t), paper: Some(Paper::A3), upright: Some(false), ..Wish::default() });
    p.title.title = "A name that is much longer than the field in which it has to stand on this sheet".into();
    let d = p.draw(&s);
    let r = at(&d, &p.title.title);
    assert!(r.max.x < 310.0 && r.min.x >= 212.0 - 1e-6, "{r:?}");
}

#[test]
fn a_frame_from_another_program_is_understood() {
    // in the middle of nowhere it is put onto its paper
    let l: Vec<_> = frame(1000.0, 1000.0, 1400.0, 1277.0);
    let p = Page::of(l, vec![]).unwrap();
    assert_eq!(p.size, Paper::A3.size(false));
    assert!((p.inner.mid() - v2(210.0, 148.5)).norm() < 1e-9, "{:?}", p.inner);
    // with the edge of the paper drawn as well, the inner one counts
    let mut l = frame(0.0, 0.0, 297.0, 210.0);
    l.extend(frame(20.0, 5.0, 292.0, 205.0));
    let p = Page::of(l, vec![]).unwrap();
    assert_eq!((p.size, p.inner), (Paper::A4.size(false), Rect::new(20.0, 5.0, 272.0, 200.0)));
    // one of America
    assert_eq!(Page::of(frame(12.7, 12.7, 419.1, 266.7), vec![]).unwrap().size, Paper::B.size(false));
    // the ways in which others write their fields
    for (t, w) in [("$PRPSHEET:\"Description\"", "{description}"), ("%TITLE%", "{title}"), ("<<Drawn By>>", "{drawn by}"), ("plain", "plain"), ("5 < 6", "5 < 6")] { let q = Page::of(frame(10.0, 10.0, 410.0, 287.0), vec![word(300.0, 280.0, t)]).unwrap(); assert_eq!(q.words[0].text.to_lowercase(), w); }
    assert!(Page::of(frame(0.0, 0.0, 5000.0, 4000.0), vec![]).unwrap_err().contains("5000 × 4000 mm"));
    assert!(Page::of(vec![], vec![]).is_err());
}

#[test]
fn the_usual_frame_leaves_as_an_example_to_change() {
    let mut p = Sheet::new(Paper::A3, false);
    p.title.title = "Secret".into();
    let d = p.example();
    let t = told(&d);
    assert!(t.contains(&"{title}".to_string()) && t.contains(&"{number}".to_string()) && t.contains(&"{company}".to_string()) && !t.contains(&"Secret".to_string()), "{t:?}");
    // read again it is a frame that works
    let lines = d.items.iter().filter_map(|i| if let Draw::Line { trace, pen, .. } = &i.draw { Some((trace.clone(), *pen)) } else { None }).collect();
    let words = d.items.iter().filter_map(|i| if let Draw::Text(t) = &i.draw { Some(Word { at: t.at, text: t.text.clone(), h: t.h, turn: t.turn, side: 0.0, room: 0.0 }) } else { None }).collect();
    let page = Page::of(lines, words).unwrap();
    let r = page.inner;
    assert!((r.min - v2(20.0, 10.0)).norm() < 1e-6 && (r.max - v2(410.0, 287.0)).norm() < 1e-6, "{r:?}");
    let s = Solids::new(&[plate()]);
    let mut q = Sheet::propose(&s, &Wish { template: Some(Arc::new(Template { company: "ACME".into(), pages: vec![page], ..Template::default() })), paper: Some(Paper::A3), upright: Some(false), ..Wish::default() });
    q.title.number = "9".into();
    let d = q.draw(&s);
    assert!(has(&d, "9") && has(&d, "ACME") && has(&d, "ISO 2768-m") && d.troubles.is_empty(), "{:?} {:?}", told(&d), d.troubles);
}

#[test]
fn the_logo_keeps_its_place_in_the_example() {
    let s = Solids::new(&[plate()]);
    let t = Template { company: "ACME".into(), logo: Logo::new(vec![square(0.0, 0.0, 40.0), square(10.0, 10.0, 20.0)]), ..Template::default() };
    let q = Sheet::propose(&s, &Wish { template: Some(Arc::new(t.clone())), paper: Some(Paper::A3), upright: Some(false), ..Wish::default() });
    let sign = |d: &Drawing| d.items.iter().filter(|i| i.of == Tag::Frame && matches!(i.draw, Draw::Fill { .. })).map(|i| i.bounds()).fold(Rect::EMPTY, |a, b| a.with(&b));
    let was = sign(&q.draw(&s));
    let d = q.example();
    assert!(told(&d).contains(&"{logo}".to_string()) && sign(&d).is_empty());
    let lines = d.items.iter().filter_map(|i| if let Draw::Line { trace, pen, .. } = &i.draw { Some((trace.clone(), *pen)) } else { None }).collect();
    let words = d.items.iter().filter_map(|i| if let Draw::Text(t) = &i.draw { Some(Word { at: t.at, text: t.text.clone(), h: t.h, turn: t.turn, side: 0.0, room: 0.0 }) } else { None }).collect();
    let q = Sheet::propose(&s, &Wish { template: Some(Arc::new(Template { pages: vec![Page::of(lines, words).unwrap()], ..t })), paper: Some(Paper::A3), upright: Some(false), ..Wish::default() });
    let now = sign(&q.draw(&s));
    assert!((now.min - was.min).norm() < 1e-6 && (now.max - was.max).norm() < 1e-6, "{was:?} {now:?}");
}

#[test]
fn a_template_is_kept_in_the_sheet_and_as_a_file() {
    let s = Solids::new(&[plate()]);
    let t = Template { name: "ACME \"new\"".into(), company: "ACME".into(), logo: Logo::new(vec![square(0.0, 0.0, 40.0), square(10.0, 10.0, 20.0)]), more: vec![("Customer".into(), "x".into())], pages: vec![own()] };
    assert_eq!(Template::from_text(&t.to_text()).unwrap(), t, "{}", t.to_text());
    let mut p = Sheet::propose(&s, &Wish { template: Some(Arc::new(t)), ..Wish::default() });
    p.set_more("Customer", "Mill \\ 7");
    let text = p.to_text();
    assert!(text.starts_with("paper 2 "));
    assert_eq!(Sheet::from_text(&text).unwrap(), p, "{text}");
    for bad in ["", "frame 1\n", "template 9\nend\n", "template 1\npage 1 2\nend\n", "template 1\n"] { assert!(Template::from_text(bad).is_err(), "{bad}"); }
    // laid out anew it stays, and without it the usual block comes back
    let n = p.anew(&s, &Wish::default());
    assert_eq!((&n.template, &n.title.more), (&p.template, &p.title.more));
    p.set_template(&s, None);
    let d = p.draw(&s);
    assert!(!has(&d, "ACME") && d.troubles.is_empty(), "{:?}", d.troubles);
}

/// Pictures to look at: `LOOK=folder cargo test … look_at -- --ignored`
#[test]
#[ignore]
fn look_at() {
    let dir = std::env::var("LOOK").unwrap();
    let s = Solids::new(&[plate()]);
    let ring: Vec<_> = (0..40).map(|i| { let a = i as f64 / 40.0 * std::f64::consts::TAU; v2(20.0 + 14.0 * a.cos(), 20.0 + 14.0 * a.sin()) }).collect();
    let t = Template { name: "ACME".into(), company: "ACME Precision Ltd.".into(), logo: Logo::new(vec![square(0.0, 0.0, 40.0), ring]), more: vec![("Customer".into(), "Mill 7".into()), ("Checked by".into(), "QA".into()), ("Order".into(), "2027-001".into()), ("Coating".into(), "None".into())], pages: vec![] };
    let mut p = Sheet::propose(&s, &Wish { template: Some(Arc::new(t)), ..Wish::default() });
    std::fs::write(format!("{dir}/company.svg"), p.draw(&s).svg()).unwrap();
    std::fs::write(format!("{dir}/example.svg"), p.example().svg()).unwrap();
    p = Sheet::propose(&s, &Wish { template: Some(Arc::new(Template { pages: vec![own()], ..Template::default() })), paper: Some(Paper::A3), upright: Some(false), ..Wish::default() });
    std::fs::write(format!("{dir}/own.svg"), p.draw(&s).svg()).unwrap();
}
