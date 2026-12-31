//! `ecad solder` from the outside.

use std::process::Command;

fn solder(file: &str, options: &[&str]) -> (Option<i32>, String) {
    let run = Command::new(env!("CARGO_BIN_EXE_ecad")).arg("solder").arg(file).args(options).output().unwrap();
    (run.status.code(), String::from_utf8_lossy(&run.stdout).into_owned() + &String::from_utf8_lossy(&run.stderr))
}

#[test]
fn a_part_that_would_stand_up_is_told_and_repaired() {
    let layers = r#"(layers (0 "F.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (3 "B.Mask" user) (13 "F.Paste" user) (25 "Edge.Cuts" user))"#;
    let pad = |n: usize, x: f64, net: &str| {
        format!(r#"(pad "{n}" smd rect (at {x} 0) (size 0.56 0.62) (layers "F.Cu" "F.Mask" "F.Paste") (net "{net}") (uuid "p{n}"))"#)
    };
    // The area is not filled yet.
    let text = format!(
        r#"(kicad_pcb (version 20260206) (generator "test") (general (thickness 1.6)) {layers}
        (gr_rect (start 0 0) (end 40 40) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts") (uuid "edge"))
        (footprint "Capacitor_SMD:C_0402_1005Metric" (layer "F.Cu") (at 20 20) (uuid "C1") (attr smd)
            (property "Reference" "C1" (at 0 -2) (layer "F.Cu") (hide yes)) {}{})
        (segment (start 3 20) (end 19.52 20) (width 0.2) (layer "F.Cu") (net "A") (uuid "track"))
        (zone (net "GND") (layer "F.Cu") (uuid "area") (hatch edge 0.5) (connect_pads yes (clearance 0.2)) (min_thickness 0.2)
            (fill yes (thermal_gap 0.3) (thermal_bridge_width 0.4)) (polygon (pts (xy 1 1) (xy 39 1) (xy 39 39) (xy 1 39)))))"#,
        pad(1, -0.48, "A"),
        pad(2, 0.48, "GND")
    );
    let dir = std::env::temp_dir().join(format!("ecad-solder-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let [old, new] = ["old", "new"].map(|n| dir.join(n).with_extension("kicad_pcb").to_str().unwrap().to_owned());
    std::fs::write(&old, &text).unwrap();

    let (code, says) = solder(&old, &[]);
    assert_eq!(code, Some(1), "{says}");
    assert!(says.contains("C1: Part may stand up in the oven. Pad 2 (GND) warms up last: it lies solid"), "{says}");
    // Where the limits come from, and that it is no promise.
    assert!(says.contains("atlaspcb.com") && says.contains("no promise"), "{says}");
    assert_eq!(solder(&old, &["--ramp", "1"]).0, Some(0));

    let (code, says) = solder(&old, &["--fix", "C1", "-o", &new]);
    assert_eq!(code, Some(0), "{says}");
    assert_eq!(std::fs::read_to_string(&old).unwrap(), text);
    let (code, says) = solder(&new, &[]);
    assert_eq!(code, Some(0), "{says}");
    assert!(says.contains("should stay where it is"), "{says}");

    for wrong in [&["--fix", "C9"][..], &["--fix"], &["--ramp", "0"], &["--what"]] {
        let (code, says) = solder(&old, wrong);
        assert!(code == Some(1) && says.starts_with("error: "), "{wrong:?}: {says}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}
