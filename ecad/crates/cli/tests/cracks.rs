//! `ecad cracks` from the outside.

use std::process::Command;

fn cracks(file: &str, options: &[&str]) -> (Option<i32>, String) {
    let run = Command::new(env!("CARGO_BIN_EXE_ecad")).arg("cracks").arg(file).args(options).output().unwrap();
    (run.status.code(), String::from_utf8_lossy(&run.stdout).into_owned() + &String::from_utf8_lossy(&run.stderr))
}

#[test]
fn it_tells_what_cracks_first() {
    let chip = |lib: &str, name: &str, value: &str, x: f64, long: f64| {
        let pad = |n: u32, x: f64| format!(r#"(pad "{n}" smd rect (at {x} 0) (size 1 2) (layers "F.Cu") (net "N{n}") (pintype "passive"))"#);
        format!(
            r#"(footprint "{lib}" (layer "F.Cu") (at {x} 20) (property "Reference" "{name}" (at 0 0) (layer "F.SilkS")) (property "Value" "{value}" (at 0 0) (layer "F.Fab")) {}{})"#,
            pad(1, -long / 2.0), pad(2, long / 2.0)
        )
    };
    let hole = |x: u32, y: u32| format!(
        r#"(footprint "MountingHole:MountingHole_3.2mm_M3" (layer "F.Cu") (at {x} {y}) (property "Reference" "H{x}{y}" (at 0 0) (layer "F.SilkS")) (property "Value" "M3" (at 0 0) (layer "F.Fab"))
        (pad "" np_thru_hole circle (at 0 0) (size 3.2 3.2) (drill 3.2) (layers "*.Cu" "*.Mask")))"#
    );
    let text = format!(
        r#"(kicad_pcb (version 20260206) (generator "test") (general (thickness 1.6)) (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 80 40) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts")) {}{}{}{}{}{})"#,
        hole(5, 5), hole(75, 5), hole(5, 35), hole(75, 35),
        chip("Resistor_SMD:R_2512_6332Metric", "R1", "1", 40.0, 6.3),
        chip("Resistor_SMD:R_0402_1005Metric", "R2", "1k", 20.0, 1.0),
    );
    let dir = std::env::temp_dir().join(format!("ecad-cracks-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let [board, table] = ["a.kicad_pcb", "a.csv"].map(|n| dir.join(n).to_str().unwrap().to_owned());
    std::fs::write(&board, text).unwrap();

    // Without a use it shows all of them, and how to ask for one.
    let (code, said) = cracks(&board, &[]);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("in a pocket") && said.contains("--use bonnet") && said.contains("R1, warm and cold"), "{said}");
    assert!(said.contains("held by its 4 screw holes") && said.contains("is left out: no supply"), "{said}");

    let (code, said) = cracks(&board, &["--use", "under the bonnet", "--table", &table]);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.starts_with("R1 cracks first in a car, under the bonnet, from warm and cold"), "{said}");
    assert!(said.contains("a smaller one, 1206") && said.contains("51 come out within a factor of two"), "{said}");
    assert!(std::fs::read_to_string(&table).unwrap().contains("\"R2\",\"1k\",\"soldered at both ends\""));

    let (code, said) = cracks(&board, &["--fall", "1.5", "--all", "--leaded"]);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("falls from 1.5 m") && !said.contains("in the years"), "{said}");
    for (wrong, why) in [(&["--use", "boat"][..], "in a pocket"), (&["--warm", "60"], "60=2/day"), (&["--shake", "3g"], "3@120=20"), (&["--table", &table], "--use")] {
        let (code, said) = cracks(&board, wrong);
        assert!(code != Some(0) && said.contains(why), "{wrong:?}: {said}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
