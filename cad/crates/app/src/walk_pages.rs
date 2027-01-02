//! Opens every page, panel and tool card once, in a large and in a small window, and looks for words that cannot be read whole.
use crate::app::Sheet;
use crate::walk::Desk;

/// Goes somewhere and keeps what cannot be read there.
struct Look { d: Desk, bad: Vec<String>, size: &'static str, own: bool }
impl Look {
    fn new(name: &str, size: &'static str) -> Self { let mut d = Desk::new(&format!("{name}-{size}")); d.go(&format!("size {size}")); Self { d, bad: vec![], size, own: true } }
    fn at(&mut self, place: &str, script: &str) -> &mut Self {
        self.d.go(script);
        for w in self.d.s.cut() { self.bad.push(format!("{} {place}: {w}", self.size)); }
        // a sign that the letters of the program do not have looks different on every computer
        if self.own && !self.d.s.f.ui.studio.fonts.own() { self.own = false; self.bad.push(format!("{} {place}: a sign here is not in the letters of the program", self.size)); }
        self
    }
}
/// Walks the same way in windows of several sizes and names everything that was cut off.
fn in_every_size(name: &str, walk: impl Fn(&mut Look)) {
    let mut bad = vec![];
    for s in ["1600x940", "1280x720", "960x540"] { let mut l = Look::new(name, s); walk(&mut l); bad.append(&mut l.bad); }
    let mut seen = std::collections::HashSet::new();
    bad.retain(|b| seen.insert(b.clone()));
    assert!(bad.is_empty(), "{} words are cut off:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn pages_around_a_project() {
    in_every_size("around", |l| {
        l.at("welcome", "first");
        l.at("begun", "key Enter").at("empty home", "home");
        l.at("deleted", "click Deleted").at("back", "click This computer");
        l.at("new project", "click New project").at("empty part", "key Enter");
        l.at("home with a project", "home").at("menu of a project", "click more").at("search", "key Esc; key Ctrl K").at("found", "type rou").at("nothing found", "type qqqq");
    });
}

/// Everything can be made larger, but never so large that a page has no room for it.
#[test]
fn large_letters_fit_the_window() {
    in_every_size("large", |l| {
        l.at("look", "home; key Ctrl ,").at("200 %", "click 200 %");
        let (s, room) = (l.d.app().size, l.d.app().room.max(1.0));
        assert!(s.x >= 959.9 && s.y >= 539.9, "{}: {} x {}", l.size, s.x, s.y);
        let told = l.d.says(&format!("This window has room for {} %. A larger one shows 200 %.", (room * 100.0).floor()));
        assert_eq!(told, room < 1.995, "{}: room for {room}", l.size);
        l.at("mouse", "click Mouse and keys").at("speed", "click Speed").at("back to 100", "click Look; click 100 %");
        assert_eq!(l.d.says("This window has room for"), false);
        l.at("clear", "click More contrast");
        assert!(l.d.app().clear() && l.d.app().t.line2.0[3] > 0.4);
        l.at("not clear", "click More contrast");
        assert!(!l.d.app().clear());
    });
}

/// What the desktop asks of every program holds without a word, and shows where it could be chosen.
#[test]
fn the_desktop_is_heard() {
    let mut d = Desk::new("asks");
    d.go("size 1600x940; first");
    d.s.f.app.desktop_asks(crate::desktop::Asks { text: 1.25, ..Default::default() });
    d.go("wait 10");
    assert_eq!(d.app().set.scale, 1.3);
    // a click stays, also when something else changes later
    d.go("click 100 %");
    d.s.f.app.desktop_asks(crate::desktop::Asks { text: 1.25, dark: true, calm: true, clear: true });
    assert_eq!(d.app().set.scale, 1.0);
    d.go("key Enter; home; key Ctrl ,");
    assert!(d.says("This computer is set that way") && d.app().calm() && d.app().clear() && d.app().t.dark);
    d.go("click Less motion; click More contrast");
    assert!(!d.app().set.calm && !d.app().set.clear);
    d.s.f.app.desktop_asks(Default::default());
    d.go("wait 10");
    assert!(!d.says("This computer is set that way") && !d.app().calm());
}

/// An open sheet and an open list keep the keyboard, and the arrows walk through a list.
#[test]
fn the_keyboard_stays_in_an_open_page() {
    let mut d = Desk::new("trap");
    d.go("home; key Ctrl ,");
    let inside = |d: &Desk| { let f = d.s.f.ui.focused().expect("the keyboard is nowhere"); let (r, s) = (d.s.f.ui.rect(f).unwrap(), d.s.f.ui.rect(app_ui::el::key(("settings", "look"))).unwrap()); r.y >= s.y - 60.0 && r.bottom() <= s.bottom() + 2.0 && r.right() <= s.right() + 2.0 };
    for i in 0..40 { d.go("key Tab"); assert!(inside(&d), "after {} times Tab the keyboard is behind the page", i + 1); }
    d.go("key Esc");
    assert!(d.app().sheet.is_none());
    d.go("sample; click Upper link; wait 10");
    // the list below the name of the project
    if d.app().menu.is_none() { d.go("click 62 64; wait 10"); }
    let n = d.app().menu.as_ref().expect("no list").list.iter().filter(|e| !e.line && !e.off).count();
    let mut seen = std::collections::HashSet::new();
    for _ in 0..n { d.go("key Down"); seen.insert(d.s.f.ui.focused().unwrap()); }
    assert_eq!(seen.len(), n);
    d.go("key Esc");
    assert!(d.app().menu.is_none());
}

#[test]
fn pages_of_the_settings() {
    in_every_size("settings", |l| {
        l.at("sample", "sample");
        for p in ["look", "mouse", "speed", "files", "about"] { l.d.s.f.app.sheet = Some(Sheet::Settings(p)); l.d.s.f.app.dirty = true; l.at(p, ""); }
        l.at("shortcuts", "key Esc; key ?");
        for tab in ["Part", "Sketch"] { l.at(tab, &format!("click {tab}")); for k in "QWERTYUIOPASDFGHJKLZXCVBNM".chars() { l.at(&format!("{tab} {k}"), &format!("key {k}")); } }
        l.at("moving a key", "click Part; key E; click Use another key").at("moved", "key B").at("traded", "key B; click Use another key; key H");
        l.at("tools", "key Esc; key Esc; key Shift A").at("export", "key Esc; key Ctrl E");
        for w in ["An older slicer", "Another CAD program or a machine shop", "A picture", "Backup or Git", "3D printing"] { l.at(w, &format!("click {w}")); }
        l.at("quick", "key Esc; key S").at("versions", "key Esc; key Ctrl H");
    });
}

#[test]
fn panels_of_a_part() {
    in_every_size("panels", |l| {
        l.at("sample", "sample");
        let steps: Vec<String> = l.d.steps().iter().map(|s| s.to_string()).collect();
        for s in &steps { l.at(s, &format!("step {s}")); }
        let menu = |l: &mut Look, what: &str| { if l.d.says(what) { l.at(&format!("menu of {what}"), &format!("right {what}")).at("closed", "key Esc"); } };
        for w in ["Extrude", "Pockets", "reach", "Top plane", "Standard"] { menu(l, w); }
        for (n, x, y, z) in [("top face", 150.0, -17.0, 20.0), ("pocket floor", 75.0, -2.0, 4.0), ("side", 75.0, -24.0, 10.0)] {
            l.at("nothing", "key Esc; key Esc; key Esc");
            let p = l.d.on(x, y, z);
            l.at(n, &format!("click {} {}", p.x, p.y)).at("typing", "type 12.5").at("its menu", &format!("key Esc; right {} {}", p.x, p.y));
        }
        l.at("section", "key Esc; key Esc; key Esc; key X").at("other sizes", "key Esc; click Short").at("panels hidden", "key Tab").at("shown", "key Tab");
    });
}

#[test]
fn cards_of_the_tools() {
    in_every_size("cards", |l| {
        l.at("sample", "sample");
        for t in crate::table::TOOLS {
            l.d.tool(t.id);
            l.at(t.name.english(), "");
            l.at("closed", "key Esc; key Esc; key Esc");
            // the same with a face picked before
            let p = l.d.on(150.0, -17.0, 20.0);
            l.d.go(&format!("click {} {}", p.x, p.y)).tool(t.id);
            l.at(&format!("{} on a face", t.name.english()), "");
            if l.d.app().session().is_some() { l.d.s.f.app.leave_sketch(false); }
            l.at("closed", "key Esc; key Esc; key Esc");
            // some open an assembly of their own
            if l.d.app().asm().is_some() { l.at("sample", "sample"); }
        }
    });
}

#[test]
fn panels_of_a_sketch() {
    in_every_size("sketch", |l| {
        l.at("sample", "sample");
        let id = l.d.app().work().unwrap().part.steps[0].id;
        l.d.s.f.app.open_sketch(id);
        l.at("outline", "");
        for p in crate::sketch::DRAW { l.d.s.f.app.pencil(Some(p.id)); l.at(p.name.english(), "wait 300").at("away", "key Esc"); }
        l.at("quick", "key S").at("closed", "key Esc");
        l.d.s.f.app.leave_sketch(false);
        l.at("part", "");
        // an empty one, and one with loose things
        l.at("where", "key Shift S").at("empty sketch", "key 1").at("circle", "key C");
        let app = |l: &Look, x: f64, y: f64| l.d.app().flat().unwrap().px(app_doc::app_sketch::Point2::new(x, y));
        let p = app(l, 10.0, 10.0);
        l.at("typing", &format!("click {} {}; type 12", p.x, p.y)).at("loose", "key Enter; key Esc; key Esc");
        let (a, b, c) = (app(l, -20.0, -20.0), app(l, -40.0, -22.0), app(l, -40.0, -45.0));
        l.at("two lines", &format!("key L; click {} {}; click {} {}; click {} {}; key Esc; key Esc", a.x, a.y, b.x, b.y, c.x, c.y));
        let (m, n) = (app(l, -30.0, -21.0), app(l, -40.0, -34.0));
        l.at("a line", &format!("click {} {}", m.x, m.y)).at("both", &format!("click {} {} +shift", n.x, n.y));
        l.d.s.f.app.rule_menu();
        l.at("rules", "");
    });
}

/// The card of a case is the longest there is.
#[test]
fn the_card_of_a_case() {
    let dir = std::env::temp_dir().join(format!("cad-pages-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("sensor.kicad_pcb");
    std::fs::write(&p, crate::walk_case::SENSOR).unwrap();
    in_every_size("case", |l| {
        l.at("case", &format!("open {}; wait 100", p.display())).at("own room", "click USB-C J1");
        std::fs::write(&p, crate::walk_case::SENSOR.replace("(at 120 136.9)", "(at 126 136.9)")).unwrap();
        l.at("changed", "wait 2600").at("not now", "click Not now").at("closed", "key Enter").at("export", "key Ctrl E").at("lid", "key Esc; click Close the lid");
        std::fs::remove_file(&p).unwrap();
        l.at("lost", "wait 2600; step Case").at("lost card", "key Enter");
        std::fs::write(&p, crate::walk_case::SENSOR).unwrap();
    });
    let _ = std::fs::remove_dir_all(&dir);
}

/// File stands at the left of every bar, and holds what one looks for there. The name beside it is about the part alone.
#[test]
fn file_is_always_at_the_left() {
    let mut d = Desk::new("file-menu");
    d.go("sample; wait 10; click File; wait 10");
    assert!(["New part", "New assembly", "Save as", "Export", "Settings", "Guides", "All projects"].iter().all(|w| d.says(w)));
    d.go("click Settings; wait 10");
    assert!(d.app().sheet.is_some() && d.says("Mouse and keys"));
    d.go("key Esc; key Shift S; key 1; wait 10; click File; wait 10");
    assert!(d.app().menu.is_some(), "not in a sketch");
    d.go("key Esc; key Enter; wait 10; click File; click New assembly; wait 50; click File; wait 10");
    assert!(d.says("Import as a part"), "not in an assembly");
}

/// In a sketch without a line, tools that change lines are faint, do nothing, and say what is missing.
#[test]
fn an_empty_sketch_offers_what_can_be_done() {
    let mut d = Desk::sketch("empty-sketch");
    for k in ["T", "F", "O", "M", "D"] {
        d.go(&format!("key {k}"));
        assert!(d.app().session().unwrap().tool.is_none() && d.told().contains("Draw something first"), "{k}: {}", d.told());
    }
    d.go("key C").click(0.0, 0.0).go("type 20; key Enter; key Esc; key T");
    assert!(d.app().session().unwrap().tool.is_some(), "{}", d.told());
}
