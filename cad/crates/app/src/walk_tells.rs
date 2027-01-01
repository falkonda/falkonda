//! Telling us about a problem. The form itself opens in the browser, which no test does.
use crate::app::{Sheet, Want};
use crate::walk::Desk;

#[test]
fn the_page_is_found_everywhere() {
    let mut d = Desk::new("tells-found");
    d.go("key Ctrl ,; click About; click Report a problem");
    assert!(matches!(d.app().sheet, Some(Sheet::Tells)));
    for w in ["report", "bug", "feedback"] {
        d.go(&format!("key Esc; key Esc; click Find or do anything; type {w}"));
        assert!(d.says("Report a problem"), "{w}");
        d.go("key Enter");
        assert!(matches!(d.app().sheet, Some(Sheet::Tells)), "{w}");
    }
}

#[test]
fn what_is_shown_goes_along_and_nothing_else() {
    let mut d = Desk::new("tells-shown");
    d.s.f.app.open_tells(None);
    d.go("wait 50; type The hole is too large. It was 5 mm");
    assert!(d.says("This goes along") && d.says("Version") && d.says("Computer") && !d.says("Report"));
    let link = d.app().letter().link();
    assert!(link.contains("title=The%20hole%20is%20too%20large.&what=The%20hole") && link.contains("&version=Falkonda%20CAD%20") && !link.contains("&log="), "{link}");
    d.go("click An idea");
    let link = d.app().letter().link();
    assert!(!d.says("This goes along") && link.contains("2-idea.yml") && !link.contains("version"), "{link}");
    // what was typed is still there after a look at something else
    d.go("key Esc; key Esc");
    assert!(d.app().sheet.is_none());
    d.s.f.app.open_tells(None);
    d.go("wait 50");
    assert!(d.app().letter().says.starts_with("The hole"));
    d.go("click Go on in the browser");
    assert!(d.app().sheet.is_none() && d.app().letter().says.is_empty());
}

#[test]
fn a_report_goes_only_with_a_yes_and_without_private_things() {
    let mut d = Desk::new("tells-report");
    let p = d.home.join("fault.txt");
    std::fs::create_dir_all(&d.home).unwrap();
    std::fs::write(&p, "Falkonda 1 on linux x86_64\nin the window\n\npanicked at crates/app/src/a.rs:3:1:\ncannot read /home/mara/Secret Motor/a.cad\n\n   0: std::rt::run\n   1: app::view::show\n").unwrap();
    d.s.f.app.stumbled(Some(p));
    d.go("wait 50; click Report it");
    assert!(d.says("app::view::show") && d.says("cannot read (left out: a name of a file or folder)"));
    let link = d.app().letter().link();
    assert!(link.contains("title=Fault%20at%20app%2Fsrc%2Fa.rs%3A3") && link.contains("app%3A%3Aview%3A%3Ashow"), "{link}");
    assert!(!["mara", "Secret", "std%3A"].iter().any(|w| link.contains(w)), "{link}");
    d.go("click The report about what went wrong");
    assert!(!d.app().letter().link().contains("&log=") && !d.says("app::view::show"));
}

#[test]
fn a_picture_is_only_made_when_asked_for() {
    let mut d = Desk::new("tells-picture");
    d.s.f.app.open_tells(None);
    d.s.f.app.send_tells();
    assert!(d.app().wants.is_empty());
    d.s.f.app.open_tells(None);
    d.go("wait 50; click A picture of this window");
    assert!(d.says("Your work is on it, and everybody can see it. The picture stays on this computer until you drag it into the form yourself."));
    d.s.f.app.send_tells();
    assert!(matches!(&d.app().wants[..], [Want::Snap(_)]) && d.app().sheet.is_none());
}

/// `SHOTS=folder cargo test -p app --lib walk_tells::pictures -- --ignored`
#[test]
#[ignore = "only makes pictures"]
fn pictures() {
    let to = std::env::var("SHOTS").unwrap();
    let mut d = Desk::new("tells-pictures");
    let p = d.home.join("fault.txt");
    std::fs::create_dir_all(&d.home).unwrap();
    let calls: String = (0..14).map(|i| format!("  {i:2}: app::view::stage::part_{i}\n")).collect();
    std::fs::write(&p, format!("Falkonda 1 on linux x86_64\nin the window\n\npanicked at crates/app/src/view/stage.rs:31:12:\nindex out of bounds: the len is 3 but the index is 7\n\n{calls}")).unwrap();
    d.s.f.app.open_tells(None);
    d.go(&format!("wait 50; shot {to}/1-empty.png; type The hole is too large; click A picture of this window; shot {to}/2-picture.png; click An idea; shot {to}/3-idea.png; key Esc; key Esc"));
    d.s.f.app.stumbled(Some(p));
    d.go(&format!("wait 50; shot {to}/4-fault.png; click Report it; shot {to}/5-report.png"));
}
