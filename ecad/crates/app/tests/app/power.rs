//! Boards under power, with their warmth drawn on them.

use crate::person::Person;
use ecad_app::app::Command;
use ecad_app::document::Document;
use ecad_app::input::{Button, Event, Key};
use ecad_app::power::View;
use ecad_bench::Change;
use ecad_board::Board;
use ecad_render3d::glam::{Vec2, vec3};

/// Wide tracks from a connector at the left to a resistor of 25 ohms at the right.
fn board(value: &str, supply: &str) -> Board {
    let part = |lib: &str, name: &str, value: &str, x: f64, nets: [&str; 2]| {
        let pad = |n: usize, y: f64| {
            format!(
                r#"(pad "{n}" smd rect (at 0 {y}) (size 2 2) (layers "F.Cu" "F.Mask") (net "{}") (pinfunction "{n}") (pintype "passive"))"#,
                nets[n - 1]
            )
        };
        format!(
            r#"(footprint "{lib}" (layer "F.Cu") (at {x} 10) (property "Reference" "{name}" (at 0 0) (layer "F.SilkS"))
            (property "Value" "{value}" (at 0 0) (layer "F.Fab")) {}{})"#,
            pad(1, -1.5),
            pad(2, 1.5)
        )
    };
    let track = |y: f64, net: &str| {
        format!(r#"(segment (start 5 {y}) (end 35 {y}) (width 1) (layer "F.Cu") (net "{net}"))"#)
    };
    let text = format!(
        r#"(kicad_pcb (version 20260206) (generator "test") (general (thickness 1.6))
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 40 20) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts"))
        {}{}{}{})"#,
        part("Connector_JST:JST_XH_1x02", "J1", value, 5.0, [supply, "GND"]),
        part("Resistor_SMD:R_2512", "R1", "25", 35.0, [supply, "GND"]),
        track(8.5, supply),
        track(11.5, "GND"),
    );
    Board::parse(text).unwrap()
}

impl Person {
    /// Until what is shown belongs to the board as it is.
    fn waits_for_power(&mut self) {
        for _ in crate::person::patience() {
            self.wait(0.01);
            if !self.app.power.is_busy() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("the board is never done");
    }

    fn presses_at(&mut self, at: [f64; 2]) {
        self.does(Event::Pointer(at));
        self.does(Event::Press(Button::Left));
        self.does(Event::Release(Button::Left));
    }
}

#[test]
fn a_board_under_power_shows_how_warm_it_is() {
    let mut p = Person::at(Document::new("a.kicad_pcb".into(), board("Power", "+5V")));
    assert!(p.app.power.report().is_none());
    p.presses(Key::F(10));
    p.waits_for_power();
    p.wait(1.0);
    let report = p.app.power.report().expect("it has a supply");
    let hot = report.hot[0];
    assert!((hot.most - 1.0).abs() < 0.02 && hot.celsius > 60.0, "{hot:?}");
    assert_eq!(p.doc().board.footprints[hot.part as usize].reference(), "R1");
    // Its size is made for 1 W, which is just what it gets.
    let hardest = report.strains[0];
    assert!(hardest.part == hot.part && (0.97..1.02).contains(&hardest.share()), "{hardest:?}");
    // It is warmer at the resistor than at the connector, and the pointer tells.
    p.points(35.0, 10.0);
    let near = p.app.warmth_here().unwrap();
    p.points(5.0, 10.0);
    let far = p.app.warmth_here().unwrap();
    assert!(near > far + 5.0 && far > 25.0, "{near} {far}");
    p.points(-3.0, 10.0);
    assert!(p.app.warmth_here().is_none());

    // A change is followed: without the resistor nothing gets warm.
    p.clicks(35.0, 8.5);
    p.presses(Key::Escape);
    p.clicks(35.0, 10.2);
    assert!(p.has().iter().any(|h| h.contains("R1")), "{:?}", p.has());
    p.presses(Key::Delete);
    p.waits_for_power();
    assert!(p.app.power.report().is_none_or(|r| r.hot.is_empty()));

    p.presses(Key::F(10));
    p.points(35.0, 10.0);
    assert!(p.app.warmth_here().is_none());
}

#[test]
fn a_guessed_voltage_can_be_typed_over() {
    // The name says nothing about the voltage.
    let mut p = Person::at(Document::new("a.kicad_pcb".into(), board("Power", "VIN")));
    p.presses(Key::F(10));
    p.waits_for_power();
    p.wait(1.0);
    let fed = p.app.power.report().expect("it has a supply").fed[0];
    assert!(fed.is_guess);
    let field = p.app.power.place_of_volts("VIN").expect("the voltage is listed");
    p.presses_at(field);
    // Letters are no commands now.
    p.types("10V");
    p.presses(Key::Letter('d'));
    p.presses(Key::Backspace);
    p.presses(Key::Enter);
    p.waits_for_power();
    let report = p.app.power.report().unwrap();
    assert!(!report.fed[0].is_guess && report.fed[0].volts == 10.0, "{:?}", report.fed);
    assert!((report.hot[0].most - 4.0).abs() < 0.1, "{:?}", report.hot);
    // An empty field takes it back.
    p.wait(0.5);
    p.presses_at(p.app.power.place_of_volts("VIN").unwrap());
    p.presses(Key::Backspace);
    p.presses(Key::Enter);
    p.waits_for_power();
    assert_eq!(p.app.power.report().unwrap().fed[0], fed);
}

#[test]
fn a_board_without_a_supply_says_so() {
    let mut p = Person::at(Document::new("a.kicad_pcb".into(), board("Sensor", "/A")));
    p.presses(Key::F(10));
    p.waits_for_power();
    assert!(p.app.power.trouble().is_some_and(|t| t.contains("no supply")));
}

#[test]
fn supplies_are_shown_over_time() {
    let mut p = Person::at(Document::new("a.kicad_pcb".into(), board("Power", "+5V")));
    p.presses(Key::F(10));
    p.waits_for_power();
    p.wait(1.0);
    let report = p.app.power.report().expect("it has a supply");
    let story = report.story.as_ref().expect("it comes up");
    // The cable loses some of it.
    let last = story.courses[0].volts.last().copied().unwrap();
    assert!((4.9..5.0).contains(&last), "{last}");
    let watched = |p: &Person| p.app.power.watched(p.doc()).unwrap();
    assert_eq!(watched(&p), "+5V");
    // A click closes it and picks the net, and another one opens it again.
    for wanted in ["", "+5V"] {
        p.presses_at(p.app.power.place_of_supply("+5V").expect("it is in the list"));
        p.wait(0.5);
        assert_eq!(watched(&p), wanted);
    }
}

/// A chip beside its capacitor, far from where the power comes in.
fn quiet_board() -> Board {
    let pads = |nets: [&str; 2], kind: &str| {
        let pad = |n: usize, y: f64| {
            format!(
                r#"(pad "{n}" smd rect (at 0 {y}) (size 1 1) (layers "F.Cu" "F.Mask") (net "{}") (pinfunction "{}") (pintype "{kind}"))"#,
                nets[n - 1],
                ["VDD", "GND"][n - 1]
            )
        };
        pad(1, -1.5) + &pad(2, 1.5)
    };
    let part = |lib: &str, name: &str, value: &str, x: f64, kind: &str| {
        format!(
            r#"(footprint "{lib}" (layer "F.Cu") (at {x} 10) (property "Reference" "{name}" (at 0 0) (layer "F.SilkS"))
            (property "Value" "{value}" (at 0 0) (layer "F.Fab")) {})"#,
            pads(["+5V", "GND"], kind)
        )
    };
    let track = |y: f64, net: &str| {
        format!(r#"(segment (start 5 {y}) (end 35 {y}) (width 0.3) (layer "F.Cu") (net "{net}"))"#)
    };
    let corners = "(xy 1 1) (xy 39 1) (xy 39 19) (xy 1 19)";
    let ground = format!(
        r#"(zone (net "GND") (layer "B.Cu") (hatch edge 0.5) (connect_pads (clearance 0.2)) (min_thickness 0.2)
        (fill yes (thermal_gap 0.2) (thermal_bridge_width 0.3))
        (polygon (pts {corners})) (filled_polygon (layer "B.Cu") (pts {corners})))"#
    );
    let text = format!(
        r#"(kicad_pcb (version 20260206) (generator "test") (general (thickness 1.6))
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 40 20) (stroke (width 0.1) (type solid)) (fill none) (layer "Edge.Cuts"))
        {}{}{}{}{}{ground})"#,
        part("Connector_JST:JST_XH_1x02", "J1", "Power", 5.0, "passive"),
        part("Capacitor_SMD:C_0603", "C1", "1uF", 33.0, "passive"),
        part("Package_SO:SOIC-8", "U1", "STM32F405RGT6", 35.0, "power_in"),
        track(8.5, "+5V"),
        track(11.5, "GND"),
    );
    Board::parse(text).unwrap()
}

#[test]
fn a_supply_shows_how_quiet_it_is() {
    let mut p = Person::at(Document::new("a.kicad_pcb".into(), quiet_board()));
    p.presses(Key::F(10));
    p.waits_for_power();
    p.wait(1.0);
    let report = p.app.power.report().expect("it has a supply");
    let own = &report.noise.supplies[0];
    assert_eq!(p.doc().board.footprints[own.chips[0].part as usize].reference(), "U1");
    assert_eq!(p.app.power.watched(p.doc()).as_deref(), Some("+5V"));
    // Long tracks and one small capacitor: it is never quieter than some milliohms.
    let worst = own.chips[0].worst;
    assert!((0.05..50.0).contains(&worst.1), "{worst:?}");
    // It is drawn for the part that is selected, too.
    p.clicks(35.0, 8.5);
    p.wait(0.5);
    assert_eq!(p.app.power.watched(p.doc()).as_deref(), Some("+5V"));
}

/// A chip that wants more than its capacitor has: the list says so, and a button changes the value.
#[test]
fn a_supply_that_is_not_quiet_is_repaired() {
    let text = quiet_board().doc.write(Default::default()).replace("\"1uF\"", "\"100nF 16V\"");
    let mut p = Person::at(Document::new("a.kicad_pcb".into(), Board::parse(text).unwrap()));
    p.presses(Key::F(10));
    p.waits_for_power();
    p.wait(1.0);
    let own = &p.app.power.report().unwrap().noise.supplies[0];
    assert!(own.chips[0].is_over(), "{own:?}");
    let cure = own.cure.clone().expect("another capacitor helps");
    assert!(matches!(cure.changes[..], [Change::Value { .. }]), "{cure:?}");
    let before = cure.before;
    // It stands below the plots, so one scrolls down until it is there.
    p.does(Event::Pointer(p.app.power.place_of_supply("+5V").expect("it is in the list")));
    for _ in 0..20 {
        if p.app.place_of_button("change values").is_none() {
            p.does(Event::Wheel(-1.0));
            p.wait(0.5);
        }
    }
    let place = p.app.place_of_button("change values").expect("values can be changed");
    p.presses_at(place);
    p.waits_for_power();
    p.wait(1.0);
    let value = p.doc().board.footprints[1].value();
    assert!(value.ends_with("uF 16V"), "{value}");
    let own = &p.app.power.report().unwrap().noise.supplies[0];
    let now = own.chips[0].worst.1 / own.chips[0].wanted;
    assert!(now < before, "{now} after {before}");
}

#[test]
fn the_lost_voltage_is_shown_along_the_copper() {
    let mut p = Person::at(Document::new("a.kicad_pcb".into(), board("Power", "+5V")));
    p.presses(Key::F(10));
    p.waits_for_power();
    p.wait(1.0);
    assert!(p.app.loss_here().is_none());
    p.presses_at(p.app.power.place_of_view().expect("it can be switched"));
    p.wait(0.2);
    assert_eq!(p.app.power.view(), View::Lost);
    // 0.2 A through 30 mm of copper of 35 µm, 1 mm wide: 0.2 · 1.72e-8 · 0.03 / 3.5e-8 V are 2.9 mV, and a
    // little more or less at the pads and as it is warmer than 20 °C.
    let mut lost = |x: f64, y: f64| {
        p.points(x, y);
        p.app.loss_here()
    };
    let (near, far) = (lost(6.0, 8.5).unwrap().unwrap(), lost(34.0, 8.5).unwrap().unwrap());
    assert!((0.0..0.0004).contains(&near) && (0.0026..0.0036).contains(&far), "{near} {far}");
    let half = lost(20.0, 8.5).unwrap().unwrap();
    assert!((half - (near + far) / 2.0).abs() < 0.03 * far, "{half}");
    // No copper, and the copper of another net.
    assert_eq!((lost(20.0, 15.0), lost(20.0, 11.5)), (None, None));

    // The ground is another one of the list.
    let ground = p.app.power.place_of_loss("GND").expect("the ground carries it back");
    p.presses_at(ground);
    p.wait(0.2);
    p.points(20.0, 11.5);
    assert!(p.app.loss_here().flatten().is_some_and(|v| (0.001..0.002).contains(&v)), "{:?}", p.app.loss_here());
    p.points(20.0, 8.5);
    assert_eq!(p.app.loss_here(), None);

    // Closing the list takes it off the board.
    p.presses(Key::F(10));
    p.points(20.0, 11.5);
    assert_eq!(p.app.loss_here(), None);
}

#[test]
fn the_board_in_3d_tells_how_warm_it_is() {
    let mut p = Person::at(Document::new("a.kicad_pcb".into(), board("Power", "+5V")));
    p.presses(Key::F(10));
    p.waits_for_power();
    p.points(-10.0, -10.0);
    p.app.run(Command::Space);
    p.app.run(Command::Front);
    p.wait(2.0);
    let report = p.app.power.report().unwrap();
    let hot = report.hot[0];
    assert_eq!(report.inside[hot.part as usize], Some(hot.celsius));
    // Where something is seen from above, with the middle of the board at 20, 10.
    let mut felt = |x: f32, y: f32| {
        let size = Vec2::new(1200.0, 800.0);
        let s = p.app.depth.camera.clip(size, Vec2::ZERO).project_point3(vec3(x - 20.0, 10.0 - y, 0.8));
        let at = [(s.x + 1.0) / 2.0 * size.x, (1.0 - s.y) / 2.0 * size.y].map(f64::from);
        p.does(Event::Pointer(at));
        p.app.felt_in_space()
    };
    let (celsius, words) = felt(35.0, 10.0).expect("the resistor is there");
    assert!((celsius.unwrap() - hot.celsius).abs() < 1e-9 && words.starts_with("R1: ") && words.ends_with(" inside"), "{words}");
    let (board, words) = felt(20.0, 16.0).expect("the board is there");
    assert!((25.0..hot.celsius).contains(&board.unwrap()) && words.ends_with(" here"), "{words}");
    assert_eq!(felt(20.0, 40.0), None);

    // What it loses is told there, too.
    p.presses_at(p.app.power.place_of_view().unwrap());
    p.wait(0.2);
    let size = Vec2::new(1200.0, 800.0);
    let s = p.app.depth.camera.clip(size, Vec2::ZERO).project_point3(vec3(0.0, 1.5, 0.8));
    p.does(Event::Pointer([(s.x + 1.0) / 2.0 * size.x, (1.0 - s.y) / 2.0 * size.y].map(f64::from)));
    let (volts, words) = p.app.felt_in_space().expect("a track is there");
    assert!((0.001..0.002).contains(&volts.unwrap()) && words.ends_with(" lost here"), "{words}");
    p.presses(Key::F(10));
    assert_eq!(p.app.felt_in_space(), None);
}
