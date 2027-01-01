//! `ecad distances` and `ecad fix PART far from ...`: a filter beside its converter, and what the placement makes of it.

#[path = "made/supply.rs"]
mod supply;

use std::process::Command;

#[test]
#[allow(clippy::too_many_lines)]
fn a_filter_goes_away_from_its_converter() {
    let at = std::env::temp_dir().join(format!("ecad-distances-{}", std::process::id()));
    std::fs::create_dir_all(&at).unwrap();
    std::fs::write(at.join("near.kicad_pcb"), supply::board(Some(44.0))).unwrap();
    std::fs::write(at.join("a.kicad_sch"), supply::schematic()).unwrap();
    let ecad = |words: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_ecad")).current_dir(&at).args(words).output().unwrap();
        let said = [out.stdout, out.stderr].map(|w| String::from_utf8(w).unwrap()).concat();
        (out.status.success(), said.split_whitespace().collect::<Vec<_>>().join(" "))
    };
    let (is_well, said) = ecad(&["distances", "near.kicad_pcb"]);
    assert!(is_well && said.starts_with("Too near") && said.contains("goes past the filter") && said.contains("rule of thumb"), "{said}");
    // Placed anew, all of them are far enough.
    let (is_well, said) = ecad(&["arrange", "near.kicad_pcb", "-o", "far.kicad_pcb", "--all"]);
    assert!(is_well, "{said}");
    let said = ecad(&["distances", "far.kicad_pcb"]).1;
    assert!(said.starts_with("Far enough") && said.contains("from U1"), "{said}");
    // On a board without room for them it says what that costs, without being asked.
    std::fs::write(at.join("small.kicad_pcb"), supply::board(Some(44.0)).replace("(end 70 20)", "(end 20 16)")).unwrap();
    let (is_well, said) = ecad(&["arrange", "small.kicad_pcb", "-o", "tight.kicad_pcb", "--all"]);
    assert!(is_well && said.contains("goes past the filter") && said.contains("instead of"), "{said}");

    // What a person says is written down, and an error where it isn't kept.
    let (is_well, said) = ecad(&["fix", "near.kicad_pcb", "J1", "far", "from", "U1", "400"]);
    assert!(is_well && said.contains("J1: far from U1 400 mm"), "{said}");
    let (is_well, said) = ecad(&["fix", "near.kicad_pcb"]);
    assert!(!is_well && said.contains("J1: far from U1 400 mm") && said.contains("its field Far from wants 400"), "{said}");
    assert!(ecad(&["fix", "near.kicad_pcb", "J1", "free"]).0 && ecad(&["fix", "near.kicad_pcb"]).0);
    assert!(ecad(&["fix", "a.kicad_sch", "J1", "far", "from", "U1"]).0);
    assert!(ecad(&["fix", "a.kicad_sch"]).1.contains("J1: far from U1"));
    for (words, why) in [(&["fix", "a.kicad_sch", "J1", "far", "from", "U77"][..], "no other part U77"), (&["fix", "near.kicad_pcb", "J1", "far", "from"][..], "far from U1 20")] {
        let (is_well, said) = ecad(words);
        assert!(!is_well && said.contains(why), "{said}");
    }
    std::fs::remove_dir_all(&at).unwrap();
}
