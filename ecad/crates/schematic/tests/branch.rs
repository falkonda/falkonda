//! Some lines of a bus go their own way, and every net stays what it was.

use ecad_schematic::{Design, LabelKind, Nets};
use std::path::Path;

/// Lines of the bus go down to the resistors `R<n>`, each with its own label. `head` is the bus from left to right
/// along y = 50.8, a branch goes down at x = 76.2.
fn page(head: &str, branch: &str, drops: &[(f64, &str, &str)]) -> String {
    let drops: String = drops
        .iter()
        .enumerate()
        .map(|(i, (x, label, name))| {
            let (to, mid) = (x + 2.54, 58.42);
            format!(
                r#"(bus_entry (at {x} 50.8) (size 2.54 2.54) (uuid "e{i}")) (wire (pts (xy {to} 53.34) (xy {to} 63.5)) (uuid "w{i}"))
                ({label} "{name}" (shape input) (at {to} {mid} 90) (uuid "l{i}"))
                (symbol (lib_id "T:R") (at {to} 63.5 0) (unit 1) (uuid "r{i}") (property "Reference" "R{i}" (at 0 0 0))
                (instances (project "t" (path "/a" (reference "R{i}") (unit 1)))))"#
            )
        })
        .collect();
    format!(
        r#"(kicad_sch (version 20250114) (generator "eeschema") (uuid "a") (paper "A4")
        (lib_symbols (symbol "T:R" (symbol "R_1_1" (pin passive line (at 0 0 0) (length 2.54) (name "1") (number "1")))))
        (bus (pts (xy 50.8 50.8) (xy 101.6 50.8)) (stroke (width 0) (type default)) (uuid "b1"))
        (bus (pts (xy 76.2 50.8) (xy 76.2 101.6)) (stroke (width 0) (type default)) (uuid "b2"))
        (junction (at 76.2 50.8) (diameter 0) (uuid "j")) {head} {branch} {drops}
        (sheet_instances (path "/" (page "1"))))"#
    )
}

const BELOW: &str = r#"(kicad_sch (version 20250114) (generator "eeschema") (uuid "c") (paper "A4")
    (lib_symbols (symbol "T:R" (symbol "R_1_1" (pin passive line (at 0 0 0) (length 2.54) (name "1") (number "1")))))
    (bus (pts (xy 50.8 50.8) (xy 101.6 50.8)) (uuid "b1")) (hierarchical_label "X[3..0]" (shape input) (at 50.8 50.8 180) (uuid "h1"))
    (bus_entry (at 60.96 50.8) (size 2.54 2.54) (uuid "e1")) (wire (pts (xy 63.5 53.34) (xy 63.5 63.5)) (uuid "w1"))
    (label "X2" (at 63.5 60.96 90) (uuid "l3"))
    (symbol (lib_id "T:R") (at 63.5 63.5 0) (unit 1) (uuid "r") (property "Reference" "R30" (at 0 0 0))
    (instances (project "t" (path "/a/s1" (reference "R30") (unit 1))))))"#;

fn open(dir: &Path, top: &str) -> Design {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("t.kicad_sch"), top).unwrap();
    std::fs::write(dir.join("c.kicad_sch"), BELOW).unwrap();
    Design::load(&dir.join("t.kicad_sch")).unwrap()
}

/// Which parts share a net.
fn nets(d: &Design) -> Vec<(String, Vec<String>)> {
    let nets = Nets::new(d);
    let all = nets.all.iter().filter(|n| !n.nodes.is_empty());
    all.map(|n| (n.name.clone(), n.nodes.iter().map(|p| p.reference.clone()).collect())).collect()
}

fn branch(d: &mut Design, wanted: &str) -> Result<String, String> {
    let line = d.pages[0].1.lines.iter().find(|l| l.is_bus && l.from.x == l.to.x).unwrap().node;
    let b = d.pages[0].1.branch_of(line).expect("it begins on the bus");
    let name = d.name_of_branch(0, &b, wanted)?;
    d.edit(0, "Branch", |e| e.branch_off(&b, &name)).map_err(|e| e.to_string())?;
    Ok(name)
}

#[test]
fn a_branch_has_some_of_the_lines() {
    let dir = std::env::temp_dir().join(format!("ecad-branch-{}", std::process::id()));
    let sheet = r#"(sheet (at 76.2 101.6) (size 25.4 25.4) (uuid "s1") (property "Sheetname" "S" (at 0 0 0))
        (property "Sheetfile" "c.kicad_sch" (at 0 0 0)) (pin "X[3..0]" input (at 76.2 101.6 90) (uuid "p1"))
        (instances (project "t" (path "/a" (page "2")))))"#;
    let drops = [(55.88, "label", "D2"), (60.96, "label", "D7")];
    for (kind, text) in [("label", "D[7..0]"), ("hierarchical_label", "D[7..0]")] {
        let head = format!(r#"({kind} "{text}" (shape input) (at 50.8 50.8 180) (uuid "l"))"#);
        let mut d = open(&dir, &page(&head, sheet, &drops));
        assert_eq!(branch(&mut d, "3..0").unwrap(), "D[3..0]");
        // Line 2 reaches the sheet below, line 7 does not.
        let on = |r: &str| nets(&d).into_iter().find(|n| n.1.contains(&r.to_owned())).unwrap().1;
        assert_eq!((on("R0"), on("R1")), (vec!["R0".to_owned(), "R30".to_owned()], vec!["R1".to_owned()]), "{kind}");
        let p = &d.pages[0].1;
        assert!(p.junctions.is_empty() && p.labels.iter().any(|l| l.text == "D[3..0]" && l.kind == LabelKind::Local));
        // And all in one step.
        d.undo();
        assert_eq!(d.pages[0].1.doc.write(ecad_sexpr::Style::Normal), open(&dir, &page(&head, sheet, &drops)).pages[0].1.doc.write(ecad_sexpr::Style::Normal));
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn lines_are_told_in_many_ways() {
    let dir = std::env::temp_dir().join(format!("ecad-branch-names-{}", std::process::id()));
    let with = |text: &str, wanted: &str| {
        let head = format!(r#"(global_label "{text}" (shape input) (at 50.8 50.8 180) (uuid "l"))"#);
        let mut d = open(&dir, &page(&head, "", &[(55.88, "global_label", "D2")]));
        branch(&mut d, wanted)
    };
    for (bus, wanted, name) in [
        ("D[31..0]", "19..15", "D[19..15]"),
        ("D[31..0]", "[19..15]", "D[19..15]"),
        ("D[31..0]", "D[19..15]", "D[19..15]"),
        ("D[7..0]", "7, 5 1", "{D7 D5 D1}"),
        ("USB{DP DM VBUS}", "DP DM", "USB{DP DM}"),
        ("{SCL SDA INT}", "SCL SDA", "{SCL SDA}"),
    ] {
        assert_eq!(with(bus, wanted).as_deref(), Ok(name), "{bus} {wanted}");
    }
    assert!(with("D[7..0]", "9..8").unwrap_err().contains("D7"));
    assert!(with("D[7..0]", "").is_err() && with("{SCL SDA}", "RST").is_err());
    std::fs::remove_dir_all(dir).unwrap();
}
