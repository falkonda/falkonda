use ecad_board::Board;
use ecad_schematic::Design;
use ecad_show::{Show, write};
use std::path::Path;

/// Two resistors in a row, joined by a wire with a name.
fn design(dir: &Path) -> Design {
    let symbol = |name: &str, x: f64, value: &str| {
        format!(
            "(symbol (lib_id \"Device:R\") (at {x} 50.8 0) (unit 1) (uuid \"u-{name}\")
               (property \"Reference\" \"{name}\" (at {x} 45 0)) (property \"Value\" \"{value}\" (at {x} 55 0))
               (property \"Footprint\" \"R:R_0603\" (at 0 0 0) (effects (hide yes))) (property \"LCSC\" \"C25804\" (at 0 0 0) (effects (hide yes)))
               (instances (project \"a\" (path \"/root\" (reference \"{name}\") (unit 1)))))"
        )
    };
    let pin = |number: u8, x: f64, turn: u16| {
        format!("(pin passive line (at {x} 0 {turn}) (length 2.54) (name \"~\") (number \"{number}\"))")
    };
    let text = format!(
        "(kicad_sch (version 20250610) (generator \"test\") (uuid \"root\") (paper \"A4\")
           (lib_symbols (symbol \"Device:R\" (property \"Reference\" \"R\" (at 0 0 0)) (property \"Value\" \"R\" (at 0 0 0))
             (symbol \"R_0_1\" (rectangle (start -2.54 1) (end 2.54 -1) (stroke (width 0.2) (type default)) (fill (type none))))
             (symbol \"R_1_1\" {} {})))
           (wire (pts (xy 55.88 50.8) (xy 71.12 50.8)) (stroke (width 0) (type default)) (uuid \"w\"))
           (label \"MID\" (at 60.96 50.8 0) (effects (font (size 1.27 1.27))) (uuid \"l\"))
           {} {} (sheet_instances (path \"/\" (page \"1\"))))",
        pin(1, -5.08, 0),
        pin(2, 5.08, 180),
        symbol("R1", 50.8, "10k"),
        symbol("R2", 76.2, "</script><b>22k"),
    );
    let path = dir.join("a.kicad_sch");
    std::fs::write(&path, text).unwrap();
    Design::load(&path).unwrap()
}

fn board() -> Board {
    let part = |name: &str, x: f64, nets: [&str; 2]| {
        format!(
            "(footprint \"R:R_0603\" (layer \"F.Cu\") (uuid \"f-{name}\") (at {x} 20)
               (property \"Reference\" \"{name}\" (at 0 -2 0) (layer \"F.SilkS\") (effects (font (size 1 1) (thickness 0.15))))
               (property \"Value\" \"10k\" (at 0 2 0) (layer \"F.Fab\") (effects (font (size 1 1) (thickness 0.15)))) (attr smd)
               (pad \"1\" smd rect (at -1 0) (size 0.8 1) (layers \"F.Cu\" \"F.Mask\") (net \"{}\"))
               (pad \"2\" smd rect (at 1 0) (size 0.8 1) (layers \"F.Cu\" \"F.Mask\") (net \"{}\")))",
            nets[0], nets[1]
        )
    };
    let text = format!(
        "(kicad_pcb (version 20260206) (generator \"test\") (general (thickness 1.6)) (title_block (title \"Lamp\") (rev \"B\"))
           (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (5 \"F.SilkS\" user) (1 \"F.Mask\" user) (25 \"Edge.Cuts\" user) (35 \"F.Fab\" user))
           (gr_rect (start 10 10) (end 50 40) (stroke (width 0.1) (type solid)) (fill no) (layer \"Edge.Cuts\")) {} {}
           (segment (start 21 20) (end 29 20) (width 0.25) (layer \"F.Cu\") (net \"/MID\")))",
        part("R1", 20.0, ["IN", "/MID"]),
        part("R2", 30.0, ["/MID", "OUT"]),
    );
    Board::parse(&text).unwrap()
}

fn show() -> Show {
    let dir = std::env::temp_dir().join(format!("ecad-show-{}-{:?}", std::process::id(), std::thread::current().id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = Show::new(Some(&design(&dir)), Some(&board()), "a", "2026-12-31");
    std::fs::remove_dir_all(dir).unwrap();
    out
}

#[test]
fn both_halves_know_the_same_parts_and_nets() {
    let s = show();
    assert_eq!((s.title.as_str(), s.revision.as_str()), ("Lamp", "B"));
    let names: Vec<_> = s.views.iter().map(|v| (v.name.as_str(), v.is_board, v.parts.len())).collect();
    assert_eq!(names, [("Schematic", false, 2), ("Board", true, 2)]);
    assert_eq!(s.parts.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["R1", "R2"]);
    assert!(s.parts[0].fields.contains(&("LCSC".to_owned(), "C25804".to_owned())));
    let mid = s.nets.iter().position(|n| n == "/MID").unwrap();
    assert_eq!(s.nets.iter().filter(|n| n.ends_with("MID")).count(), 1);
    assert_eq!((s.parts[0].pins[1].2, s.parts[1].pins[0].2), (mid, mid));
    // The net has something on both, so a click lights it up everywhere.
    for v in &s.views {
        assert!(v.layers.iter().any(|l| l.shapes.iter().any(|s| s.net == mid)), "{}", v.name);
    }
    // Each box lies in its view.
    for v in &s.views {
        for (_, [l, t, r, b]) in &v.parts {
            assert!(0 <= *l && l < r && *r <= v.size[0] && 0 <= *t && t < b && *b <= v.size[1], "{:?} in {:?}", (l, t, r, b), v.size);
        }
    }
}

#[test]
fn what_is_in_a_design_stays_data() {
    let page = write(&show());
    assert!(page.contains(ecad_show::MARK));
    // Of the value of R2 no element begins or ends.
    assert_eq!(page.matches("</script>").count(), 2);
    assert!(!page.contains("<b>22k") && page.contains("\\u003cb>22k"));
    assert!(!page.contains("http://") && !page.contains("https://"), "it needs no network");
}

#[test]
fn half_a_project_is_enough() {
    let s = Show::new(None, Some(&board()), "a", "2026-12-31");
    assert_eq!(s.views.len(), 1);
    assert_eq!(s.parts[0].pins.len(), 2);
    assert_eq!(Show::new(None, None, "a", "2026-12-31").views.len(), 0);
}
