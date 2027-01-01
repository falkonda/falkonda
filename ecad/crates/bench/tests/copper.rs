//! What tracks take away from a supply, on a board small enough to work it out by hand.

mod common;

use common::{board, part};
use ecad_bench::{Bench, Losses, Mostly, Report, Settings, Work};
use ecad_board::{Board, Layer, NetId};
use ecad_heat::Body;
use ecad_intent::Intent;
use ecad_roles::{PadRef, Roles};
use ecad_rules::{NoShapes, Rules};

/// Copper at 45 °C, 35 µm thick, in ohms for a millimetre that is a millimetre wide.
const SQUARE: f64 = 1.724e-5 * (1.0 + 0.00393 * 25.0) / 0.035;

fn track(net: &str, a: (f64, f64), b: (f64, f64), width: f64) -> String {
    format!(
        r#"(segment (start {} {}) (end {} {}) (width {width}) (layer "F.Cu") (net "{net}"))"#,
        a.0, a.1, b.0, b.1
    )
}

/// USB feeds a regulator 40 mm away, that feeds a processor 60 mm further on.
fn line(copper: &[String]) -> Board {
    let at = |text: String, x: f64| text.replace("(at 10 10)", &format!("(at {x} 0)"));
    let mut parts = vec![
        at(
            part(
                "Connector_USB:USB_C",
                "J1",
                "USB_C",
                &[("A4", "+5V", "VBUS", "passive"), ("A1", "GND", "GND", "passive")],
            ),
            0.0,
        ),
        at(
            part(
                "Package_TO_SOT_SMD:SOT-223-3",
                "U2",
                "AMS1117-3.3",
                &[
                    ("1", "GND", "GND", "power_in"),
                    ("2", "+3V3", "VO", "power_out"),
                    ("3", "+5V", "VI", "power_in"),
                ],
            ),
            40.0,
        ),
        at(
            part(
                "RF_Module:ESP32-WROOM-32",
                "U1",
                "ESP32-WROOM-32",
                &[("1", "GND", "GND", "power_in"), ("2", "+3V3", "VDD", "power_in")],
            ),
            100.0,
        ),
    ];
    parts.extend_from_slice(copper);
    board(&parts)
}

/// Around the other pads: all supplies above, ground below.
fn tracks(width: f64) -> Vec<String> {
    let way = |net: &str, from: f64, to: f64, y: f64| {
        [
            track(net, (from, 0.0), (from, y), width),
            track(net, (from, y), (to, y), width),
            track(net, (to, y), (to, 0.0), width),
        ]
    };
    [
        way("+5V", 0.0, 42.0, -3.0),
        way("+3V3", 41.0, 101.0, 2.0),
        way("GND", 1.0, 40.0, 4.0),
        way("GND", 40.0, 100.0, 4.0),
    ]
    .concat()
}

fn bench<T>(board: &Board, amps: f64, f: impl FnOnce(&Bench) -> T) -> T {
    let roles = Roles::of(board);
    let intent = Intent::of(board, &roles, &Rules::load(board, &NoShapes));
    let part = roles.parts.iter().position(|p| p.reference == "U1").unwrap() as u32;
    let settings = Settings { parts: vec![(part, amps)], ..Settings::default() };
    f(&Bench::new(board, &roles, &intent, &settings))
}

fn net(board: &Board, name: &str) -> NetId {
    NetId(board.nets.iter().position(|n| n == name).unwrap() as u32)
}

fn near(a: f64, b: f64, part: f64) {
    assert!((a - b).abs() <= part * b.abs(), "{a} is not near {b}");
}

#[test]
fn tracks_take_their_part() {
    let board = line(&tracks(0.5));
    bench(&board, 0.4, |b| {
        let (state, losses) = b.run_in_copper(&mut b.copper(), Work::Normal).unwrap();
        assert!(losses.unfilled.is_empty());
        let way = |name: &str| losses.ways.iter().find(|w| w.net == net(&board, name)).unwrap();
        // 60 mm along, 2 mm up and down, and a corner counts about half.
        let squares = (60.0 + 2.0 * 2.0 - 0.5) / 0.5;
        let supply = way("+3V3");
        assert_eq!((supply.from, supply.to.len()), (1, 1));
        assert_eq!(supply.to[0].part, 2);
        let amps = supply.to[0].amps;
        near(amps, 0.4, 0.01);
        near(supply.to[0].volts, -amps * squares * SQUARE, 0.03);
        near(supply.watts, amps * amps * squares * SQUARE, 0.03);
        let Mostly::Tracks { width, .. } = supply.mostly else { panic!("{:?}", supply.mostly) };
        near(width, 0.5, 1e-9);
        // The current of the processor flows back to the connector past the regulator.
        let ground = way("GND");
        assert_eq!(ground.from, 0);
        assert_eq!(ground.to[0].part, 2);
        let back = (39.0 + 60.0 + 2.0 * 4.0 - 0.5) / 0.5;
        near(ground.to[0].volts, amps * back * SQUARE, 0.04);
        // The regulator keeps its voltage, but itself gets less.
        near(state.volts[net(&board, "+3V3").0 as usize], 3.3, 0.02);
        near(way("+5V").to[0].volts, -amps * (42.0 + 2.0 * 3.0 - 0.5) / 0.5 * SQUARE, 0.03);
    });
}

#[test]
fn a_short_is_shown_and_not_an_error() {
    // Both resistors that choose an address are fitted, as on boards of other people.
    let short = part("Resistor_SMD:R_0805", "R1", "0R", &[("1", "+5V", "", "passive"), ("2", "GND", "", "passive")]);
    let mut all = tracks(0.1);
    all.extend([
        short.replace("(at 10 10)", "(at 20 0)"),
        track("+5V", (20.0, 0.0), (20.0, -3.0), 0.1),
        track("GND", (21.0, 0.0), (21.0, 4.0), 0.1),
    ]);
    let board = line(&all);
    bench(&board, 0.4, |b| {
        let (state, losses) = b.run_in_copper(&mut b.copper(), Work::Normal).unwrap();
        let left = state.volts[net(&board, "+5V").0 as usize];
        // At the end of the tracks both sides of the short meet: together they take all there is, and not more.
        let lost = |name: &str| {
            let way = losses.ways.iter().find(|w| w.net == net(&board, name)).unwrap();
            way.to.iter().find(|t| t.part as usize == board.footprints.len() - 1).unwrap().volts.abs()
        };
        near(lost("+5V") + lost("GND"), left, 0.05);
    });
}

#[test]
fn thin_tracks_starve_a_part() {
    // The regulator needs 1.1 V more than it makes.
    let board = line(&tracks(0.1));
    bench(&board, 1.6, |b| {
        let plain = b.run(Work::Normal).unwrap();
        let (state, _) = b.run_in_copper(&mut b.copper(), Work::Normal).unwrap();
        // Between the output and the ground of the regulator.
        let [ground, output] = [0, 1].map(|pad| PadRef { part: 1, pad });
        let [full, less] = [plain, state].map(|s| s.at(b, output) - s.at(b, ground));
        assert!(full > 3.29, "{full}");
        // Only 5 V less 1.1 V arrive, less what both tracks to it take.
        assert!((3.0..3.2).contains(&less), "{less}");
    });
}

#[test]
fn missing_tracks_are_named() {
    let mut copper = tracks(0.5);
    copper.remove(4);
    let board = line(&copper);
    bench(&board, 0.4, |b| {
        let (_, losses) = b.run_in_copper(&mut b.copper(), Work::Normal).unwrap();
        let way = losses.ways.iter().find(|w| w.net == net(&board, "+3V3")).unwrap();
        assert_eq!(way.apart, [2]);
        assert!(way.to.is_empty());
    });
}

#[test]
fn warm_copper_loses_more() {
    let board = line(&tracks(0.5));
    bench(&board, 0.5, |b| {
        let body = Body::new(&board).unwrap();
        let mut copper = b.copper();
        let (cool, before) = b.run_in_copper(&mut copper, Work::Most).unwrap();
        let (warm, after, warmth) = b.run_warm(&mut copper, &body, Work::Most).unwrap();
        // All that parts and copper lose warms the board.
        near(warmth.watts, warm.watts.iter().sum::<f64>() + lost(&after), 0.01);
        // +5V ends at the regulator. Its copper is as warm as the board there, not 45 °C.
        let volts = |l: &Losses| {
            let way = l.ways.iter().find(|w| w.net == net(&board, "+5V")).unwrap();
            way.to[0].volts / way.amps
        };
        let more = volts(&after) / volts(&before);
        let celsius = (more * (1.0 + 0.00393 * 25.0) - 1.0) / 0.00393 + 20.0;
        let warmest = warmth.warmest(&body, Layer::F_CU).unwrap().1;
        assert!(celsius > 25.0 && celsius < warmest, "{celsius} {warmest}");
        assert!((celsius - 45.0).abs() > 1.0);
        assert!(cool.celsius.is_empty() && warm.celsius.len() == 3);
    });
}

fn lost(losses: &Losses) -> f64 {
    losses.ways.iter().map(|w| w.watts).sum()
}

#[test]
fn a_report_has_all_of_it() {
    let r = Report::of(line(&tracks(0.5)), None, &Settings::default()).unwrap();
    // The connector brings 5 V, and the regulator and the processor get warm.
    assert_eq!((r.fed.len(), r.fed[0].part, r.fed[0].volts), (1, Some(0), 5.0));
    assert_eq!(r.hot.len(), 2);
    assert!(r.hot.windows(2).all(|w| w[0].celsius >= w[1].celsius));
    near(r.watts, r.fed[0].volts * r.fed[0].amps, 0.03);
    // +5V carries the most, and both lose something on the way.
    assert_eq!(r.rails.len(), 2);
    assert!(r.rails.iter().all(|s| s.most >= s.amps && s.lost.is_some_and(|l| l.0 > 0.0)));
    assert!(r.scale.0 == 25.0 && r.scale.1 > 26.0);
    // Without an outline, or without a supply, there is nothing to tell.
    assert!(Report::of(common::board(&[]), None, &Settings::default()).is_err());
}

/// A strip of copper loses its current times its resistance: that of copper, times its length, divided by
/// its width and thickness.
#[test]
fn a_strip_loses_what_a_hand_calculation_says() {
    let board = line(&tracks(1.0));
    bench(&board, 0.8, |b| {
        let mut copper = b.copper();
        let (state, losses) = b.run_in_copper(&mut copper, Work::Normal).unwrap();
        let all = b.lost(&copper, &state, &losses);
        let of = |name: &str| all.iter().find(|l| l.net == net(&board, name)).unwrap();
        let (supply, ground) = (of("+3V3"), of("GND"));
        let front = [Layer::F_CU];
        let at = |l: &ecad_bench::Lost, x: f64, y: f64| {
            let mm = |v: f64| (v * 1e6) as i32;
            l.at(ecad_geom::pt(mm(x), mm(y)), &front)
        };
        let ohms = |mm: f64| mm / 1.0 * SQUARE;
        let amps = supply.to[0].amps;
        // Between two places on the straight part, 50 mm from each other, and everywhere in between.
        let first = at(supply, 45.0, 2.0).unwrap().unwrap();
        for x in 1..=50 {
            let more = at(supply, 45.0 + f64::from(x), 2.0).unwrap().unwrap() - first;
            assert!((more - amps * ohms(f64::from(x))).abs() < 0.002 * amps * ohms(50.0), "{x} mm: {more}");
        }
        // As far as the edge of the track, and nothing beside it.
        assert!(at(supply, 70.0, 2.49).is_some() && at(supply, 70.0, 2.52).is_none());
        // The most is what the table says of the part at its end.
        near(supply.most, -supply.to[0].volts, 0.01);
        near(supply.volts, 3.3, 0.02);
        // The voltage of the ground grows on the way to the processor.
        let more = at(ground, 90.0, 4.0).unwrap().unwrap() - at(ground, 50.0, 4.0).unwrap().unwrap();
        near(more, amps * ohms(40.0), 0.005);
        assert_eq!(ground.volts, 0.0);

        // The picture has the darkest colour where it comes from and the lightest at its end.
        let (area, picture) = supply.paint(&front, supply.area(), 600);
        let dot = |x: f64, y: f64| -> [u8; 4] {
            let part = |v: f64, from: i32, to: i32, n: usize| {
                ((v * 1e6 - f64::from(from)) / (f64::from(to) - f64::from(from)) * n as f64) as usize
            };
            let x = part(x, area.min.x, area.max.x, picture.width);
            let y = part(y, area.min.y, area.max.y, picture.height);
            picture.dots[4 * (y * picture.width + x)..][..4].try_into().unwrap()
        };
        let light = |d: [u8; 4]| d[..3].iter().map(|v| u32::from(*v)).sum::<u32>();
        let along = [42.0, 60.0, 80.0, 100.0].map(|x| dot(x, 2.0));
        assert!(along.iter().all(|d| d[3] == 255) && along.windows(2).all(|w| light(w[0]) < light(w[1])));
        assert_eq!(dot(70.0, 0.5)[3], 0);
    });
}

#[test]
fn copper_without_a_way_has_no_number() {
    let mut copper = tracks(0.5);
    // A piece of the supply that nothing joins to it.
    copper.push(track("+3V3", (60.0, 10.0), (70.0, 10.0), 0.5));
    let board = line(&copper);
    bench(&board, 0.4, |b| {
        let mut copper = b.copper();
        let (state, losses) = b.run_in_copper(&mut copper, Work::Normal).unwrap();
        let all = b.lost(&copper, &state, &losses);
        let own = all.iter().find(|l| l.net == net(&board, "+3V3")).unwrap();
        assert_eq!(own.at(ecad_geom::pt(65_000_000, 10_000_000), &[Layer::F_CU]), Some(None));
        near(own.most, -own.to[0].volts, 0.02);
    });
}
