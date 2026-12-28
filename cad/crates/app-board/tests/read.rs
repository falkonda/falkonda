//! A small board of our own, read from its file: holes, a plug at the edge, a button, a light.
use app_doc::case::{Kind, Look};
use std::path::Path;

fn sensor() -> std::path::PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/sensor.kicad_pcb") }

#[test]
fn a_board_says_what_its_case_needs() {
    let r = app_board::read(&sensor(), None).unwrap();
    let b = &r.board;
    assert_eq!((b.name.as_str(), b.w, b.d, b.t, b.r, b.odd), ("sensor", 60.0, 40.0, 1.6, 0.0, false));
    // y runs up here and down in the file
    assert_eq!(b.pegs.iter().map(|p| (p.id.as_str(), p.x, p.y, p.d)).collect::<Vec<_>>(), [("H1", -26.0, 16.0, 3.2), ("H2", 26.0, 16.0, 3.2), ("H3", -26.0, -16.0, 3.2), ("H4", 26.0, -16.0, 3.2)]);
    assert_eq!(b.things.iter().map(|t| (t.id.as_str(), t.name.as_str(), t.kind.clone())).collect::<Vec<_>>(), [("C1", "Capacitor", Kind::Part), ("D1", "Light", Kind::Light), ("J1", "USB-C", Kind::Plug), ("SW1", "Button", Kind::Button)]);
    let q = b.things[2].mouth.as_ref().unwrap();
    assert!(q.look == Look::Front && (q.at + 10.0).abs() < 1e-6 && q.grip.is_some(), "{q:?}");
    assert!(!r.looks.is_empty() && !b.stamp.is_empty());
    // the same file has the same stamp
    assert_eq!(app_board::stamp(&sensor()).as_ref(), Some(&b.stamp));
}

#[test]
fn what_cannot_be_read_says_why() {
    assert_eq!(app_board::read(Path::new("/nowhere/x.kicad_pcb"), None).err().unwrap(), "The file is not there");
    let p = std::env::temp_dir().join(format!("half-{}.kicad_pcb", std::process::id()));
    let all = std::fs::read_to_string(sensor()).unwrap();
    std::fs::write(&p, &all[..all.len() / 2]).unwrap();
    let r = app_board::read(&p, None).err();
    let _ = std::fs::remove_file(&p);
    assert!(r.is_some_and(|e| !e.is_empty()), "half a file was read");
}
