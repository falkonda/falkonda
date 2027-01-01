//! One bus line carries a harness with other harnesses in it from sheet to sheet.

use ecad_schematic::{Design, Nets, members_shown};

/// A page whose bus has this label, and resistors on single lines of it.
fn page(uuid: &str, path: &str, label: &str, first: usize, lines: &[&str], more: &str) -> String {
    let drops: String = lines
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let (x, n) = (55.88 + 5.08 * i as f64, first + i);
            let to = x + 2.54;
            format!(
                r#"(bus_entry (at {x} 50.8) (size 2.54 2.54) (uuid "e{n}")) (wire (pts (xy {to} 53.34) (xy {to} 63.5)) (uuid "w{n}"))
                (label "{name}" (at {to} 58.42 90) (uuid "l{n}"))
                (symbol (lib_id "T:R") (at {to} 63.5 0) (unit 1) (uuid "r{n}") (property "Reference" "R{n}" (at 0 0 0))
                (instances (project "t" (path "{path}" (reference "R{n}") (unit 1)))))"#
            )
        })
        .collect();
    format!(
        r#"(kicad_sch (version 20250114) (generator "eeschema") (uuid "{uuid}") (paper "A4")
        (lib_symbols (symbol "T:R" (symbol "R_1_1" (pin passive line (at 0 0 0) (length 2.54) (name "1") (number "1")))))
        (bus (pts (xy 50.8 50.8) (xy 101.6 50.8)) (uuid "b")) {label} {drops} {more})"#
    )
}

#[test]
fn harnesses_go_from_sheet_to_sheet() {
    let dir = std::env::temp_dir().join(format!("ecad-harness-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let lines = ["SCL", "D3", "EN"];
    let sheet = r#"(bus (pts (xy 76.2 50.8) (xy 76.2 76.2)) (uuid "b2")) (sheet (at 101.6 40.64) (size 25.4 25.4) (uuid "s1") (property "Sheetname" "S" (at 0 0 0))
        (property "Sheetfile" "c.kicad_sch" (at 0 0 0)) (pin "{MOTOR}" input (at 101.6 50.8 180) (uuid "p1"))
        (instances (project "t" (path "/a" (page "2"))))) (sheet_instances (path "/" (page "1")))"#;
    let top = page("a", "/a", r#"(label "{MOTOR}" (at 50.8 50.8 0) (uuid "l"))"#, 1, &lines, sheet);
    let below = page("c", "/a/s1", r#"(hierarchical_label "{MOTOR}" (shape input) (at 50.8 50.8 180) (uuid "l"))"#, 11, &lines, "");
    std::fs::write(dir.join("t.kicad_sch"), top).unwrap();
    std::fs::write(dir.join("c.kicad_sch"), below).unwrap();
    std::fs::write(dir.join("t.kicad_pro"), r#"{"schematic": {"keep": 1}}"#).unwrap();

    let shared = |d: &Design| {
        let nets = Nets::new(d);
        let all = nets.all.iter().filter(|n| n.nodes.len() == 2);
        let parts = |n: &ecad_schematic::Net| {
            let mut all: Vec<String> = n.nodes.iter().map(|p| p.reference.clone()).collect();
            all.sort_by_key(|r| (r.len(), r.clone()));
            all.join(" ")
        };
        all.map(parts).collect::<Vec<_>>()
    };
    let mut d = Design::load(&dir.join("t.kicad_sch")).unwrap();
    assert!(shared(&d).is_empty(), "nobody knows what MOTOR is");

    let bus = d.read_harness("I2C", "SCL, SDA", &[]).unwrap();
    let motor = d.read_harness("MOTOR", "I2C D[7..0] EN", std::slice::from_ref(&bus)).unwrap();
    assert_eq!((motor.members[0].as_str(), members_shown(&motor).as_str()), ("{I2C}", "I2C D[7..0] EN"));
    let all = [bus.clone(), motor];
    assert_eq!(d.lines_of_harness("MOTOR", &all).len(), 11);
    d.set_harnesses(all.to_vec());
    d.save_harnesses().unwrap();

    // Everything else in the file is as it was, and the design reads them again.
    let text = std::fs::read_to_string(dir.join("t.kicad_pro")).unwrap();
    assert!(text.contains("\"keep\": 1"));
    let d = Design::load(&dir.join("t.kicad_sch")).unwrap();
    assert_eq!(d.harnesses().len(), 2);
    let mut found = shared(&d);
    found.sort();
    assert_eq!(found, ["R1 R11", "R2 R12", "R3 R13"]);

    // A branch of such a bus may be one of the harnesses in it.
    let page = &d.pages[0].1;
    let branch = page.lines.iter().find_map(|l| page.branch_of(l.node)).unwrap();
    assert_eq!(d.name_of_branch(0, &branch, "I2C EN").unwrap(), "{I2C EN}");

    for (name, members, says) in
        [("I2C", "MOTOR", "inside itself"), ("A B", "X", "one word"), ("A", "A", "itself"), ("A", " ", "Say what")]
    {
        let why = d.read_harness(name, members, &d.harnesses()).unwrap_err();
        assert!(why.contains(says), "{why}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}
