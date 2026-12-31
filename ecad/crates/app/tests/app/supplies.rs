//! The power supply designer: words in, supplies side by side, one of them on the page.

use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::input::Key;

#[test]
fn supplies_stand_side_by_side_and_one_goes_on_the_page() {
    let (mut p, dir) = Person::with_schematic("supplies");
    let sheets = |p: &Person| p.doc().pages.as_ref().unwrap().design.sheets.len();
    let before = sheets(&p);
    p.app.run(Command::Supplies);
    p.wait(0.05);
    // An example shows at once what it does, and the first letter takes its place.
    assert!(p.app.offered_supplies().len() >= 2, "{:?}", p.app.offered_supplies());
    p.types("12v to 3.3v 1a");
    p.wait(0.05);
    let all = p.app.offered_supplies();
    assert!((2..=3).contains(&all.len()), "{all:?}");
    // The second one, by hand.
    let chip = all[1].split(':').next().unwrap().to_owned();
    p.presses(Key::Down);
    p.wait(0.05);
    p.clicks_button("Put it on the page");
    p.wait(0.05);
    assert!(p.app.offered_supplies().is_empty());
    assert_eq!(sheets(&p), before + 1);
    let design = &p.doc().pages.as_ref().unwrap().design;
    assert!(design.parts.iter().any(|part| design.symbol(part).value() == chip), "{chip} is not there");
    // One step takes it back.
    p.command('z');
    assert_eq!(sheets(&p), before);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn what_does_not_work_says_why() {
    let (mut p, dir) = Person::with_schematic("supplies-none");
    p.app.run(Command::Supplies);
    p.wait(0.05);
    p.types("70v to 5v");
    p.wait(0.05);
    let why = p.app.no_supply().unwrap().to_owned();
    assert!(why.contains("60 V"), "{why}");
    p.presses(Key::Enter);
    p.wait(0.05);
    assert!(p.app.no_supply().is_some(), "it stays open, so that one can ask again");
    p.presses(Key::Escape);
    p.wait(0.05);
    assert!(p.app.no_supply().is_none());
    std::fs::remove_dir_all(dir).unwrap();
}
