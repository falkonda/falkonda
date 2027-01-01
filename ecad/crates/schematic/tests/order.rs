//! The order of the sheets.

use ecad_schematic::Design;

#[test]
fn sheets_get_their_numbers_in_any_order() {
    let folder = std::env::temp_dir().join(format!("ecad-order-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let sheet = |id: &str, x: i32, instances: &str| {
        format!(
            r#"(sheet (at {x} 0) (size 10 10) (uuid "{id}") (property "Sheetname" "{id}" (at 0 0 0))
            (property "Sheetfile" "{id}.kicad_sch" (at 0 0 0)) {instances})"#
        )
    };
    let numbered = |page: i32| format!(r#"(instances (project "main" (path "/a" (page "{page}"))))"#);
    let head = r#"(kicad_sch (version 20250114) (paper "A4")"#;
    let main = format!(
        r#"{head} (uuid "a") {} {} {} (sheet_instances (path "/" (page "1"))))"#,
        sheet("right", 150, &numbered(2)),
        sheet("left", 0, &numbered(3)),
        sheet("middle", 80, "")
    );
    std::fs::write(folder.join("main.kicad_sch"), main).unwrap();
    for id in ["left", "middle", "right"] {
        let inside = if id == "left" { sheet("deep", 0, "") } else { String::new() };
        std::fs::write(folder.join(format!("{id}.kicad_sch")), format!(r#"{head} (uuid "{id}-page") {inside})"#)).unwrap();
    }
    std::fs::write(folder.join("deep.kicad_sch"), format!(r#"{head} (uuid "deep-page"))"#)).unwrap();
    let mut d = Design::load(&folder.join("main.kicad_sch")).unwrap();
    let names = |d: &Design| d.sheets.iter().map(|s| format!("{}{}", s.number, s.own_name)).collect::<Vec<_>>().join(" ");
    let before = names(&d);
    assert!(before.starts_with("1Root 2right 3left"), "{before}");
    let order = d.sheets_by_depth();
    d.edit_all("Order", |all| all.order_sheets(&order)).unwrap();
    assert_eq!(names(&d), "1Root 2left 3deep 4middle 5right");
    // The last page becomes the second one.
    let order = d.sheets_with(4, 2);
    d.edit_all("Order", |all| all.order_sheets(&order)).unwrap();
    assert_eq!(names(&d), "1Root 2right 3left 4deep 5middle");
    // It is all in the files.
    for (path, page) in &d.pages {
        std::fs::write(path, page.doc.write(Default::default())).unwrap();
    }
    assert_eq!(names(&Design::load(&folder.join("main.kicad_sch")).unwrap()), "1Root 2right 3left 4deep 5middle");
    d.undo();
    d.undo();
    assert_eq!(names(&d), before);
    std::fs::remove_dir_all(folder).unwrap();
}
