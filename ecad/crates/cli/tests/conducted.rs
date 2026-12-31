//! `ecad conducted`: a converter on a cable, its filter in the schematic, and that filter on the board.

#[path = "made/supply.rs"]
mod supply;

use supply::{board, schematic};
use std::process::Command;

#[test]
fn a_filter_is_offered_drawn_and_counted() {
    let at = std::env::temp_dir().join(format!("ecad-conducted-{}", std::process::id()));
    std::fs::create_dir_all(&at).unwrap();
    for (name, text) in [("a.kicad_pcb", board(None)), ("far.kicad_pcb", board(Some(10.0))), ("near.kicad_pcb", board(Some(44.0))), ("a.kicad_sch", schematic())] {
        std::fs::write(at.join(name), text).unwrap();
    }
    let ecad = |words: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_ecad")).current_dir(&at).args(words).output().unwrap();
        let said = [out.stdout, out.stderr].map(|w| String::from_utf8(w).unwrap()).concat();
        (out.status.success(), said.split_whitespace().collect::<Vec<_>>().join(" "))
    };
    let (is_well, said) = ecad(&["conducted", "a.kicad_pcb", "--table", "noise.csv"]);
    assert!(is_well, "{said}");
    for words in ["J1 (VIN):", "dB over the limit", "The supply keeps still", "at least", "away from U1", "1. 22 µF ceramic, 0.47 µH", "never a pass"] {
        assert!(said.contains(words), "{words} is missing in {said}");
    }
    let table = std::fs::read_to_string(at.join("noise.csv")).unwrap();
    assert!(table.starts_with("MHz,") && table.lines().count() > 10);
    // Cars are stricter, and offices less so.
    let over = |limit: &str| {
        let said = ecad(&["conducted", "a.kicad_pcb", "--limit", limit]).1;
        let number = said.split(" dB over the limit").next().unwrap().rsplit(' ').next().unwrap().parse::<f64>();
        number.unwrap_or_else(|_| panic!("{said}"))
    };
    assert!(over("a") < over("b") && over("b") < over("25-5"));
    // Drawn into the schematic, where the plug gets a net of its own.
    let (is_well, said) = ecad(&["conducted", "a.kicad_pcb", "--draw"]);
    assert!(is_well && said.contains("Its supply pin is on the net VIN_IN now"), "{said}");
    let page = std::fs::read_to_string(at.join("a.kicad_sch")).unwrap();
    assert!(page.contains("VIN_IN") && page.contains("Device:L"));
    // On the board it does its work and keeps still, as was said, unless the converter is right beside it.
    let said = ecad(&["conducted", "far.kicad_pcb"]).1;
    assert!(said.contains("J1 (VIN_IN)") && said.contains("dB under the limit") && said.contains("No filter is needed") && !said.contains("may swing"), "{said}");
    let said = ecad(&["conducted", "near.kicad_pcb"]).1;
    assert!(said.contains("goes past") && !said.contains("Filters at the plug"), "{said}");
    // What it can't do is said.
    for (words, why) in [
        (&["conducted", "a.kicad_pcb", "--limit", "z"][..], "write b for homes"),
        (&["conducted", "a.kicad_pcb", "--at", "C1"][..], "C1 brings in no supply"),
        (&["conducted", "a.kicad_pcb", "--draw", "9", "--into", "a.kicad_sch"][..], "no filter 9"),
    ] {
        let (is_well, said) = ecad(words);
        assert!(!is_well && said.contains(why), "{said}");
    }
    std::fs::remove_dir_all(&at).unwrap();
}
