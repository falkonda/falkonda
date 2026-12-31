//! 3D models that belong to no part.

use crate::person::Person;
use ecad_app::app::{Command, Request};
use ecad_app::input::Event;
use ecad_app::settings::Setting;
use ecad_space::Loose;

/// A box of 4 × 2 × 1 mm. VRML counts in tenths of an inch.
fn screw() -> String {
    let at = |v: f64| v / 2.54;
    let points: Vec<String> = (0..8)
        .map(|c| format!("{} {} {}", at(4.0 * f64::from(c & 1)), at(2.0 * f64::from(c >> 1 & 1)), at(f64::from(c >> 2 & 1))))
        .collect();
    let faces = "0 2 3 1 -1 4 5 7 6 -1 0 1 5 4 -1 2 6 7 3 -1 0 4 6 2 -1 1 3 7 5 -1";
    format!(
        "#VRML V2.0 utf8\nShape {{ geometry IndexedFaceSet {{ coord Coordinate {{ point [ {} ] }} coordIndex [ {faces} ] }} }}\n",
        points.join(", ")
    )
}

#[test]
fn a_model_from_a_file_stands_on_the_board_and_is_lifted_and_turned() {
    let mut p = Person::new();
    let dir = std::env::temp_dir().join(format!("ecad-model3d-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("screw.wrl");
    std::fs::write(&file, screw()).unwrap();
    let before = p.doc().board.footprints.len();
    p.app.run(Command::Model3d);
    assert!(p.app.requests.iter().any(|r| matches!(r, Request::ChooseModel(_))));
    p.does(Event::File(file));
    p.waits_until("the model", |p| p.doc().board.footprints.len() > before);
    let now = |p: &Person| {
        let b = &p.doc().board;
        Loose::of(b, b.footprints.last().unwrap()).unwrap()
    };
    assert!(now(&p).size().iter().zip([4.0, 2.0, 1.0]).all(|(a, b)| (a - b).abs() < 0.01), "{:?}", now(&p).size());
    assert!(p.has()[0].contains("screw"), "{:?}", p.has());
    assert!(p.app.set_directly(&Setting::Rise, "1.5"));
    assert!(p.app.set_directly(&Setting::TurnX, "90"));
    let l = now(&p);
    assert_eq!((l.rise, l.turn), (1.5, [90.0, 0.0]));
    assert!((l.size()[2] - 2.0).abs() < 0.01);
    std::fs::remove_dir_all(dir).unwrap();
}
