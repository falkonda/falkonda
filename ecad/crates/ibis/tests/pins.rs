//! A made-up chip, written like the files of makers: what is read, and whether its pins do what its tables say.

use ecad_ibis::*;
use ecad_wave::{Branch, GROUND, Network};
use std::io::Write;

/// An output of 25 ohms at 3.3 V with 3 pF, measured into 50 ohms to ground and to the supply. It switches by turning
/// one half down while the other one comes, in 1 ns.
fn text() -> String {
    let mut s = String::from(
        "|A chip that nobody makes\n[IBIS Ver]   4.2\n[File Name]  made_up.ibs\n[File Rev]   1.0\n[Component]  MADE1\n\
         [Manufacturer] Nobody\n[Package]\n|       typ   min   max\nR_pkg  100m  50m   200m\nL_pkg  2nH   1nH   3nH\n\
         C_pkg  0.5pF 0.3pF 0.8pF\n[Pin] signal_name model_name R_pin L_pin C_pin\n1 VDD POWER\n2 GND GND\n3 CLK clk 80m 1.5nH 0.4pF\n\
         4 DATA_P data\n5 DATA_N data\n6 RESET in\n[Diff Pin] inv_pin vdiff tdelay_typ tdelay_min tdelay_max\n4 5 200mV 0 NA NA\n\
         [Model Selector] data\nout25 25 ohms, fast\nout50 50 ohms, slow\n",
    );
    for (name, ohms) in [("out25", 25.0), ("clk", 25.0), ("out50", 50.0)] {
        s += &format!(
            "[Model] {name}\nModel_type I/O\nVinl = 0.8\nVinh = 2.0\nVmeas = 1.65\nCref = 15pF\nC_comp 3pF 2pF 4pF\n\
             [Voltage Range] 3.3 3.0 3.6\n"
        );
        for (table, sign) in [("[Pulldown]", 1.0), ("[Pullup]", -1.0)] {
            s += &format!("{table}\n");
            for v in [-3.3, 0.0, 3.3, 6.6] {
                let i = sign * v / ohms;
                s += &format!("{v} {i:.6e} {:.6e} {:.6e}\n", i * 0.8, i * 1.2);
            }
        }
        s += "[GND Clamp]\n-3.3 -0.3 NA NA\n-0.6 0 NA NA\n3.3 0 NA NA\n[Power Clamp]\n-3.3 0.3 NA NA\n-0.6 0 NA NA\n3.3 0 NA NA\n";
        s += "[Ramp]\ndV/dt_r 1.32/0.6n NA NA\ndV/dt_f 1.32/0.6n NA NA\n";
        for (rises, to) in [(true, 0.0), (true, 3.3), (false, 0.0), (false, 3.3)] {
            let name = if rises { "[Rising Waveform]" } else { "[Falling Waveform]" };
            s += &format!("{name}\nR_fixture = 50\nV_fixture = {to}\n");
            // What this pin really does, by small steps.
            let (mut v, step) = (f64::NAN, 1e-13);
            for i in 0..=40_000 {
                let up = ((i as f64 * step - 0.5e-9) / 1e-9).clamp(0.0, 1.0);
                let up = if rises { up } else { 1.0 - up };
                let siemens = 1.0 / 50.0 + 1.0 / ohms;
                let amps = to / 50.0 + up * 3.3 / ohms;
                if i == 0 {
                    v = amps / siemens;
                }
                if i % 500 == 0 {
                    s += &format!("{:.3}n {v:.6} NA NA\n", i as f64 * step * 1e9);
                }
                v += (amps - v * siemens) * step / 3e-12;
            }
        }
    }
    s + "[Model] in\nModel_type Input\nVinl = 0.8\nVinh = 2.0\nC_comp 5pF NA NA\n[Voltage Range] 3.3 3.0 3.6\n[End]\n"
}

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
