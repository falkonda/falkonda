//! The drawing page, at the desk: from the part to a sheet for the workshop, and back.
use crate::num::N;
use crate::paper::On;
use crate::walk::Desk;
use app_doc::At;
use app_paper::{Cell, Measure, Sheet, Size, Tag, Tolerance, Unit, ViewId, What};
use app_ui::geom::Pt;

impl Desk {
    fn at_paper(name: &str) -> Self {
        let mut d = Self::new(name);
        d.go("sample; wait 100; click Drawing; wait 100");
        assert!(d.app().paper().is_some(), "{}", d.told());
        d
    }
    #[track_caller]
    pub fn sheet(&self) -> &Sheet { self.app().sheet_now().expect("no sheet is open") }
    /// The size on the paper that reads like this.
    #[track_caller]
    fn reads(&self, words: &str) -> &Size {
        let p = self.app().paper().unwrap().drawn.as_ref().unwrap();
        let of = |q: &Size| p.page.sizes.iter().find(|m| m.size == q.id).map_or(String::new(), |m| String::from(crate::paper::reads(self.sheet(), q, m.value)));
        let s = self.sheet();
        s.sizes.iter().find(|q| of(q) == words).unwrap_or_else(|| panic!("no size reads {words}: {:?}", s.sizes.iter().map(of).collect::<Vec<_>>()))
    }
    /// The middle of its text on the screen.
    fn text_of(&self, words: &str) -> Pt { let id = self.reads(words).id; let p = self.app().paper().unwrap().drawn.as_ref().unwrap(); self.app().paper_seen(p.page.sizes.iter().find(|m| m.size == id).unwrap().on) }
    /// A place of the part in one view on the screen.
    fn in_view(&self, v: ViewId, x: f64, y: f64) -> Pt { let p = self.app().paper().unwrap().drawn.as_ref().unwrap(); self.app().paper_seen(p.page.views.iter().find(|s| s.view == v).unwrap().paper(kern_math::Vec2::new(x, y))) }
    /// Clicks words in the panel at the right, turning the wheel over it until they show, and goes back to its top.
    #[track_caller]
    fn low(&mut self, words: &str) -> &mut Self {
        self.go("move 1470 500");
        for _ in 0..20 { if self.s.place(words, 0).is_some_and(|r| r.bottom() < 740.0) { break; } self.go("wheel 80; wait 100"); }
        self.go(&format!("click {words}; wait 300; move 1470 500; wheel -4000; wait 200"))
    }
    /// A picture to look at, if somebody asks for them with `SHOTS=folder`.
    fn snap(&mut self, name: &str) { if let Ok(to) = std::env::var("SHOTS") { self.go(&format!("wait 300; shot {to}/{name}.png")); } }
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
    let (p, q) = (d.in_view(main, -27.0, 0.0), d.in_view(main, 9.0, 27.0));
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

#[test]
fn holes_get_a_table_with_one_click() {
    let mut d = Desk::at_paper("paper-holes");
    let n = d.sheet().sizes.len();
    d.go("click Tables; wait 50; click Hole table; wait 200");
    let id = d.sheet().tables.first().unwrap_or_else(|| panic!("no table: {}", d.told())).id;
    assert_eq!(d.app().paper().unwrap().sel, Some(On::Table(id)));
    assert!(d.sheet().sizes.len() < n, "sizes that the table repeats go");
    assert!(d.says("Everything has its size"), "{:?}", d.app().paper().unwrap().lacks);
    assert_eq!(d.s.cut(), Vec::<String>::new());
    let all = d.app().paper().unwrap().solids.clone().unwrap();
    let rows = |d: &Desk| d.sheet().table_rows(&all, id);
    let long = rows(&d);
    assert!(long.len() > 3 && long[0] == ["Hole", "X", "Y", "Size"], "{long:?}");
    // equal ones in one row, and back
    d.go("click Equal ones together; wait 200");
    assert_eq!(rows(&d)[0], ["Hole", "Count", "Size"]);
    d.go("click Each by itself; wait 200");
    assert_eq!(rows(&d), long);
    // counted from a hole that is clicked
    let main = d.sheet().views[0].id;
    d.snap("holes");
    d.go("click Another place");
    assert!(crate::view::paper::hint(d.app()).contains("**Click** a hole"));
    let p = d.in_view(main, -27.0, 0.0);
    d.press(p).go("wait 200");
    assert_ne!(rows(&d), long, "{}", d.told());
    assert!(rows(&d).iter().any(|r| r[1] == "0" && r[2] == "0"), "{:?}", rows(&d));
    d.go("click Its corner; wait 200");
    assert_eq!(rows(&d), long);
    // pulled to another place it stays there, until the sheet may choose again
    let on = |d: &Desk| d.app().paper().unwrap().drawn.as_ref().unwrap().page.tables[0].on;
    let was = on(&d);
    let p = d.app().paper_seen(was.mid());
    d.go(&format!("drag {} {} 0 30; wait 200", p.x, p.y));
    assert!(on(&d).min.y > was.min.y + 4.0 && d.sheet().table(id).unwrap().held, "{:?} {was:?}", on(&d));
    d.go("click Place it by itself; wait 200");
    assert!(!d.sheet().table(id).unwrap().held);
    // deleted, its holes are missed again, and one step back brings it back
    d.go("key Del; wait 200");
    assert!(d.sheet().tables.is_empty() && !d.says("Everything has its size"));
    d.go("key Ctrl Z; wait 200");
    assert_eq!(rows(&d), long);
    // it is in the list on the left
    d.go("click Holes; wait 50");
    assert_eq!(d.app().paper().unwrap().sel, Some(On::Table(id)));
    // a second one for the same view is not made
    let main = d.sheet().views.len();
    d.go("click Tables#1; wait 50; click Hole table; wait 200");
    assert_eq!(d.sheet().views.len(), main);
}

/// Nobody types without a rest. The part shows the number before Enter, and the drawing follows a little later.
#[test]
fn a_size_is_typed_slowly() {
    let mut d = Desk::at_paper("paper-slowly");
    let id = d.reads("150").id;
    let open = |d: &mut Desk, text: &str| { d.s.f.app.paper_select(Some(On::Size(id))); let n = d.app().size_drive(id).unwrap(); let k = crate::num::place("paper", &n); d.s.f.app.type_into(n, k, None); d.go(&format!("wait 50; type {text}; wait 1500")); };
    open(&mut d, "160");
    assert!(d.s.f.ui.typing() && d.app().typing.is_some());
    assert_eq!(d.reads("160").id, id);
    d.go("key Enter; wait 300");
    assert!(!d.s.f.ui.typing() && d.app().typing.is_none());
    // a click elsewhere does not take it back
    d.go("click history; wait 600");
    assert_eq!(d.reads("160").id, id);
    d.go("key Esc; wait 50; key Ctrl Z; wait 900");
    assert_eq!(d.reads("150").id, id);
    // Escape does
    open(&mut d, "170");
    assert_eq!(d.reads("170").id, id);
    d.go("key Esc; wait 900");
    assert_eq!(d.reads("150").id, id);
}

#[test]
fn a_change_is_written_down_by_itself() {
    let mut d = Desk::at_paper("paper-changes");
    d.go("click history; wait 100");
    assert_eq!(d.app().paper().unwrap().sel, Some(On::Change));
    assert_eq!(d.s.cut(), Vec::<String>::new());
    d.go("click Write it down as A; wait 200");
    assert_eq!(d.sheet().changes.iter().map(|c| (&c.letter[..], &c.what[..])).collect::<Vec<_>>(), [("A", "First issue")], "{}", d.told());
    let made = &d.sheet().changes[0];
    assert_eq!((made.date.len(), d.sheet().tables.len()), (10, 1));
    assert!(d.says("Nothing on the sheet has changed since A."));
    // the part changes, and the page knows what is different
    let id = d.reads("150").id;
    d.go("key Esc; wait 50");
    // another word of the sheet may lie over the middle of it: where several places are equally good, each system of computers takes its own
    let (t, mut met) = (d.text_of("150"), vec![]);
    let p = [(0.0, 0.0), (0.0, 8.0), (-60.0, 8.0), (60.0, 8.0)].into_iter().map(|(x, y)| Pt { x: t.x + x, y: t.y + y }).find(|p| { let sel = d.press(*p).app().paper().unwrap().sel; met.push(sel); sel == Some(On::Size(id)) });
    let Some(p) = p else { panic!("the size cannot be picked: {met:?} at {t:?}") };
    if met.len() > 1 { use std::io::Write; let _ = writeln!(std::io::stderr(), "over the size 150 lies {met:?}"); }
    d.go(&format!("double {} {}; type 160; key Enter; wait 300", p.x, p.y));
    assert_eq!(d.reads("160").id, id);
    d.go("click history; wait 100");
    // what differs is worked out beside the window
    crate::walk_bring::until(&mut d, "the page knows what changed", |d| !d.app().paper().unwrap().changed.is_empty());
    assert!(d.says("160 was 150"), "{:?}", d.app().paper().unwrap().changed);
    d.snap("change");
    d.go("click Write it down as B; wait 200").snap("changed");
    assert!(d.sheet().changes[1].what.contains("160 was 150"), "{:?}", d.sheet().changes);
    // what was changed has its triangle, and the letter is in the title block
    assert_eq!(d.reads("160").changed.as_deref(), Some("B"));
    // own words can be written, also later
    let id = d.sheet().tables[0].id;
    d.s.f.app.paper_select(Some(On::Table(id)));
    d.go("wait 50");
    assert_eq!(d.s.cut(), Vec::<String>::new());
    d.s.f.app.change_words(0, |c| c.what = "For the first customer".into());
    d.go("wait 200");
    assert_eq!(d.sheet().changes[0].what, "For the first customer");
    // laid out anew the sheet still knows its changes, and a new sheet has them too
    d.go("click Done; wait 50").low("Start again");
    assert_eq!((d.sheet().changes.len(), d.sheet().tables.len()), (2, 1));
    d.s.f.app.paper_new();
    d.go("wait 200");
    assert_eq!((d.app().work().unwrap().sheets().len(), d.sheet().changes.len()), (2, 2));
    d.go("click history; wait 100; click Write it down as C; wait 200");
    assert_eq!(d.sheet().changes.len(), 2, "nothing has changed, so somebody has to say what this is about");
    if let Some(p) = &mut d.s.f.app.paper { p.words = "Page for the packaging".into(); }
    d.go("wait 50; click Write it down as C; wait 200");
    let l = d.app().work().unwrap().sheets().clone();
    assert!(l.iter().all(|s| s.changes.len() == 3 && s.changes == l[0].changes), "{:?}", l[1].changes);
    assert_eq!(l.iter().map(|s| s.tables.len()).sum::<usize>(), 1, "one list is enough for all sheets");
}

#[test]
fn tables_leave_as_files() {
    let mut d = Desk::at_paper("paper-table-files");
    d.go("click Tables; wait 50; click Hole table; wait 200");
    let at = std::env::temp_dir().join(format!("cad-table-{}", std::process::id()));
    let mut file = |end: &str| { let f = at.with_extension(end); d.go(&format!("paper {}; wait 100", f.display())); let b = std::fs::read(&f).unwrap(); std::fs::remove_file(&f).unwrap(); String::from_utf8_lossy(&b).into_owned() };
    let csv = file("csv");
    assert!(csv.trim_start_matches('\u{feff}').starts_with("Hole,X,Y,Size\r\nA1,") && !csv.contains('−'), "{csv}");
    let dxf = file("dxf");
    assert!(dxf.contains("Holes") && dxf.contains("A1"));
    // in the file of the part, with the version that knows tables
    let mut p = app_doc::file::Project::new("Kept");
    p.add(app_doc::file::What::Part(d.app().work().unwrap().part.clone()));
    let t = p.write();
    assert!(t.starts_with("(cad-project 53 "), "{}", t.lines().next().unwrap());
    assert_eq!(app_doc::file::Project::read(&t).unwrap(), p);
}

#[test]
fn sizes_are_told_in_inches() {
    let mut d = Desk::at_paper("paper-inches");
    d.low("Inches");
    assert_eq!(d.sheet().unit, Unit::Inch);
    // the part stays, its sizes read in inches with three decimals
    assert_eq!(crate::view::paper::meaning(d.sheet().general, Unit::Inch), "±0.01 in with 2 decimals, ±0.005 in with 3 decimals, ±0.0005 in with 4 decimals, and ±0.5° for angles. So most workshops in America read it; no standard says it.");
    assert_eq!(d.s.cut(), Vec::<String>::new());
    let id = d.reads("5.906").id;
    let p = d.text_of("5.906");
    d.press(p);
    assert!(d.says("On the sheet") && d.says("5.906") && d.says("±.005 in, as for all sizes on this sheet."), "{}", d.told());
    // a tolerance is typed in inches, down to what one needs there
    d.s.f.app.size_set(id, |q| q.tolerance = Tolerance::Both(0.127));
    d.go("wait 200");
    let up = |d: &Desk| if let Tolerance::Both(t) = d.sheet().get(id).unwrap().tolerance { t } else { panic!("no tolerance") };
    let i = d.app().paper_info("paper up").unwrap();
    assert!((i.value - 0.005).abs() < 1e-12 && crate::num::shown(&i).0 == "0.005");
    d.s.f.app.paper_number("paper up", 0.0005);
    d.s.f.app.settle();
    d.go("wait 200");
    assert!((up(&d) - 0.0127).abs() < 1e-12 && crate::num::shown(&d.app().paper_info("paper up").unwrap()).0 == "0.0005");
    // both units, and other decimals
    d.go("click Done; wait 50").low("Millimetres behind them");
    assert!(d.sheet().both);
    d.low(".12");
    assert_eq!(d.sheet().places, Some(2));
    d.reads("5.91 ±.0005");
    assert_eq!(d.s.cut(), Vec::<String>::new());
    d.snap("inches");
    // paper of America
    d.go("click B; wait 300");
    assert_eq!(d.sheet().paper, app_paper::Paper::B);
    // a new sheet and the next drawing begin the same way
    d.low("Start again");
    assert!(d.sheet().unit == Unit::Inch && d.sheet().both && d.sheet().paper.american());
    assert!(d.app().set.inches && d.app().set.both);
    d.low("Millimetres").low("Inches behind them").low("Auto");
    d.reads("150");
    assert!(!d.app().set.inches && !d.app().set.both);
}

#[test]
fn a_company_is_on_every_drawing() {
    let mut d = Desk::at_paper("paper-company");
    d.go("click Template; wait 100");
    assert_eq!(d.app().paper().unwrap().sel, Some(On::Template));
    assert_eq!(d.s.cut(), Vec::<String>::new());
    d.s.f.app.template_set(|t| t.company = "ACME Ltd.".into());
    d.go("wait 300; click Add a field; wait 300");
    let words = |d: &Desk| d.app().paper().unwrap().drawn.as_ref().unwrap().page.items.iter().filter_map(|i| if let app_paper::Draw::Text(t) = &i.draw { Some(t.text.clone()) } else { None }).collect::<Vec<_>>();
    assert!(words(&d).iter().any(|w| w == "ACME Ltd.") && words(&d).iter().any(|w| w == "Customer"), "{:?}", words(&d));
    // its sign from a picture
    let dir = d.app().homes.data.clone();
    let logo = dir.join("logo.svg");
    std::fs::write(&logo, "<svg width='40' height='20' viewBox='0 0 40 20'><path d='M0 0h40v20h-40z M10 5v10h10v-10z'/></svg>").unwrap();
    d.s.f.app.template_logo(logo);
    d.go("wait 500");
    assert!(d.sheet().template.as_ref().unwrap().logo.is_some(), "{}", d.told());
    assert_eq!(d.s.cut(), Vec::<String>::new());
    d.snap("template");
    // the field is filled in on this drawing, in the panel of the sheet
    d.go("click Done; wait 100");
    d.s.f.app.paper_select(Some(On::Cell(13)));
    d.go("wait 100; type Mill 7; key Enter; wait 300");
    assert!(words(&d).iter().any(|w| w == "Mill 7"), "{:?}", d.sheet().title.more);
    // the usual frame goes out, comes back changed, and is filled in
    let file = dir.join("frame.dxf");
    d.s.f.app.template_example(file.clone());
    let t = std::fs::read_to_string(&file).unwrap();
    assert!(t.contains("{title}") && t.contains("{Customer}"));
    std::fs::write(&file, t.replace("{Customer}", "For {Customer}")).unwrap();
    d.s.f.app.template_frame(file);
    d.go("wait 600");
    assert!(d.sheet().page().is_some(), "{}", d.told());
    assert!(words(&d).iter().any(|w| w == "For Mill 7"), "{:?}", words(&d));
    assert!(d.app().paper().unwrap().drawn.as_ref().unwrap().page.items.iter().any(|i| i.of == Tag::Frame && matches!(i.draw, app_paper::Draw::Fill { .. })), "the logo is gone");
    assert!(d.says("Everything has its size"));
    d.snap("frame");
    // the next drawing begins with it
    assert!(!d.app().template_kept());
    d.go("click Template; wait 100").low("Use it for new drawings");
    assert!(d.app().template_kept() && d.app().templates() == ["ACME Ltd"], "{:?}", d.app().templates());
    d.go("click Back to the part; wait 50; sample; wait 200; click Drawing; wait 300");
    assert!(d.sheet().template.as_ref().is_some_and(|t| t.company == "ACME Ltd." && t.pages.len() == 1));
    assert!(d.sheet().title.more.is_empty(), "what was written on the other one stays there");
    // and without it the usual frame is back
    d.s.f.app.template_take(None);
    d.go("wait 300");
    assert!(d.sheet().template.is_none() && !words(&d).iter().any(|w| w == "ACME Ltd."));
}

/// A bent part has its flat pattern on a sheet of its own from the beginning, with every bend in a table.
#[test]
fn a_bent_part_shows_what_it_is_cut_from() {
    use app_paper::{Lay, Lists};
    let mut d = Desk::empty("paper-tray");
    d.a_tray();
    d.s.f.app.open_paper();
    d.go("wait 1500");
    let l = d.app().work().unwrap().sheets().clone();
    assert_eq!(l.len(), 2, "{}", d.told());
    assert!(d.says("Sheet 2, flat pattern") && l[0].views.iter().all(|v| !v.flat));
    d.go("click Sheet 2, flat pattern; wait 500");
    let s = d.sheet();
    let v = s.views[0].id;
    assert_eq!((s.views.len(), s.lay(v)), (1, Lay::Flat));
    let all = d.app().paper().unwrap().solids.clone().unwrap();
    let id = s.tables[0].id;
    let rows = s.table_rows(&all, id);
    assert_eq!((rows.len(), rows.iter().filter(|r| r[2] == "Up" && r[3] == "90°" && r[4] == "2").count()), (5, 4), "{rows:?}");
    // as large as the page with the flat pattern says
    let less = 2.0 * 4.0 - (2.0 + 0.44 * 2.0) * std::f64::consts::PI / 2.0;
    let mut got: Vec<f64> = d.app().paper().unwrap().drawn.as_ref().unwrap().page.sizes.iter().map(|q| q.value).collect();
    got.sort_by(f64::total_cmp);
    for (g, w) in got.iter().zip([60.0, 100.0]) { assert!((g - (w + 2.0 * (20.0 - less))).abs() < 1e-3, "{got:?}"); }
    assert!(d.says("Everything has its size"), "{:?}", d.app().paper().unwrap().lacks);
    assert_eq!(d.s.cut(), Vec::<String>::new());
    // the table is taken away and comes back from the menu, and the whole view too
    d.s.f.app.paper_select(Some(On::Table(id)));
    d.go("wait 100");
    assert!(d.says("Up is towards who looks at the flat sheet, Down away from it. X and Y tell where a bend lies from the lower left corner. How much a bend takes follows from the K factor under Flat pattern of the part."));
    d.snap("bends");
    d.go("click Tables#1; wait 100").snap("tables-menu");
    d.go("key Esc");
    d.s.f.app.paper_select(Some(On::Table(id)));
    d.go("key Del; wait 300; click table; wait 100; click Bend table; wait 500");
    assert!(d.sheet().tables.iter().any(|t| t.what == Lists::Bends { view: v }), "{}", d.told());
    d.s.f.app.paper_select(Some(On::View(v)));
    d.go("wait 100; key Del; wait 300");
    assert!(d.sheet().views.is_empty() && d.sheet().tables.is_empty());
    d.go("click plus#1; wait 100; click Flat pattern; wait 1000");
    assert!(d.sheet().views.iter().any(|v| v.flat) && d.sheet().tables.len() == 1, "{}", d.told());
    // a side that gets higher makes the sheet larger, by itself
    let was = d.app().paper().unwrap().drawn.as_ref().unwrap().page.sizes.iter().map(|q| q.value).fold(0.0, f64::max);
    let step = d.app().work().unwrap().part.steps[1].id;
    d.s.f.app.edit(|p| p.set_value(&app_doc::At::Step(step, app_doc::steps::Key::new("h")), 30.0).map_err(Into::into)).unwrap();
    d.go("wait 1500");
    let now = d.app().paper().unwrap().drawn.as_ref().unwrap().page.sizes.iter().map(|q| q.value).fold(0.0, f64::max);
    assert!((now - was - 20.0).abs() < 1e-3, "{was} {now}: {}", d.told());
}

#[test]
fn a_word_typed_before_a_click_on_the_paper_is_one_step_back() {
    let mut d = Desk::at_paper("paper-words");
    let old = d.sheet().title.by.clone();
    d.s.f.app.paper_select(Some(On::Cell(Cell::ALL.iter().position(|c| *c == Cell::By).unwrap() as u8)));
    // the sheet with the word on it comes while the button is down
    d.go("wait 100; key Ctrl A; type Ann; click 330 880; wait 400");
    assert_eq!(d.sheet().title.by, "Ann");
    assert!(!d.app().work().unwrap().past.is_open(), "the word is not a step of its own");
    d.go("key Ctrl Z; wait 400");
    assert_eq!(d.sheet().title.by, old);
}

/// A block with a slanted face and two holes in it, a disc with a hole in the middle and others around it, and a shaft too long for its paper.
pub const SLANTED: &str = "code b=poly([0,0],[80,0],[80,15],[45,45],[0,45]).rotate(X,90).extrude(40); wait 300; tool hole; wait 200; click @62.5,-10,30; wait 300; click @62.5,-30,30; wait 300; key Enter";
pub const DISC: &str = "code b=cylinder(40,10); code b-=cylinder(8,30,center=True); code b-=cylinder(4,30,center=True).at(x=28).around(3)";
pub const SHAFT: &str = "code b=cylinder(8,400); code b+=cylinder(14,340)";

impl Desk {
    fn drawing_of(name: &str, code: &str) -> Self {
        let mut d = Self::empty(name);
        d.draw_it(code);
        d
    }
    /// Makes this in an empty part, and its drawing.
    #[track_caller]
    pub fn draw_it(&mut self, code: &str) -> &mut Self {
        self.go(&format!("{code}; wait 300; key Esc; key Esc; wait 300"));
        self.s.f.app.open_paper();
        self.go("wait 1500");
        assert!(self.app().paper().unwrap().drawn.is_some(), "{}", self.told());
        self
    }
}


/// A view straight onto a slanted face comes by itself, by a click on its line, and by "Add" where it is missing.
#[test]
fn straight_onto_a_slanted_face_by_clicks() {
    let mut d = Desk::drawing_of("paper-slanted", SLANTED);
    let pointed = |d: &Desk| d.sheet().views.iter().find(|v| matches!(v.what, What::Beside { onto: Some(_), .. })).cloned();
    let own = pointed(&d).expect("it comes by itself");
    assert!(own.only && d.says("Everything has its size") && d.says("View A"), "{:?}", d.app().paper().unwrap().lacks);
    assert!(!d.sheet().sizes.iter().any(|q| matches!(q.what, Measure::Chamfer { .. })));
    assert_eq!(d.s.cut(), Vec::<String>::new());
    d.snap("slanted");
    // without it something is missing, and one click brings it back with its sizes
    d.go("click View A; wait 100; key Del; wait 600");
    assert!(pointed(&d).is_none() && !d.says("Everything has its size"));
    d.go("click Add; wait 800");
    assert!(pointed(&d).is_some() && d.says("Everything has its size"), "{:?}", d.app().paper().unwrap().lacks);
    // by hand: the tool, then the line of the face. All of the part shows there until somebody wants only the face
    d.go("key Del; wait 600; click View; wait 100; click Auxiliary view; wait 100");
    let front = d.sheet().views[0].id;
    let on = d.in_view(front, 52.0, 39.0);
    d.press(on).go("wait 600");
    let v = pointed(&d).expect("the click made it");
    assert!(!v.only && d.says("Only the face"), "{}", d.told());
    d.go("click Only the face; wait 500");
    assert!(pointed(&d).unwrap().only);
    d.go("click Turned upright; wait 500");
    assert_ne!(pointed(&d).unwrap(), v);
    d.snap("slanted-by-hand");
    assert_eq!(d.s.cut(), Vec::<String>::new());
    // a line that leans nowhere is refused in words
    d.go("key Esc; click View; wait 100; click Auxiliary view");
    let (on, n) = (d.in_view(front, 0.0, 30.0), d.sheet().views.len());
    d.press(on).go("wait 300");
    assert!(d.told().contains("slanted face") && d.app().paper().is_some() && d.sheet().views.len() == n, "{}", d.told());
}

/// A section from hole to hole: three clicks and Enter, with every place taken back by Escape.
#[test]
fn a_section_along_several_planes_by_clicks() {
    let mut d = Desk::drawing_of("paper-aligned", DISC);
    let cut = |d: &Desk| d.sheet().views.iter().find(|v| matches!(v.what, What::Section { .. })).cloned();
    assert!(cut(&d).is_some(), "it comes by itself");
    d.go("click Section A-A; key Del; wait 600; click View; wait 100; click Aligned section; wait 100");
    let v = d.sheet().views[0].id;
    let c = (120f64.to_radians().cos() * 28.0, 120f64.to_radians().sin() * 28.0);
    for (i, (x, y)) in [c, (0.0, 0.0), (20.0, 20.0)].into_iter().enumerate() { let p = d.in_view(v, x + 0.3, y - 0.3); d.press(p); assert_eq!(d.app().paper().unwrap().trail.len(), i + 1, "{}", d.told()); }
    d.go("key Esc; wait 50");
    assert_eq!(d.app().paper().unwrap().trail.len(), 2);
    let p = d.in_view(v, 28.0, 0.0);
    d.press(p).snap("aligned-line");
    d.go("key Enter; wait 800");
    let s = cut(&d).unwrap_or_else(|| panic!("{}", d.told()));
    d.snap("aligned");
    // laid flat: both ways out, and all of them as long as they are
    let page = &d.app().paper().unwrap().drawn.as_ref().unwrap().page;
    let on = page.views.iter().find(|q| q.view == s.id).unwrap();
    assert!((on.on.w().max(on.on.h()) / on.scale() - 80.0).abs() < 1e-3, "{:?}", on.on);
    assert_eq!(d.s.cut(), Vec::<String>::new());
}

/// Only a piece of a view: by corners, by a line with the button held, and back.
#[test]
fn a_view_is_cropped_by_clicks() {
    let mut d = Desk::drawing_of("paper-crop", DISC);
    let v = d.sheet().views.iter().find(|v| !matches!(v.what, What::Section { .. })).unwrap().id;
    let crop = |d: &Desk| d.sheet().view(v).unwrap().crop.clone();
    d.go("click View; wait 100; click Crop view; wait 50");
    for (x, y) in [(-12.0, 14.0), (44.0, 14.0), (44.0, -14.0), (-12.0, -18.0)] { let p = d.in_view(v, x, y); d.press(p); }
    d.snap("crop-line");
    d.go("key Enter; wait 800");
    assert!(crop(&d).is_some_and(|c| !c.wavy), "{}", d.told());
    d.go("click By hand; wait 500");
    assert!(crop(&d).unwrap().wavy);
    d.snap("crop");
    assert_eq!(d.s.cut(), Vec::<String>::new());
    d.go("click Show all of it; wait 500");
    assert!(crop(&d).is_none());
    // a line that leads nowhere is no mistake that stops anything
    d.go("click Crop it; wait 50");
    let (a, k) = (d.in_view(v, -10.0, 0.0), d.in_view(v, 10.0, 0.0));
    d.go(&format!("pull {} {} {} {}; up; wait 500", a.x, a.y, k.x - a.x, k.y - a.y));
    assert!(crop(&d).is_none() && !d.told().is_empty());
}

/// A long shaft is shortened by itself. Shown whole it gets a scale at which it fits, and the old one again.
#[test]
fn a_long_part_is_shortened_by_a_switch() {
    let mut d = Desk::drawing_of("paper-long", SHAFT);
    let (v, was) = (d.sheet().views[0].id, d.sheet().scale);
    assert_eq!(d.sheet().view(v).unwrap().breaks.len(), 1);
    d.s.f.app.paper_select(Some(On::View(v)));
    d.go("wait 100").snap("long");
    d.go("click Shortened; wait 800");
    assert!(d.sheet().view(v).unwrap().breaks.is_empty() && d.sheet().scale < was && d.told().contains("scale"), "{}", d.told());
    d.snap("long-whole");
    d.go("click Shortened; wait 800");
    assert!(d.sheet().view(v).unwrap().breaks.len() == 1 && d.sheet().scale == was);
    // how much is left out is a number to write
    assert_eq!(d.s.cut(), Vec::<String>::new());
    d.go("key Ctrl Z; wait 500; key Ctrl Z; wait 500");
    assert!(d.sheet().view(v).unwrap().breaks.len() == 1 && d.sheet().scale == was);
    d.go("key Esc; click View; wait 100; click Broken view; wait 800");
    assert!(d.sheet().views.iter().all(|v| v.breaks.is_empty()), "{}", d.told());
}

/// The rules of a company: begun with a drawing, broken, mended with one click, kept for new drawings, and carried in a file.
#[test]
fn rules_of_a_company_by_clicks() {
    let mut d = Desk::drawing_of("paper-rules", DISC);
    d.low("Company rules").go("wait 200");
    d.snap("rules-none");
    assert_eq!(d.s.cut(), Vec::<String>::new());
    d.go("click Begin with this drawing; wait 800");
    let empty = |d: &Desk| d.says("The field “Drawing number” is empty");
    assert!(empty(&d) && d.says("The field “Drawn by” is empty"), "{:?}", d.app().paper().unwrap().breaches);
    d.snap("rules");
    assert_eq!(d.s.cut(), Vec::<String>::new());
    d.go("move 1470 500; wheel 9000; wait 200").snap("rules-end");
    d.go("move 1470 500; wheel -9000; wait 200");
    // another paper, the nearest one and not the largest
    d.go("click A3; wait 800");
    assert!(d.says("The paper is A3"), "{}", d.told());
    d.go("click Mend; wait 1000");
    assert!(d.sheet().paper == app_paper::Paper::A2 && !d.says("The paper is A3"), "{:?}", d.sheet().paper);
    // several at once
    d.go("click A2; wait 800; click Third angle; wait 800; click Mend all of them; wait 1200");
    assert!(d.sheet().third && d.sheet().paper != app_paper::Paper::A2 && empty(&d) && d.told().contains("2 left"), "{}", d.told());
    // what is missing is filled in
    for (c, t) in [(Cell::Number, "AB-0001"), (Cell::By, "Ann")] {
        d.s.f.app.paper_select(Some(On::Cell(Cell::ALL.iter().position(|x| *x == c).unwrap() as u8)));
        d.go(&format!("wait 100; key Ctrl A; type {t}; key Enter; wait 800"));
    }
    assert!(d.says("It keeps the rules of the company"), "{:?}", d.app().paper().unwrap().breaches);
    // kept for new drawings
    d.s.f.app.paper_select(Some(On::Rules));
    d.s.f.app.rules_set(|r| r.name = "ACME".into());
    d.go("wait 300; click Use them for new drawings; wait 300");
    assert!(d.app().rules_kept() && d.app().rules_all() == ["ACME"], "{:?}", d.app().rules_all());
    // as a file and back
    let file = d.app().homes.data.join("acme.rules");
    d.s.f.app.rules_write(file.clone());
    d.go("wait 300");
    let rules = d.sheet().rules.clone().unwrap();
    d.s.f.app.rules_take(None);
    d.go("wait 800");
    assert!(d.sheet().rules.is_none() && !d.says("It keeps the rules of the company"));
    d.s.f.app.rules_open(file.clone());
    d.go("wait 800");
    assert_eq!(d.sheet().rules, Some(rules.clone()));
    std::fs::write(&file, "falkonda rules 1\nnonsense 7\n").unwrap();
    d.s.f.app.rules_open(file);
    d.go("wait 300");
    assert!(d.told().contains("cannot be used") && d.sheet().rules == Some(rules.clone()), "{}", d.told());
    // the next drawing begins with them, and breaks only what nobody can know
    d.s.f.app.close_paper();
    d.s.f.app.new_part();
    d.go("code c=cylinder(20,10); key Esc; key Esc; wait 300");
    d.s.f.app.open_paper();
    d.go("wait 1500");
    assert_eq!(d.sheet().rules.as_ref().unwrap().name, "ACME");
    assert!(d.sheet().third && empty(&d) && d.app().paper().unwrap().breaches.as_ref().unwrap().iter().all(|b| b.fix.is_none()), "{:?}", d.app().paper().unwrap().breaches);
}

/// Real parts, a folded sheet, a frame and products: every tool at any place of any view either does its work or says why not, soon, and
/// what comes out can be written and read.
#[test]
fn the_new_views_on_hard_parts() {
    use app_paper::{Draw, Ref};
    use kern_math::Vec2;
    let step = |name: &str| format!("{}/../app-exchange/tests/data/sldprt/{name}.STEP", env!("CARGO_MANIFEST_DIR"));
    let (a, b) = (step("cut_two_dir_unequal"), step("sketch_concentric_ring"));
    let setups: Vec<(&str, Box<dyn Fn(&mut Desk)>)> = vec![
        ("sample", Box::new(|d| { d.go("home; sample; wait 1000"); })),
        ("tray", Box::new(|d| { d.go("home; click New project; key Enter").a_tray(); })),
        ("frame", Box::new(|d| { d.a_table().go("key Enter; wait 1500"); })),
        ("barrier", Box::new(|d| d.bring_barrier(true))),
        ("slanted", Box::new(|d| { d.go("home; click New project; key Enter").go(SLANTED); })),
        ("step a", Box::new(move |d| { d.go(&format!("opens {a}; wait 500")); })),
        ("step b", Box::new(move |d| { d.go(&format!("opens {b}; wait 500")); })),
    ];
    let mut seed = 7u64;
    let mut rnd = move || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed >> 11) as f64 / (1u64 << 53) as f64 };
    let mut done = [0; 4];
    for (name, setup) in setups {
        let mut d = Desk::new(&format!("paper-hard-{}", name.replace(' ', "-")));
        setup(&mut d);
        d.go("key Esc; key Esc; wait 300");
        d.s.f.app.open_paper();
        d.go("wait 2500").snap(&format!("hard-{}", name.replace(' ', "-")));
        let p = d.app().paper().unwrap_or_else(|| panic!("{name}: {}", d.told()));
        let all = p.solids.clone().unwrap();
        for first in d.app().work().unwrap().sheets().iter().filter(|s| !s.views.is_empty()) {
            let page = first.draw(&all);
            assert!(page.sizes.iter().filter(|q| q.tight).count() <= page.sizes.len() / 10, "{name}: hard to read");
            let mut worst = (0.0, 0);
            for n in 0..40 {
                let mut s = (**first).clone();
                let v = &page.views[(rnd() * page.views.len() as f64) as usize];
                let at = |r: [f64; 2]| v.on.min + Vec2::new(r[0] * v.on.w(), r[1] * v.on.h());
                let began = std::time::Instant::now();
                let what = n % 4;
                let ok = match what {
                    0 => {
                        let lines: Vec<(Tag, Vec2)> = page.items.iter().filter_map(|i| if let (Tag::Line { view, .. }, Draw::Line { trace, .. }) = (&i.of, &i.draw) { (*view == v.view).then(|| (i.of, trace.at(0.5))) } else { None }).collect();
                        if lines.is_empty() { continue; }
                        let (tag, q) = lines[(rnd() * lines.len() as f64) as usize];
                        let Tag::Line { of, .. } = tag else { continue };
                        let (look, q) = v.there(q);
                        s.solids_of(&all, v.view).line_ref(&look, of, q, 1.0).is_some_and(|r| s.straight_on(&all, v.view, &r).is_ok())
                    }
                    1 => { let way: Vec<Ref> = (0..3).filter_map(|_| s.spot_near(&all, v.view, v.there(at([rnd(), rnd()])).1, 2.0)).collect(); s.cut_along(&all, v.view, &way).is_ok() }
                    2 => { let m = at([rnd(), rnd()]); let r = 5.0 + 0.5 * rnd() * v.on.w(); let l: Vec<Vec2> = (0..24).map(|i| m + Vec2::new((i as f64 * 0.2618).cos(), (i as f64 * 0.2618).sin()) * r).collect(); s.crop(&all, v.view, &l, n % 8 == 2).is_ok() }
                    _ => s.shorten(&all, v.view).is_ok(),
                };
                if ok { done[what] += 1; } else { assert_eq!(s, **first, "{name} {what}: a refusal changes nothing"); }
                let now = s.draw(&all);
                let took = began.elapsed().as_secs_f64();
                if took > worst.0 { worst = (took, what); }
                for t in [now.svg(), now.dxf()] { assert!(!t.contains("NaN") && !t.contains("inf"), "{name} {n}"); }
                assert!(!now.pdf().is_empty());
                assert_eq!(Sheet::from_text(&s.to_text()).unwrap(), s, "{name} {n}");
            }
            eprintln!("{name}: {} lines, slowest {:.0} ms with {}", page.items.len(), worst.0 * 1e3, ["straight on", "along", "crop", "shorten"][worst.1]);
        }
    }
    eprintln!("{done:?}");
    assert!(done.iter().all(|n| *n > 3), "{done:?}");
}
