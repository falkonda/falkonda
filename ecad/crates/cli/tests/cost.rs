//! `ecad cost` from the outside.

use std::process::Command;

fn cost(file: &str, options: &[&str]) -> (Option<i32>, String) {
    let run = Command::new(env!("CARGO_BIN_EXE_ecad"))
        .env("XDG_CONFIG_HOME", std::env::temp_dir().join(format!("ecad-cost-settings-{}", std::process::id())))
        .arg("cost")
        .arg(file)
        .args(options)
        .output()
        .unwrap();
    (run.status.code(), String::from_utf8_lossy(&run.stdout).into_owned() + &String::from_utf8_lossy(&run.stderr))
}

#[test]
fn a_copy_gets_the_change_and_the_board_stays() {
    let part = |name: &str, value: &str, x: u32| {
        format!(
            r#"(footprint "x:R_0603_1608Metric" (layer "F.Cu") (at {x} 5) (attr smd)
            (property "Reference" "{name}" (at 0 -2) (layer "F.Fab")) (property "Value" "{value}" (at 0 2) (layer "F.Fab"))
            (pad "1" smd rect (at -0.8 0) (size 0.8 0.9) (layers "F.Cu" "F.Mask") (net "A"))
            (pad "2" smd rect (at 0.8 0) (size 0.8 0.9) (layers "F.Cu" "F.Mask") (net "B")))"#
        )
    };
    let text = format!(
        r#"(kicad_pcb (version 20260206) (generator "x") (general (thickness 1.6))
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (25 "Edge.Cuts" user) (35 "F.Fab" user))
        (gr_rect (start 0 0) (end 30 10) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts")) {}{}{})"#,
        part("R1", "4.7k", 5),
        part("R2", "4k7", 12),
        part("R3", "4.7k", 19)
    );
    let folder = std::env::temp_dir().join(format!("ecad-cost-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let [file, copy] = ["a.kicad_pcb", "b.kicad_pcb"].map(|n| folder.join(n).to_str().unwrap().to_owned());
    std::fs::write(&file, &text).unwrap();

    let (code, out) = cost(&file, &[]);
    assert_eq!(code, Some(0), "{out}");
    assert!(out.contains("1 value is on two lines of the parts list  (about 1.53 dollars an order)"), "{out}");
    assert!(out.contains("R2: 4k7 becomes 4.7k, as R1, R3"), "{out}");
    let (_, out) = cost(&file, &["--price", "kind=3", "--price", "currency=euros"]);
    assert!(out.contains("about 3.00 euros"), "{out}");
    let (_, out) = cost(&file, &["--change", "names", "--keep", "R2", "-o", &copy]);
    assert!(out.contains("nothing was changed") && !std::path::Path::new(&copy).exists(), "{out}");
    let (code, out) = cost(&file, &["--change", "all", "-o", &copy]);
    assert!(code == Some(0) && out.contains("R2 is 4.7k now, not 4k7"), "{out}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    assert!(!std::fs::read_to_string(&copy).unwrap().contains("4k7"));
    assert_eq!(cost(&file, &["--write"]).0, Some(1));
    assert_ne!(cost(&file, &["--price", "luck=3"]).0, Some(0));
    std::fs::remove_dir_all(&folder).unwrap();
}
