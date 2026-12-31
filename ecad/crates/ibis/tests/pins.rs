//! A made-up chip, written like the files of makers: what is read, and whether its pins do what its tables say.

use ecad_ibis::*;
use ecad_wave::{Branch, GROUND, Network};
use std::io::Write;

mod made;
use made::text;

fn file() -> File {
    let f = File::read("made_up.ibs", text().as_bytes()).expect("an IBIS file");
    assert!(f.problems.is_empty(), "{:?}", f.problems);
    f
}

#[test]
fn everything_is_read() {
    let f = file();
    let c = &f.components[0];
    assert_eq!((&*c.name, &*c.manufacturer, c.pins.len()), ("MADE1", "Nobody", 6));
    assert!(!c.pin("1").unwrap().is_signal() && c.pin("6").unwrap().is_signal());
    let way = f.way(c, c.pin("3").unwrap(), Corner::Typical);
    assert!((way.ohms - 0.08).abs() < 1e-9 && (way.henries - 1.5e-9).abs() < 1e-18 && (way.farads - 0.4e-12).abs() < 1e-18);
    assert!((f.way(c, c.pin("4").unwrap(), Corner::Slow).henries - 3e-9).abs() < 1e-18);
    let choices = f.choices(c.pin("4").unwrap());
    let names: Vec<(&str, &str)> = choices.iter().map(|(m, says)| (&*m.name, *says)).collect();
    assert_eq!(names, [("out25", "25 ohms, fast"), ("out50", "50 ohms, slow")]);
    let (pair, inverted) = c.pair("5").unwrap();
    assert!(inverted && pair.volts == Some(0.2));
    assert!(!f.model("in").unwrap().kind.sends());
}

#[test]
fn it_is_found_in_a_zip_in_a_zip() {
    let zip = |name: &str, bytes: &[u8]| {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(bytes).unwrap();
        z.finish().unwrap().into_inner()
    };
    let inner = zip("models/made_up.ibs", text().as_bytes());
    let opened = open_bytes("download.zip", &zip("inner.zip", &inner));
    assert_eq!(opened.files.len(), 1);
    assert_eq!(opened.files[0].components[0].name, "MADE1");
}

#[test]
fn broken_files_do_no_harm() {
    let whole = text();
    for part in 1..40 {
        let cut = whole.len() * part / 40;
        if let Some(f) = File::read("cut.ibs", &whole.as_bytes()[..cut]) {
            f.models.iter().for_each(|m| drop(Buffer::new(&f, m, Corner::Slow, Side::Sends)));
        }
    }
    assert!(File::read("x.ibs", b"no such thing").is_none());
}

#[test]
fn another_sign_for_remarks() {
    let text = text().replacen("4.2\n", "4.2\n[Comment Char] #_char\n", 1).replace("[Ramp]", "# one\n| two\n[Ramp] # three");
    let f = File::read("made_up.ibs", text.as_bytes()).unwrap();
    assert!(f.problems.is_empty(), "{:?}", f.problems);
}

/// The goal of all this: 2 % of the swing.
#[test]
fn a_driver_does_what_its_tables_say() {
    let f = file();
    for name in ["out25", "out50"] {
        let m = f.model(name).unwrap();
        let b = Buffer::new(&f, m, Corner::Typical, Side::Sends).unwrap();
        assert!(b.contradicts < 0.02, "{}", b.contradicts);
        for (waves, up) in [(&m.rising, true), (&m.falling, false)] {
            for w in waves {
                let table = w.table.at(Corner::Typical);
                let got = b.alone(w.ohms, w.volts.typ, 0.0, !up, &[(0.0, up)], 2e-12, 1500);
                let far = got.iter().enumerate().map(|(i, v)| (v - table.held(i as f64 * 2e-12 + b.waits)).abs());
                let far = far.fold(0.0, f64::max);
                assert!(far < 0.01 * 1.6, "{name} {up}: {far}");
            }
        }
    }
}

/// Without tables of edges, the ramp has to do.
#[test]
fn a_ramp_is_enough() {
    let f = file();
    let mut m = f.model("out25").unwrap().clone();
    (m.rising, m.falling) = (Vec::new(), Vec::new());
    let b = Buffer::new(&f, &m, Corner::Typical, Side::Sends).unwrap();
    let got = b.alone(50.0, 0.0, 0.0, false, &[(0.0, true)], 2e-12, 2000);
    let high = *got.last().unwrap();
    assert!((high - 2.2).abs() < 0.02, "{high}");
    let when = |part: f64| got.iter().position(|v| *v > part * high).unwrap() as f64 * 2e-12;
    // 1.32 V are 60 % of 2.2 V, which the ramp takes 0.6 ns for.
    let time = when(0.8) - when(0.2);
    assert!((time - 0.6e-9).abs() < 0.03e-9, "{time}");
}

/// Over a line of 50 ohms to a pin that takes nothing, a driver of 25 ohms sends 2/3 of its swing, which doubles at the
/// far end, and comes back with a third turned round.
#[test]
fn a_line_answers_as_it_must() {
    let f = file();
    let b = Buffer::new(&f, f.model("out25").unwrap(), Corner::Typical, Side::Sends).unwrap();
    let mut n = Network::default();
    let (near, far) = (n.point(), n.point());
    n.ideal(50.0, 2e-9, near, far);
    let open = Buffer::resistor(1e6, 0.0);
    let seats = [Seat { at: near, farads: b.farads, is_in: false }, Seat { at: far, farads: 0.0, is_in: false }];
    let meeting = Meeting::new(&n, &seats, 5e-12, 8192, 20e9).unwrap();
    let play = Play { buffer: &b, starts_high: false, changes: vec![(1e-9, true)] };
    let got = meeting.play(&[play, Play::quiet(&open)]).unwrap();
    let at = |k: usize, t: f64| got[k][(t / 5e-12) as usize];
    for (k, t, volts) in [(0, 0.9e-9, 0.0), (0, 4.5e-9, 2.2), (1, 5.5e-9, 4.0), (1, 40e-9, 3.3)] {
        // The clamp of the chip holds nothing here, but the 3 pF round everything a little.
        assert!((at(k, t) - volts).abs() < if volts == 4.0 { 0.5 } else { 0.05 }, "{k} {t:e}: {}", at(k, t));
    }
}

/// Alone at a resistor, both ways to work it out have to agree.
#[test]
fn a_meeting_of_one_is_the_pin_alone() {
    let f = file();
    let b = Buffer::new(&f, f.model("out50").unwrap(), Corner::Typical, Side::Sends).unwrap();
    let mut n = Network::default();
    let at = n.point();
    n.branch(Branch::resistor(100.0), at, GROUND);
    let meeting = Meeting::new(&n, &[Seat { at, farads: b.farads, is_in: false }], 5e-12, 2048, 40e9).unwrap();
    let changes = vec![(1e-9, true), (5e-9, false)];
    let got = meeting.play(&[Play { buffer: &b, starts_high: false, changes: changes.clone() }]).unwrap();
    let alone = b.alone(100.0, 0.0, 0.0, false, &changes, 5e-12, 2048);
    let far = got[0].iter().zip(&alone).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
    assert!(far < 0.02, "{far}");
}

/// What nobody gave a file for is as strong and as steep as it was told.
#[test]
fn a_usual_pin_is_as_told() {
    let b = Buffer::usual(50.0, 2.0, 1e-9, 0.0);
    let got = b.alone(50.0, 0.0, 0.0, false, &[(0.0, true)], 2e-12, 1500);
    assert!(got[0].abs() < 1e-6 && (got[1499] - 1.0).abs() < 1e-6, "{} {}", got[0], got[1499]);
    let when = |volts: f64| got.iter().position(|v| *v > volts).unwrap() as f64 * 2e-12;
    let edge = when(0.9) - when(0.1);
    assert!((edge - 1e-9).abs() < 0.02e-9, "{edge}");
}

/// Many files have edges only of the usual chip. A slow one then switches like it, between its own volts.
#[test]
fn a_slow_chip_without_edges_of_its_own() {
    let f = file();
    let m = f.model("out25").unwrap();
    let at = |corner| {
        let b = Buffer::new(&f, m, corner, Side::Sends).unwrap();
        b.alone(1e6, 0.0, 0.0, false, &[(1e-9, true)], 10e-12, 1000)
    };
    for (corner, volts) in [(Corner::Slow, 3.0), (Corner::Typical, 3.3), (Corner::Fast, 3.6)] {
        let v = at(corner);
        assert!(v[0].abs() < 0.01 && (v[999] - volts).abs() < 0.02, "{corner:?} from {} to {}", v[0], v[999]);
        let half = v.iter().position(|v| *v > volts / 2.0).unwrap() as f64 * 10e-12;
        assert!((1.3e-9..1.7e-9).contains(&half), "{corner:?} after {half}");
    }
}
