//! Every tool has its place, and is found by the words that people use.

use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::document::Document;
use ecad_app::input::{Button, Event, Key};
use ecad_app::jobs::{Does, Job};
use ecad_app::search::{Action, find};
use ecad_app::tools::Scope;
use ecad_board::Board;

/// What a beginner wants, then what a professional wants: a sentence, one word of it, and the tool.
const JOBS: [(&str, &str, Command); 20] = [
    ("make this track wider", "wider", Command::Width),
    ("why does this get warm", "warm", Command::Simulate),
    ("order this board", "order", Command::Make),
    ("connect two pins", "connect", Command::Wire),
    ("turn a part", "turn", Command::Turn),
    ("print the schematic", "print", Command::Print),
    ("what does it cost", "cost", Command::Buy),
    ("add a resistor", "resistor", Command::Part),
    ("take back the last step", "back", Command::Undo),
    ("make the board smaller", "smaller", Command::Compare),
    ("match the lengths of these tracks", "length", Command::Lengths),
    ("edit net classes", "class", Command::Rules),
    ("add stitching vias", "stitching", Command::Rows),
    ("run the design rule check", "drc", Command::Check),
    ("panelize the board", "panelize", Command::Many),
    ("export a step file", "step", Command::ForCase),
    ("annotate the schematic", "annotate", Command::Number),
    ("show the ratsnest", "ratsnest", Command::Loose),
    ("make gerber files", "gerber", Command::Make),
    ("route a differential pair", "differential", Command::Pair),
];

/// The place of a command among what the search finds, from 1.
fn rank(p: &Person, query: &str, wanted: Command) -> Option<usize> {
    let all = find(p.app.doc.as_ref(), None, &p.app.names(), query);
    all.iter().position(|e| matches!(e.action, Action::Run(c) | Action::There(c) if c == wanted)).map(|i| i + 1)
}

#[test]
fn twenty_jobs_are_found_by_everyday_words() {
    let (mut p, dir) = Person::with_schematic("twenty-jobs");
    p.wait(0.1);
    let mut wrong = Vec::new();
    for (sentence, word, wanted) in JOBS {
        for (query, most) in [(sentence, 3), (word, 2)] {
            let rank = rank(&p, query, wanted);
            println!("{query:36} {rank:?}");
            if rank.is_none_or(|r| r > most) {
                wrong.push((query, wanted, rank));
            }
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// What somebody types who has never made a board and knows neither the name nor the key.
const FIRST_WORDS: &[(&str, Command)] = &[
    ("try it out", Command::Live),
    ("does it work", Command::Live),
    ("turn it on", Command::Live),
    ("how warm does it get", Command::Simulate),
    ("too hot", Command::Simulate),
    ("static", Command::Shocks),
    ("lightning", Command::Shocks),
    ("what if a part breaks", Command::Broken),
    ("how long does it last", Command::Ages),
    ("battery life", Command::Ages),
    ("antenna", Command::Analyzer),
    ("noise", Command::Conducted),
    ("comment", Command::Remarks),
    ("leave a note", Command::Remarks),
    ("my board does not work", Command::FirstOn),
    ("where do I measure", Command::FirstOn),
    ("does it fit in the case", Command::Encase),
    ("order", Command::Make),
    ("send to the factory", Command::Make),
    ("buy parts", Command::Buy),
    ("price", Command::Buy),
    ("what is wrong", Command::Check),
    ("connect the parts", Command::Wire),
    ("arrange the parts", Command::Arrange),
    ("smaller board", Command::Compare),
    ("go back to yesterday", Command::Earlier),
    ("will it get hot", Command::Simulate),
    ("is it ready to order", Command::Review),
    ("let me play with it", Command::Live),
    ("what does it cost", Command::Buy),
    ("change the size of the board", Command::Outline),
    ("make holes for screws", Command::Part),
    ("add a battery", Command::Part),
    ("lay the tracks for me", Command::Route),
    ("see it from behind", Command::Flip),
    ("show it in 3d", Command::Space),
    ("somebody else shall look at it", Command::Review),
    ("the lamp does not light up", Command::FirstOn),
    ("what changed", Command::Differs),
    ("does the radio reach far", Command::Analyzer),
    ("repair everything", Command::Repair),
    ("which way does the current go", Command::Returns),
    ("print it on paper", Command::Print),
    ("make several at once", Command::Many),
    ("how old does it get", Command::Ages),
    ("undo", Command::Undo),
];

#[test]
fn a_beginner_finds_the_tools_by_plain_words() {
    let (mut p, dir) = Person::with_schematic("first-words");
    p.wait(0.1);
    let mut wrong = Vec::new();
    for &(query, wanted) in FIRST_WORDS {
        let rank = rank(&p, query, wanted);
        println!("{query:36} {rank:?}");
        if rank.is_none_or(|r| r > 3) {
            wrong.push((query, wanted, rank));
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Whoever knows another name for it, or the one it had here before, finds it.
#[test]
fn every_tool_is_found_by_its_name_and_first_by_it() {
    let (mut p, dir) = Person::with_schematic("tool-names");
    p.wait(0.1);
    for &c in Command::ALL {
        let doc = p.app.doc.as_ref();
        // With one sheet there is nowhere to go.
        let is_out = !c.fits(doc) && c.scope() == Scope::Page;
        let rank = rank(&p, c.title(doc), c);
        assert_eq!(rank, (!is_out).then_some(1), "{c:?}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

impl Person {
    fn clicks_right(&mut self, at: [f64; 2]) {
        self.does(Event::Pointer(at));
        self.does(Event::Press(Button::Right));
        self.does(Event::Release(Button::Right));
        self.wait(0.05);
    }

    fn right_on(&mut self, x: f64, y: f64) {
        let at = self.app.camera.to_screen([x * 1e6, y * 1e6]);
        self.clicks_right(at);
    }

    fn takes(&mut self, command: Command) {
        let at = self.app.place_of_offer(command).unwrap_or_else(|| panic!("{command:?} is not offered"));
        self.does(Event::Pointer(at));
        self.does(Event::Press(Button::Left));
        self.does(Event::Release(Button::Left));
        self.wait(0.05);
    }
}

#[test]
fn a_right_click_offers_what_fits_the_thing() {
    let mut p = Person::new();
    // A track.
    p.right_on(20.0, 10.0);
    assert_eq!(p.has(), ["Track  Front  power/VCC"]);
    let offered = p.app.offered().to_vec();
    for c in [Command::Width, Command::Delete, Command::SelectNet, Command::Lengths, Command::What] {
        assert!(offered.contains(&c), "{c:?} fits a track: {offered:?}");
    }
    for c in [Command::Value, Command::Footprint, Command::Turn, Command::Wire] {
        assert!(!offered.contains(&c), "{c:?} does not fit a track");
    }
    p.takes(Command::SelectNet);
    assert_eq!(p.has(), ["Net  power/VCC"]);
    assert!(p.app.offered().is_empty() && !p.app.in_window());
    // On a pad one means the part, unless the pad was chosen before.
    p.right_on(8.0, 10.0);
    assert_eq!(p.has(), ["Part on the front  R1"]);
    assert!(p.app.offered().contains(&Command::Value));
    p.presses(Key::Escape);
    p.wait(0.05);
    assert!(p.app.offered().is_empty());
    assert_eq!(p.has(), ["Part on the front  R1"]);
    // Nothing is there.
    p.right_on(20.0, -3.0);
    assert!(p.has().is_empty() && p.app.offered().contains(&Command::Rules));
    // A click beside it ends it and does nothing else.
    p.clicks(8.0, 10.0);
    assert!(p.app.offered().is_empty() && p.has().is_empty());
}

#[test]
fn pulling_with_the_right_button_still_moves_the_board() {
    let mut p = Person::new();
    let before = p.app.camera.to_screen([0.0, 0.0]);
    p.points(20.0, 10.0);
    p.does(Event::Press(Button::Right));
    p.points(25.0, 12.0);
    p.does(Event::Release(Button::Right));
    p.wait(0.05);
    assert!(p.app.offered().is_empty());
    assert_ne!(p.app.camera.to_screen([0.0, 0.0]), before);
}

#[test]
fn a_track_gets_wider_by_the_right_click() {
    let mut p = Person::new();
    p.right_on(20.0, 10.0);
    p.takes(Command::Width);
    p.command('a');
    p.types("1.2");
    p.presses(Key::Enter);
    p.wait(0.1);
    assert_eq!(p.doc().board.tracks[0].width, 1_200_000);
}

/// What cannot be used is not in the bar, but it is in the menu and says what it needs.
#[test]
fn the_bar_shows_only_what_can_be_used() {
    let empty = r#"(kicad_pcb (version 20240108) (generator "test") (general (thickness 1.6))
        (layers (0 "F.Cu" signal) (31 "B.Cu" signal) (44 "Edge.Cuts" user)) (net 0 "")
        (gr_rect (start 0 0) (end 40 20) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts")))"#;
    let mut p = Person::at(Document::new("test.kicad_pcb".into(), Board::parse(empty).unwrap()));
    let mut full = Person::new();
    for p in [&mut p, &mut full] {
        p.wait(0.05);
    }
    for c in [Command::Track, Command::Fanout, Command::Lengths] {
        assert!(p.app.place_of_tool(c).is_none(), "{c:?} has nothing to work on");
        assert!(full.app.place_of_tool(c).is_some(), "{c:?} has something to work on");
    }
    for c in [Command::Outline, Command::Line, Command::Zone] {
        assert!(p.app.place_of_tool(c).is_some());
    }
    assert_eq!(p.app.why_not(Command::Lengths), Some("There are no tracks yet"));
}

#[test]
fn the_menu_with_all_tools_says_what_is_missing() {
    let mut p = Person::new();
    p.app.open_job(Some(Job::Tools));
    p.wait(0.05);
    // Nothing is selected, so there is nothing to turn.
    let at = p.app.place_of_line(Does::Run(Command::Turn)).expect("it is there all the same");
    p.does(Event::Pointer(at));
    p.does(Event::Press(Button::Left));
    p.does(Event::Release(Button::Left));
    p.wait(0.05);
    assert_eq!(p.app.why_not(Command::Turn), Some("Select something first"));
    assert!(p.app.in_window(), "the menu stays, with the reason in it");
    // Every line can be reached.
    for &c in Command::ALL {
        let is_there = p.app.place_of_line(Does::Run(c)).is_some();
        assert_eq!(is_there, !Job::File.groups().contains(&c.group()), "{c:?}");
    }
    // Who types looks for a tool by its name.
    p.presses(Key::Letter('r'));
    p.types("r");
    p.wait(0.05);
    assert!(p.app.palette.is_some());
}

/// Each name in the guide for people with plugins finds the tool that stands beside it, and so does each name we know.
#[test]
fn a_plugin_is_found_by_its_name() {
    let (mut p, dir) = Person::with_schematic("plugins");
    p.wait(0.1);
    let guide = include_str!("../../../../docs/guide/plugins.md");
    let rows = guide.lines().filter_map(|l| l.strip_prefix("| ")?.split_once(" | **")).filter_map(|(names, rest)| Some((names, rest.split_once("**")?.0)));
    let tool = |name: &str| Command::ALL.iter().copied().find(|c| c.name().trim_end_matches('…') == name);
    let told = rows.flat_map(|(names, name)| names.split(", ").map(move |n| (n, tool(name).unwrap_or_else(|| panic!("no tool is called {name}")))));
    let known = ecad_app::origin::Word::plugins().map(|w| (w.word, w.command));
    let (mut count, mut wrong) = (0, Vec::new());
    for (name, wanted) in told.chain(known) {
        count += 1;
        let rank = rank(&p, name, wanted);
        if rank != Some(1) {
            wrong.push((name, wanted, rank));
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
    assert!(wrong.is_empty() && count > 120, "{count} {wrong:#?}");
}
