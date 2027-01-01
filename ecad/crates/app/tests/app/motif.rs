//! Logos, labels and codes on the board.

use crate::person::Person;
use ecad_app::app::{Command, Request};
use ecad_app::input::{Event, Key};

const LOGO: &str = "<svg xmlns='http://www.w3.org/2000/svg' width='100' height='50'>\
    <path fill-rule='evenodd' d='M0 0H100V50H0Z M10 10H40V40H10Z'/></svg>";

impl Person {
    fn waits_for_motif(&mut self) -> [f64; 2] {
        self.waits_until("the picture of it", |p| p.app.motif_size().is_some());
        self.app.motif_size().unwrap()
    }
}

#[test]
fn a_logo_from_a_file_goes_on_the_board_and_can_be_changed() {
    let mut p = Person::new();
    let dir = std::env::temp_dir().join(format!("ecad-motif-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("bird.svg");
    std::fs::write(&file, LOGO).unwrap();
    let before = p.doc().board.footprints.len();
    p.app.run(Command::Logo);
    assert!(p.app.requests.iter().any(|r| matches!(r, Request::ChooseArt(_))));
    p.does(Event::File(file.clone()));
    p.wait(0.1);
    let [w, h] = p.waits_for_motif();
    assert!((w / h - 2.0).abs() < 0.01, "{w} x {h}");
    p.clicks_button("motif size");
    p.types("4");
    p.presses(Key::Tab);
    assert_eq!(p.waits_for_motif().map(|v| (v * 10.0).round()), [40.0, 20.0]);
    p.clicks_button("motif as Bare copper");
    p.waits_for_motif();
    p.clicks_button("Put it on the board");
    p.wait(0.1);
    let logo = |p: &Person| p.doc().board.footprints.last().unwrap().clone();
    assert_eq!(p.doc().board.footprints.len(), before + 1);
    let names = |p: &Person| {
        let mut all: Vec<String> = logo(p).shapes.iter().flat_map(|s| s.layers.iter().map(|l| l.name()).collect::<Vec<_>>()).collect();
        all.sort();
        all.dedup();
        all
    };
    assert_eq!(names(&p), ["F.Cu", "F.Mask"]);
    assert_eq!(p.has().len(), 1, "it is selected");
    // The same tool opens it again as long as it is selected.
    p.app.run(Command::Logo);
    p.wait(0.1);
    p.waits_for_motif();
    p.clicks_button("motif as Print");
    p.waits_for_motif();
    p.clicks_button("Change it");
    p.wait(0.1);
    assert_eq!(p.doc().board.footprints.len(), before + 1);
    assert_eq!(names(&p), ["F.SilkS"]);
    p.app.run(Command::Undo);
    p.app.run(Command::Undo);
    assert_eq!(p.doc().board.footprints.len(), before);
    // A picture that is dropped on a board is meant for it.
    p.does(Event::File(file));
    p.wait(0.1);
    p.waits_for_motif();
    p.presses(Key::Escape);
    p.wait(0.1);
    assert!(!p.app.in_window());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn words_and_codes_are_typed_and_put_on_the_board() {
    let mut p = Person::new();
    let before = p.doc().board.footprints.len();
    p.app.run(Command::BoxedLabel);
    p.wait(0.1);
    p.types("5 V");
    p.wait(0.1);
    let [w, h] = p.waits_for_motif();
    assert!(h > 2.9 && w > h, "{w} x {h}");
    p.clicks_button("label ends To the right");
    p.waits_for_motif();
    p.presses(Key::Enter);
    p.wait(0.1);
    assert_eq!(p.doc().board.footprints.len(), before + 1);

    p.app.run(Command::Barcode);
    p.wait(0.1);
    p.types("SN 0042");
    p.wait(0.1);
    p.waits_for_motif();
    p.clicks_button("motif side Back");
    p.waits_for_motif();
    p.clicks_button("Put it on the board");
    p.wait(0.1);
    let codes = &p.doc().board.barcodes;
    assert_eq!(codes.len(), 1);
    assert_eq!((codes[0].text.text.as_str(), codes[0].layer.is_back()), ("SN 0042", true));
}
