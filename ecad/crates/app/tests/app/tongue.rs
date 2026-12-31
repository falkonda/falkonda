//! The languages of the window: the page where one is chosen, and telling a wrong word.

use crate::person::Person;
use ecad_app::app::{Command, Request};
use ecad_app::document::Document;
use ecad_app::input::{Button, Event, Mods};
use ecad_app::update::BLANK;
use ecad_board::Board;

fn person() -> Person {
    Person::at(Document::new("board.kicad_pcb".into(), Board::parse(BLANK).unwrap()))
}

/// The texts on the screen and where they are.
fn seen(p: &mut Person) -> Vec<(String, [f64; 2])> {
    p.app.ui.written = Some(Vec::new());
    p.wait(0.1);
    let written = p.app.ui.written.take().unwrap();
    written.into_iter().filter_map(|w| Some((w.shown, w.area?))).map(|(s, a)| (s, [f64::from(a.x + a.w / 2.0), f64::from(a.y + a.h / 2.0)])).collect()
}

fn place(p: &mut Person, text: &str) -> [f64; 2] {
    let all = seen(p);
    all.iter().find(|(s, _)| s == text).unwrap_or_else(|| panic!("no {text}: {all:?}")).1
}

#[test]
fn a_language_is_chosen_and_the_window_speaks_it_at_once() {
    let mut p = person();
    p.app.run(Command::Preferences);
    p.wait(0.1);
    p.clicks_button("choose a language");
    let [x, y] = place(&mut p, "Deutsch");
    p.clicks_at(x, y);
    assert_eq!(p.app.prefs.language.as_deref(), Some("de"));
    assert!(p.app.requests.contains(&Request::Prefs));
    place(&mut p, "Sprache");
    let [x, y] = place(&mut p, "English");
    p.clicks_at(x, y);
    place(&mut p, "Language");
}

#[test]
fn a_wrong_word_is_told_on_a_page_that_is_filled_in() {
    let mut p = person();
    p.app.speak("de");
    p.app.run(Command::Preferences);
    p.wait(0.1);
    p.clicks_button("choose a language");
    p.clicks_button("report a word");
    assert!(p.app.reports_words());
    p.app.requests.clear();
    let [x, y] = place(&mut p, "Datei");
    p.does(Event::Mods(Mods { alt: true, ..Mods::default() }));
    p.does(Event::Pointer([x, y]));
    p.does(Event::Press(Button::Left));
    p.does(Event::Release(Button::Left));
    p.wait(0.1);
    let page = p.app.requests.iter().find_map(|r| if let Request::Show(page) = r { Some(page.to_string_lossy().into_owned()) } else { None });
    let page = page.expect("a page opens");
    assert!(page.contains("File") && page.contains("Datei") && page.contains("language%20de"), "{page}");
    assert!(!p.app.reports_words());
}

#[test]
fn a_tool_is_found_by_both_its_names() {
    use ecad_app::search::{self, Action};
    let mut p = person();
    p.app.speak("de");
    let first = |p: &Person, query: &str| search::find(p.app.doc.as_ref(), None, &p.app.names(), query)[0].action.clone();
    assert_eq!(first(&p, "leiterbahn verlegen"), Action::Run(Command::Track));
    assert_eq!(first(&p, "route track"), Action::Run(Command::Track));
}
