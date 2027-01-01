//! Places for test probes: what needles reach, new spots on the board, and the list beside it.

use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::document::Document;
use ecad_app::input::Key;
use std::path::Path;
use std::time::Duration;

/// Until so many new spots are left.
fn waits(p: &mut Person, is_it: impl Fn(usize) -> bool) {
    for _ in crate::person::patience() {
        if p.app.probes().is_some_and(|f| is_it(f.new_spots())) {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
        p.wait(0.01);
    }
    panic!("it takes too long");
}

#[test]
fn new_spots_and_the_list() {
    let folder = std::env::temp_dir().join(format!("ecad-probes-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../probes/tests/small/small.kicad_pcb");
    let file = folder.join("small.kicad_pcb");
    std::fs::copy(from, &file).unwrap();
    let mut p = Person::at(Document::open(&file).unwrap());
    let parts = p.doc().board.footprints.len();
    p.app.run(Command::Probes);
    waits(&mut p, |n| n > 0);
    // Without new spots, fewer nets are reached.
    let all = p.app.probes().unwrap().reached();
    p.clicks_button("new spots");
    waits(&mut p, |n| n == 0);
    assert!(p.app.probes().unwrap().reached() < all);
    p.clicks_button("new spots");
    waits(&mut p, |n| n > 0);

    let new = p.app.probes().unwrap().new_spots();
    p.presses(Key::Enter);
    assert_eq!(p.doc().board.footprints.len(), parts + new);
    waits(&mut p, |n| n == 0);
    assert_eq!(p.app.probes().unwrap().reached(), all);
    p.clicks_button("list");
    let table = std::fs::read_to_string(folder.join("small-probes.csv")).unwrap();
    assert!(table.starts_with("Net,X (mm)") && table.contains(",TP1,"), "{table}");
    p.presses(Key::Enter);
    assert!(p.app.probes().is_none());
    std::fs::remove_dir_all(&folder).unwrap();
}
