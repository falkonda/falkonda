//! `ecad diff OLD NEW --does` says what another version of a board does differently.

use std::path::Path;
use std::process::Command;

/// The board of the first course, with values in place of those that nobody has chosen yet.
fn blinker(at: &Path, name: &str, second: &str) -> String {
    let text = std::fs::read_to_string("../app/courses/blinker.kicad_pcb").unwrap();
    let values = [("C1", "10uF"), ("C2", "10nF"), ("R3", "1k"), ("R2", second)];
    let mark = "(property \"Reference\" \"";
    let part = |own: &str| match values.iter().find(|v| own.starts_with(&format!("{}\"", v.0))) {
        Some((_, value)) => own.replacen("\"Value\" \"10k\"", &format!("\"Value\" \"{value}\""), 1),
        None => own.to_owned(),
    };
    let file = at.join(name);
    std::fs::write(&file, text.split(mark).map(part).collect::<Vec<_>>().join(mark)).unwrap();
    file.to_str().unwrap().to_owned()
}

#[test]
fn a_light_blinks_faster() {
    let at = std::env::temp_dir().join(format!("ecad-behaviour-{}", std::process::id()));
    std::fs::create_dir_all(&at).unwrap();
    let ecad = |words: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_ecad")).arg("diff").args(words).output().unwrap();
        (out.status.success(), [out.stdout, out.stderr].map(|w| String::from_utf8(w).unwrap()).concat())
    };
    let (old, new) = (blinker(&at, "old.kicad_pcb", "10k"), blinker(&at, "new.kicad_pcb", "4k7"));

    // Only when one asks for it.
    let (done, said) = ecad(&[&old, &new]);
    assert!(done && said.contains("R2: Value 10k → 4k7") && !said.contains("What it does"), "{said}");

    // 1 / (ln 2 · (R1 + 2 · R2) · C1), before and after.
    let (done, said) = ecad(&[&old, &new, "--does"]);
    assert!(done && said.contains("D1 (LED): blinks 54.7 % faster: 7.43 times a second, was 4.8 times a second"), "{said}");
    let (done, said) = ecad(&[&old, &old, "--does"]);
    assert!(done && said.contains("Does the same as before."), "{said}");

    let (done, said) = ecad(&[&old, &new, "--json", "--does"]);
    let all: serde_json::Value = serde_json::from_str(&said).unwrap();
    let blinks = all.as_array().unwrap().iter().find(|a| a["unit"] == "Hz").unwrap();
    assert!(done && blinks["name"] == "D1 (LED)" && blinks["did"] == "changed", "{said}");
    let by_hand = [20e3 + 10e3, 9.4e3 + 10e3].map(|ohms| 1.0 / (2f64.ln() * ohms * 10e-6));
    for (name, hertz) in ["before", "after"].into_iter().zip(by_hand) {
        assert!((blinks[name].as_f64().unwrap() / hertz - 1.0).abs() < 0.02, "{said}");
    }

    // More volts for both are no difference.
    let (done, said) = ecad(&[&old, &old, "--supply", "+5V=9"]);
    assert!(done && said.contains("Does the same as before."), "{said}");
    let (done, said) = ecad(&[&old, &new, "--supply", "+7V=9"]);
    assert!(!done && said.contains("+7V"), "{said}");
    let _ = std::fs::remove_dir_all(at);
}
