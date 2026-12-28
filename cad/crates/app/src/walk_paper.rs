//! The drawing page, at the desk: from the part to a sheet for the workshop, and back.
use crate::num::N;
use crate::paper::On;
use crate::walk::Desk;
use app_doc::At;
use app_paper::{Measure, Sheet, Size, Tag, Tolerance, ViewId, What};
use app_ui::geom::Pt;

impl Desk {
    fn at_paper(name: &str) -> Self {
        let mut d = Self::new(name);
        d.go("sample; wait 100; click Drawing; wait 100");
        assert!(d.app().paper().is_some(), "{}", d.told());
        d
    }
    #[track_caller]
    fn sheet(&self) -> &Sheet { self.app().sheet_now().expect("no sheet is open") }
    /// The size on the paper that reads like this.
    #[track_caller]
    fn reads(&self, words: &str) -> &Size {
        let p = self.app().paper().unwrap().drawn.as_ref().unwrap();
        let of = |q: &Size| p.page.sizes.iter().find(|m| m.size == q.id).map_or(String::new(), |m| crate::paper::reads(q, m.value));
        let s = self.sheet();
        s.sizes.iter().find(|q| of(q) == words).unwrap_or_else(|| panic!("no size reads {words}: {:?}", s.sizes.iter().map(of).collect::<Vec<_>>()))
    }
    /// The middle of its text on the screen.
    fn text_of(&self, words: &str) -> Pt { let id = self.reads(words).id; let p = self.app().paper().unwrap().drawn.as_ref().unwrap(); self.app().paper_seen(p.page.sizes.iter().find(|m| m.size == id).unwrap().on) }
    /// A place of the part in one view on the screen.
    fn in_view(&self, v: ViewId, x: f64, y: f64) -> Pt { let p = self.app().paper().unwrap().drawn.as_ref().unwrap(); self.app().paper_seen(p.page.views.iter().find(|s| s.view == v).unwrap().paper(kern_math::Vec2::new(x, y))) }
    fn press(&mut self, p: Pt) -> &mut Self { self.go(&format!("click {} {}; wait 100", p.x, p.y)) }
}

#[test]
fn a_part_becomes_a_drawing() {
    let mut d = Desk::at_paper("paper");
    // views, sizes and the title block are there, and nothing is missing
    let s = d.sheet().clone();
    assert!(s.views.len() >= 3 && s.sizes.len() > 8);
    assert!(d.says("Everything has its size"), "{:?}", d.app().paper().unwrap().lacks);
    // every text lies on the paper, and none is hard to read
    let p = d.app().paper().unwrap().drawn.clone().unwrap();
    for m in &p.page.sizes { assert!(m.on.x > 0.0 && m.on.y > 0.0 && m.on.x < p.page.w && m.on.y < p.page.h && !m.tight, "{m:?}"); }
    assert_eq!(d.s.cut(), Vec::<String>::new());
    // F1 opens the guide about drawings
    d.go("key F1; wait 50");
    assert_eq!(d.app().guide_now(), "parts/drawings.md");
    d.go("key F1; wait 50");
    // it was no step of its own: going back undoes the part, and the drawing stays with it
    d.go("click Back to the part; wait 50");
    assert!(d.app().paper().is_none());
    d.go("click Drawing; wait 100");
    assert_eq!(*d.sheet(), s);
    d.go("key Esc; wait 50");
    assert!(d.app().paper().is_none());
}

#[test]
fn the_export_page_leads_to_it() {
    let mut d = Desk::new("paper-export");
    d.go("sample; wait 100; click Export; wait 100; click A workshop drawing; wait 50");
    assert_eq!(d.s.cut(), Vec::<String>::new());
    d.go("click Open the drawing; wait 100");
    assert!(d.app().paper().is_some() && d.sheet().views.len() > 2, "{}", d.told());
}

#[test]
fn a_size_of_the_sheet_changes_the_part() {
    let mut d = Desk::at_paper("paper-size");
    let p = d.text_of("150");
    d.press(p);
    let id = d.reads("150").id;
    assert_eq!(d.app().paper().unwrap().sel, Some(On::Size(id)));
    assert!(matches!(d.app().size_drive(id), Some(N::Doc(At::Step(..) | At::Param(..)))), "{:?}", d.app().size_drive(id));
    assert_eq!(d.s.cut(), Vec::<String>::new());
    // written into the paper, the part follows and so does the sheet
    let was = d.volume();
    d.go(&format!("double {} {}; type 160; key Enter; wait 200", p.x, p.y));
    assert_eq!(d.reads("160").id, id);
    assert!(d.volume() > was);
    d.go("key Ctrl Z; wait 200");
    assert_eq!(d.reads("150").id, id);
    assert!((d.volume() - was).abs() < 1e-6 * was);
}

#[test]
fn sizes_get_tolerances() {
    let mut d = Desk::at_paper("paper-fit");
    let p = d.text_of("⌀30");
    d.press(p);
    let id = d.reads("⌀30").id;
    let n = d.sheet().sizes.len();
    d.go("click As the sheet says; wait 50; click Fit; wait 100");
    assert!(matches!(&d.sheet().get(id).unwrap().tolerance, Tolerance::Fit { code, .. } if code == "H7"), "{:?}", d.sheet().get(id));
    assert_eq!(d.s.cut(), Vec::<String>::new());
    d.go("key Ctrl Z; wait 100");
    assert_eq!(d.sheet().get(id).unwrap().tolerance, Tolerance::None);
    // it goes, and the check says what is missing now
    d.press(p).go("key Del; wait 200");
    assert_eq!(d.sheet().sizes.len(), n - 1);
    assert!(!d.says("Everything has its size"));
    d.go("click Add; wait 200");
    assert!(d.says("Everything has its size"), "{:?}", d.app().paper().unwrap().lacks);
    assert_eq!(d.sheet().sizes.len(), n);
    assert!(matches!(d.reads("⌀30").what, Measure::Hole { .. }));
}

#[test]
fn tools_of_the_strip() {
    let mut d = Desk::at_paper("paper-tools");
    let main = d.sheet().views[0].id;
    let n = d.sheet().views.len();
    // a cut through the small bore, across the part
    let p = d.in_view(main, 150.0, 9.0);
    d.go("key Shift S; click Section");
    d.press(p);
    assert_eq!(d.sheet().views.len(), n + 1, "{}", d.told());
    assert!(matches!(d.sheet().views.last().unwrap().what, What::Section { of, .. } if of == main));
    assert_eq!(d.s.cut(), Vec::<String>::new());
    d.go("key Del; wait 100");
    assert_eq!(d.sheet().views.len(), n);
    // a circle around the first small hole
    let (p, q) = (d.in_view(main, 0.0, 27.0), d.in_view(main, 9.0, 27.0));
    d.go("click Detail").press(p).press(q);
    assert!(matches!(d.sheet().views.last().unwrap().what, What::Detail { of, .. } if of == main), "{}", d.told());
    // the view is pulled, and one step back puts it where it was
    let id = d.sheet().views[0].id;
    let was = d.sheet().view(id).unwrap().at;
    d.go("click Done; wait 50");
    let p = d.in_view(main, 60.0, 3.0);
    d.go(&format!("drag {} {} 0 40; wait 100", p.x, p.y));
    assert!(d.sheet().view(id).unwrap().at.y > was.y + 5.0, "{:?} {was:?}", d.sheet().view(id).unwrap().at);
    d.go("key Ctrl Z; wait 100");
    assert_eq!(d.sheet().view(id).unwrap().at, was);
}

#[test]
fn notes_faces_and_surfaces() {
    let mut d = Desk::at_paper("paper-signs");
    let main = d.sheet().views[0].id;
    // what is typed after the click goes into the note, and is no key for a tool
    let p = d.app().paper_seen(kern_math::Vec2::new(70.0, 40.0));
    d.go("click Note").press(p).go("type Break sharp edges; key Enter; wait 100");
    assert!(d.sheet().sizes.iter().any(|q| matches!(&q.what, Measure::Note { text, .. } if text == "Break sharp edges")), "{:?}", d.sheet().sizes.last());
    assert_eq!(d.app().paper().unwrap().hand, None);
    // a position without a face to measure from says so, and with one it is whole
    let p = d.in_view(main, 159.0, 0.0);
    d.go("click 654 74; wait 30; click Position").press(p);
    assert!(matches!(&d.sheet().sizes.last().unwrap().what, Measure::Frame { to, .. } if to.is_empty()), "{}", d.told());
    assert!(d.says("It needs a reference face: choose Tolerance above, then Reference face."));
    assert_eq!(d.s.cut(), Vec::<String>::new());
    d.go("key Ctrl Z; wait 100");
    let front = d.sheet().views.iter().find(|v| matches!(v.what, What::Section { .. })).unwrap().id;
    let p = d.in_view(front, 70.0, 0.0);
    d.go("click 654 74; wait 30; click Reference face").press(p);
    let id = d.sheet().sizes.last().unwrap().id;
    assert!(matches!(d.sheet().get(id).unwrap().what, Measure::Datum { letter: 'A', .. }), "{}", d.told());
    assert!(d.app().paper().unwrap().drawn.as_ref().unwrap().page.sizes.iter().any(|m| m.size == id && !m.tight));
}

#[test]
fn a_drawing_is_kept_and_leaves_as_files() {
    let mut d = Desk::at_paper("paper-files");
    let s = d.sheet().clone();
    let at = std::env::temp_dir().join(format!("cad-paper-{}", std::process::id()));
    for end in ["pdf", "dxf", "svg"] {
        let f = at.with_extension(end);
        d.go(&format!("paper {}; wait 100", f.display()));
        let b = std::fs::read(&f).unwrap();
        std::fs::remove_file(&f).unwrap();
        assert!(b.len() > 4000, "{end}");
        match end { "pdf" => assert!(b.starts_with(b"%PDF-")), "dxf" => { let t = String::from_utf8(b).unwrap(); assert!(t.trim_end().ends_with("EOF") && t.contains("Upper link")); } _ => assert!(b.starts_with(b"<svg") || b.starts_with(b"<?xml")) }
    }
    // in the text of the part, word for word
    let mut p = app_doc::file::Project::new("Kept");
    p.add(app_doc::file::What::Part(d.app().work().unwrap().part.clone()));
    let again = app_doc::file::Project::read(&p.write()).unwrap();
    assert_eq!(again.items[0].part().unwrap().sheets.iter().map(|s| (**s).clone()).collect::<Vec<_>>(), [s]);
    assert!(d.app().paper().unwrap().drawn.as_ref().unwrap().page.items.iter().any(|i| matches!(i.of, Tag::Title(_))));
}
