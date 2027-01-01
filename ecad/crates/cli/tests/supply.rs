//! `ecad supply`: a supply that swings is told, and `--calm` puts other parts in.

use std::path::Path;
use std::process::Command;

fn ecad(words: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_ecad")).args(words).output().unwrap();
    (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr))
}

#[test]
fn one_that_swings_is_calmed() {
    let dir = std::env::temp_dir().join(format!("ecad-cli-supply-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let top = dir.join("a.kicad_sch");
    std::fs::write(dir.join("a.kicad_pro"), "{}").unwrap();
    std::fs::write(&top, include_str!("../../blocks/tests/empty.kicad_sch")).unwrap();
    let at = top.to_str().unwrap();
    let (ok, words) = ecad(&["supply", at]);
    assert!(ok && words.contains("no switched supply found"), "{words}");
    let (ok, words) = ecad(&["block", at, "ready", "supply", "5 V to 1.2 V at 6 A", "--chip", "SGM61060"]);
    assert!(ok, "{words}");
    let (ok, words) = ecad(&["supply", at, "U1", "--in", "4.5-5.5", "--current", "6"]);
    assert!(ok && words.contains("Calm: it crosses at") && !words.contains("->"), "{words}");
    let page = dir.join("1.2 V supply.kicad_sch");
    let change = |page: &Path, from: &str, to: &str| {
        let text = std::fs::read_to_string(page).unwrap();
        assert!(text.contains(from), "{from}");
        std::fs::write(page, text.replace(from, to)).unwrap();
    };
    change(&page, "\"10.5k 1%\"", "\"120k 1%\"");
    change(&page, "\"4.7nF 50V X7R\"", "\"220pF\"");
    let (ok, words) = ecad(&["supply", at, "--in", "5"]);
    assert!(!ok && words.contains("swings") && words.contains("120k 1% -> 10.5k 1%"), "{words}");
    let (ok, words) = ecad(&["supply", at, "--in", "5", "--calm"]);
    assert!(ok && words.contains("saved"), "{words}");
    let (ok, words) = ecad(&["supply", at, "--in", "5", "--curve"]);
    assert!(ok && words.contains("Calm:") && words.contains("degrees left"), "{words}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Each kind of supply, drawn: no pins that don't go together, and none without a source but the ones that wait for the input.
#[test]
fn pages_have_no_electrical_mistakes() {
    use ecad_blocks::ready::{Supply, add, offer_with};
    use ecad_schematic::{Design, Page};
    for (chip, input, output, current) in [
        ("AP2112K-3.3", 5.0, 3.3, 0.2),
        ("SGM2212", 12.0, 5.0, 0.1),
        ("AP63203WU", 12.0, 3.3, 1.0),
        ("SGM61137A", 12.0, 3.3, 3.0),
        ("SGM61430", 12.0, 5.0, 3.0),
        ("SGM61630A", 24.0, 5.0, 2.0),
        ("SGM66051-ADJ", 3.6, 5.0, 0.5),
        ("SGM61060", 5.0, 1.2, 6.0),
        ("SGM61162", 12.0, 3.3, 4.0),
        ("SGM62112-ADJ", 3.6, 3.3, 0.5),
        ("AP63200WU + SGM2212", 24.0, 5.0, 0.5),
    ] {
        let mut design = Design::new(Path::new("/nowhere/top.kicad_sch"), Page::parse(include_str!("../../blocks/tests/empty.kicad_sch")).unwrap());
        let offer = offer_with(Supply { input: (input, input), output, current, ambient: 40.0 }, chip).unwrap();
        add(&mut design, 0, &offer.ready, None).unwrap();
        let found = ecad_erc::check(&design, &ecad_erc::Settings::of(&design), None);
        let told: Vec<_> = found.iter().filter(|f| !matches!(f.kind.key(), "pin_not_connected")).map(|f| format!("{}: {}", f.kind.key(), f.message.english())).collect();
        println!("{chip}: {told:?}");
        // The input comes from the page above.
        assert!(told.len() <= 1 && told.iter().all(|t| t.starts_with("power_pin_not_driven")), "{chip}: {told:?}");
    }
}
