//! What ages, and when, in the window: what one types there is kept in the part.

use crate::person::Person;
use ecad_app::app::{Command, Request};
use ecad_app::document::{Document, Target};
use ecad_app::input::{Button, Event, Key, Mods};
use ecad_app::ui::id;
use ecad_bench::{Until, Wears};
use ecad_board::Board;

fn part(lib: &str, name: &str, value: &str, [x, y]: [f64; 2], nets: &[&str]) -> String {
    let pad = |(i, net): (usize, &&str)| {
        let x = 3.0 * i as f64;
        let n = i + 1;
        format!(r#"(pad "{n}" smd rect (at {x} 0) (size 2 2) (layers "F.Cu" "F.Mask") (net "{net}") (pinfunction "{n}") (pintype "passive"))"#)
    };
    let pads: String = nets.iter().enumerate().map(pad).collect();
    format!(
        r#"(footprint "{lib}" (layer "F.Cu") (at {x} {y}) (property "Reference" "{name}" (at 0 0) (layer "F.SilkS"))
        (property "Value" "{value}" (at 0 0) (layer "F.Fab")) {pads})"#
    )
}

/// A button switches a relay, which switches a heater of 100 Ω. A fan turns all the time.
fn board() -> Board {
    let parts = [
        part("Connector_BarrelJack:BarrelJack", "J1", "12V", [5.0, 5.0], &["+12V", "GND"]),
        part("Button_Switch_SMD:SW_Push", "SW1", "Push", [20.0, 5.0], &["+12V", "/COIL"]),
        part("Relay_THT:Relay_SPDT", "K1", "G5LE-1 DC12", [35.0, 5.0], &["+12V", "/COIL", "/WORK", "/REST", "GND"]),
        part("Resistor_SMD:R_2512", "R1", "100", [5.0, 20.0], &["/WORK", "GND"]),
        part("Connector_JST:JST_XH_1x02", "J2", "Fan 4414H", [20.0, 20.0], &["+12V", "GND"]),
    ];
    let text = format!(
        r#"(kicad_pcb (version 20260206) (generator "test") (general (thickness 1.6))
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 60 25) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts"))
        {})"#,
        parts.concat()
    );
    Board::parse(text).unwrap()
}

impl Person {
    fn waits_for_ages(&mut self) {
        for _ in crate::person::patience() {
            self.wait(0.01);
            if !self.app.ages.is_busy() {
                return self.wait(0.5);
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("the list is never worked out");
    }

    /// How long a part lasts. None if it is not known.
    fn lasts(&self, name: &str) -> Option<Until> {
        let ages = self.app.ages.ages().expect("a list");
        let age = ages.all.iter().find(|a| ages.name(a.part) == name).unwrap_or_else(|| panic!("no {name} in the list"));
        age.until(self.app.ages.habits()).map(|[normal, _]| normal)
    }

    /// Clicks a row or a field, which may have to be brought into view first.
    fn finds_age(&mut self, name: impl std::hash::Hash) {
        let name = id(name);
        self.wait(0.05);
        let at = self.app.ui.place(name).expect("its place");
        self.app.ui.scroll_by("what ages", at.y - 300.0);
        self.wait(1.0);
        let at = self.app.ui.place(name).expect("its place");
        self.clicks_at(f64::from(at.x) + 30.0, f64::from(at.y + at.h / 2.0));
    }

    fn says_of(&self, part: &str, field: &str) -> Option<&str> {
        self.doc().board.footprints.iter().find(|f| f.reference() == part)?.field(field)
    }
}

fn person() -> Person {
    let mut p = Person::at(Document::new("a.kicad_pcb".into(), board()));
    p.does(Event::Mods(Mods { alt: true, ..Default::default() }));
    p.presses(Key::Letter('a'));
    p.does(Event::Mods(Default::default()));
    p.waits_for_ages();
    p
}

#[test]
fn what_a_data_sheet_says_is_typed_where_it_is_missing() {
    let mut p = person();
    assert!(matches!(p.lasts("J2"), Some(Until::Years(years, _)) if (6.0..7.0).contains(&years)), "{:?}", p.lasts("J2"));
    assert_eq!(p.lasts("K1"), None);
    p.finds_age(("age", "K1"));
    p.wait(0.5);
    assert_eq!(p.app.ages.picked(), Some("K1"));
    let relay = p.doc().board.footprints.iter().position(|f| f.reference() == "K1").unwrap() as u32;
    assert_eq!(p.doc().selection, [Target::Part(relay)]);
    // Letters go into the field, and are no commands.
    p.finds_age(("age field", "Made for K1"));
    p.types("100000");
    p.presses(Key::Enter);
    p.wait(0.2);
    assert_eq!(p.says_of("K1", "Life"), None, "without the amperes it says nothing");
    p.types(" at 10 A");
    p.presses(Key::Enter);
    p.waits_for_ages();
    assert_eq!(p.says_of("K1", "Life"), Some("100000 at 10 A"));
    let Some(Until::Times(times)) = p.lasts("K1") else { panic!("{:?}", p.lasts("K1")) };
    assert!(times > 100_000.0, "{times}: it switches far less");
    // How often it is used makes years of it.
    p.finds_age(("age field", "How often K1"));
    p.types("500 a day");
    p.presses(Key::Enter);
    p.waits_for_ages();
    assert_eq!(p.says_of("K1", "Used"), Some("500 a day"));
    assert!(matches!(p.lasts("K1"), Some(Until::Years(years, _)) if (years * 365.25 * 500.0 / times - 1.0).abs() < 1e-6));
    // Both can be taken back.
    p.command('z');
    p.command('z');
    p.waits_for_ages();
    assert_eq!((p.says_of("K1", "Life"), p.lasts("K1")), (None, None));
}

#[test]
fn fewer_hours_a_day_make_it_last_longer() {
    let mut p = person();
    let years = |p: &Person| match p.lasts("J2") {
        Some(Until::Years(years, _)) => years,
        other => panic!("{other:?}"),
    };
    let before = years(&p);
    p.finds_age(("age field", "On for"));
    p.command('a');
    p.types("12");
    p.presses(Key::Enter);
    p.wait(0.2);
    assert!((years(&p) / before - 2.0).abs() < 1e-6 && !p.app.ages.is_busy(), "at once, and twice as long");
    // More hours than a day has are no answer.
    p.finds_age(("age field", "On for"));
    p.command('a');
    p.types("30");
    p.presses(Key::Enter);
    p.presses(Key::Escape);
    assert_eq!(p.app.ages.habits().hours, 12.0);
}

#[test]
fn the_running_board_says_how_often() {
    let mut p = person();
    p.presses(Key::F(11));
    let waits = |p: &mut Person, what: &dyn Fn(&Person) -> bool| {
        for _ in crate::person::patience() {
            p.wait(0.01);
            if what(p) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("it never happens: {:?}", p.app.live.shown());
    };
    waits(&mut p, &|p| p.app.live.is_on());
    p.wait(1.0);
    for k in 1..=2 {
        p.points(21.5, 5.0);
        p.does(Event::Press(Button::Left));
        waits(&mut p, &|p| p.app.live.shown().worn.iter().any(|w| w.count == k));
        let now = p.app.live.shown().time;
        p.does(Event::Release(Button::Left));
        waits(&mut p, &|p| p.app.live.shown().time > now + 0.1);
    }
    waits(&mut p, &|p| p.app.live.shown().time > 2.5);
    p.app.run(Command::Ages);
    p.waits_for_ages();
    assert_eq!(p.app.beside(), [Command::Ages]);
    p.finds_age(("age", "K1"));
    p.wait(0.5);
    p.clicks_button("take counted");
    p.waits_for_ages();
    let used = p.says_of("K1", "Used").expect("it is written down").to_owned();
    let an_hour: f64 = used.trim_end_matches(" an hour").parse().unwrap();
    // Twice in 2.5 seconds or a little more.
    assert!((80.0..=2_900.0).contains(&an_hour), "{used}");
}

#[test]
fn the_list_goes_into_a_file_and_power_leads_here() {
    let mut p = person();
    p.clicks_button("save ages");
    p.wait(0.2);
    assert!(p.app.requests.iter().any(|r| matches!(r, Request::NameAges(name) if name == "a")));
    let file = std::env::temp_dir().join(format!("ages-{}", std::process::id()));
    p.does(Event::SaveAges(file.clone()));
    let file = file.with_extension("csv");
    let words = std::fs::read_to_string(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    assert!(words.contains("\"J2\"") && words.contains("not known"), "{words}");
    assert!(p.app.ages.ages().unwrap().all.iter().any(|a| a.wears == Wears::Fan));
    p.presses(Key::F(10));
    while p.app.power.is_busy() {
        p.wait(0.01);
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    p.wait(0.5);
    let at = p.app.place_of_button("what else ages");
    if at.is_none() {
        p.app.ui.scroll_by("power", 400.0);
        p.wait(1.0);
    }
    p.clicks_button("what else ages");
    p.wait(0.5);
    assert_eq!(p.app.beside(), [Command::Ages]);
}
