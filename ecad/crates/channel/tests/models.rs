//! Files of chip makers beside a board: which chip takes which, what a person chooses, and what comes of it.

#[path = "../../ibis/tests/made/mod.rs"]
mod made;

use ecad_advice::Advisor;
use ecad_board::{Board, NetId};
use ecad_channel::{Because, Choices, Corner, Eyes, Models, Step, Takes, Why, steps_with};
use ecad_rules::{NoShapes, Rules};
use std::path::PathBuf;

/// Two chips that are called like the made-up one, 60 mm apart, with a clock from one to the other over a plane.
fn board(value: &str) -> Board {
    let whole = "(xy 1 1) (xy 119 1) (xy 119 59) (xy 1 59)";
    let chip = |name: &str, value: &str, x: f64| {
        let pad = |(n, y, net, pin, kind): (&str, f64, &str, &str, &str)| {
            format!(r#"(pad "{n}" smd rect (at 0 {y}) (size 0.3 0.2) (layers "F.Cu") (net "{net}") (pinfunction "{pin}") (pintype "{kind}"))"#)
        };
        let pads = [
            ("1", 1.0, "+3V3", "VDD", "power_in"),
            ("2", 3.0, "GND", "GND", "power_in"),
            ("3", 0.0, "/SPI_SCK", "CLK", "bidirectional"),
            ("4", 5.0, "", "DATA_P", "bidirectional"),
            ("5", 6.0, "", "DATA_N", "bidirectional"),
            ("6", 7.0, "", "RESET", "input"),
        ];
        format!(
            r#"(footprint "Package_DFN:QFN-56" (layer "F.Cu") (at {x} 20) (property "Reference" "{name}" (at 0 0) (layer "F.SilkS"))
            (property "Value" "{value}" (at 0 0) (layer "F.Fab")) {})"#,
            pads.map(pad).concat()
        )
    };
    let text = format!(
        r#"(kicad_pcb (version 20260206) (generator "x") (general (thickness 1.6))
        (layers (0 "F.Cu" signal) (4 "In1.Cu" signal) (6 "In2.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
        (setup (stackup
            (layer "F.Cu" (type "copper") (thickness 0.035))
            (layer "dielectric 1" (type "prepreg") (thickness 0.2) (epsilon_r 4.3) (loss_tangent 0.02))
            (layer "In1.Cu" (type "copper") (thickness 0.0175))
            (layer "dielectric 2" (type "core") (thickness 1.1) (epsilon_r 4.4) (loss_tangent 0.02))
            (layer "In2.Cu" (type "copper") (thickness 0.0175))
            (layer "dielectric 3" (type "prepreg") (thickness 0.2) (epsilon_r 4.3) (loss_tangent 0.02))
            (layer "B.Cu" (type "copper") (thickness 0.035))))
        (gr_rect (start 0 0) (end 120 60) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
        {}{}
        (segment (start 10 20) (end 70 20) (width 0.36) (layer "F.Cu") (net "/SPI_SCK"))
        (zone (net "GND") (layer "In1.Cu") (hatch edge 0.5) (connect_pads (clearance 0.2)) (min_thickness 0.2)
            (fill yes) (polygon (pts {whole})) (filled_polygon (layer "In1.Cu") (pts {whole}))))"#,
        chip("U1", value, 10.0),
        chip("U2", "OTHER", 70.0),
    );
    Board::parse(text).unwrap()
}

/// A folder of its own for each test, with the board's path in it.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let at = std::env::temp_dir().join(format!("ecad-models-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&at);
        std::fs::create_dir_all(at.join("ibis")).unwrap();
        Folder(at)
    }

    fn board(&self) -> PathBuf {
        self.0.join("a.kicad_pcb")
    }

    fn put(&self, name: &str) {
        std::fs::write(self.0.join(name), made::text()).unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn part(advisor: &Advisor, name: &str) -> u32 {
    advisor.roles.parts.iter().position(|p| p.reference == name).unwrap() as u32
}

fn clock(board: &Board) -> NetId {
    NetId(board.nets.iter().position(|n| &**n == "/SPI_SCK").unwrap() as u32)
}

#[test]
fn a_chip_finds_its_file_by_name_and_by_pins() {
    let f = Folder::new("finds");
    f.put("ibis/made_up.ibs");
    for (value, why) in [("MADE1", Why::Name), ("MADE1-TR", Why::Name)] {
        let board = board(value);
        let advisor = Advisor::new(&board, &Rules::load(&board, &NoShapes));
        let models = Models::find(&advisor, &board, &f.board(), &[]);
        assert!(models.problems.is_empty(), "{:?}", models.problems);
        let (_, component, fit) = models.file_of(part(&advisor, "U1")).expect("a file");
        assert_eq!((&*component.name, fit.why, fit.is_list), ("MADE1", why, false), "{value}");
        // Six pins that are the same are no proof for a chip with another name.
        assert!(models.file_of(part(&advisor, "U2")).is_none());
        let chips = models.chips(&advisor, &board);
        let sends = chips.iter().find(|c| c.names[0] == value).unwrap().groups[0].sends.clone().unwrap();
        assert_eq!((&*sends.model, sends.because), ("clk", Because::Only));
        assert!((sends.ohms - 25.0).abs() < 0.5 && (sends.volts - 3.3).abs() < 0.02, "{sends:?}");
    }
}

fn step(board: &Board, choices: Option<Choices>, f: &Folder) -> Step {
    let advisor = Advisor::new(board, &Rules::load(board, &NoShapes));
    let models = choices.map(|c| Models::with(&advisor, board, &f.board(), &[], c));
    let all = steps_with(&advisor, board, clock(board), None, models.as_ref(), None);
    let from = part(&advisor, "U1");
    all.into_iter().find(|s| s.from == from).expect("the first chip sends")
}

#[test]
fn edges_go_by_the_file_and_say_so() {
    let f = Folder::new("edges");
    f.put("made_up.ibs");
    let board = board("MADE1");
    let usual = step(&board, None, &f);
    assert!(usual.models == [None, None] && usual.real.is_none());
    let own = step(&board, Some(Choices::default()), &f);
    let [Some(sent), None] = &own.models else { panic!("{:?}", own.models) };
    assert_eq!((&*sent.model, &*sent.file), ("clk", "made_up.ibs"));
    let real = own.real.unwrap();
    // Nothing takes current at the other end, so all of the supply arrives.
    assert!(real.rests[0].abs() < 0.02 && (real.rests[1] - 3.3).abs() < 0.03, "{real:?}");
    // 25 ohms at a line of about 50 send two thirds, which doubles at the open end.
    let over = own.shape().over;
    assert!((0.2..0.4).contains(&over), "{over}");
    // Slow chips are weaker, and have less to begin with.
    let mut slowly = Choices::default();
    slowly.corner = Corner::Slow;
    let slow = step(&board, Some(slowly), &f).real.unwrap();
    assert!((slow.rests[1] - 3.0).abs() < 0.03 && slow.ohms > real.ohms * 1.1, "{slow:?}");
}

#[test]
fn a_person_has_the_last_word() {
    let f = Folder::new("word");
    f.put("made_up.ibs");
    let board = board("MADE1");
    let mut c = Choices::default();
    c.pins.insert("U1.3".to_owned(), "out50".to_owned());
    let own = step(&board, Some(c.clone()), &f);
    let sent = own.models[0].clone().unwrap();
    assert_eq!((&*sent.model, sent.because), ("out50", Because::Said));
    assert!(own.shape().over < 0.1, "50 ohms fit the line");
    c.parts.insert("U1".to_owned(), Takes::Usual);
    assert_eq!(step(&board, Some(c.clone()), &f).models, [None, None]);
    c.forget("U1");
    // Any chip can be given the file, whatever it is called.
    c.take(&f.board(), "U2", &f.0.join("made_up.ibs").to_string_lossy(), "MADE1").unwrap();
    let both = step(&board, Some(c.clone()), &f);
    assert!(both.models.iter().all(Option::is_some), "{:?}", both.models);
    assert_eq!(both.real.unwrap().wants, Some([0.8, 2.0]));
    assert_eq!(c.files, ["made_up.ibs"], "from the folder of the board on");
}

#[test]
fn choices_are_kept_beside_the_board() {
    let f = Folder::new("kept");
    let board = f.board();
    assert_eq!(Choices::load(&board), Ok(Choices::default()));
    let mut c = Choices::parse(r#"{ "ecad_ibis": 1, "later": [1, 2] }"#).unwrap();
    c.corner = Corner::Fast;
    c.parts.insert("U1".to_owned(), Takes::Usual);
    c.parts.insert("U2".to_owned(), Takes::From { file: "a.ibs".to_owned(), component: String::new() });
    c.pins.insert("U2.A3".to_owned(), "fast".to_owned());
    c.save(&board).unwrap();
    assert_eq!(Choices::load(&board).unwrap(), c);
    assert!(std::fs::read_to_string(Choices::path(&board)).unwrap().contains("later"), "what a newer version wrote stays");
    Choices::default().save(&board).unwrap();
    assert!(!Choices::path(&board).exists());
    assert!(Choices::parse("{}").is_err() && Choices::parse(r#"{ "ecad_ibis": 2 }"#).is_err());
    // A broken file is said and does no harm.
    std::fs::write(Choices::path(&board), "{").unwrap();
    let b = self::board("MADE1");
    let advisor = Advisor::new(&b, &Rules::load(&b, &NoShapes));
    assert_eq!(Models::find(&advisor, &b, &board, &[]).problems.len(), 1);
}

/// The worst case of all bits is at most as good as any row of bits.
#[test]
fn no_bits_are_worse_than_the_worst_eye() {
    let f = Folder::new("eye");
    f.put("made_up.ibs");
    let board = board("MADE1");
    let advisor = Advisor::new(&board, &Rules::load(&board, &NoShapes));
    let mut c = Choices::default();
    c.take(&f.board(), "U2", "made_up.ibs", "").unwrap();
    let models = Models::with(&advisor, &board, &f.board(), &[], c);
    let eyes = Eyes::with(&advisor, &board, |_| Some(200e6), Some(&models));
    let sights = eyes.sights(|_| true);
    let s = sights.iter().find(|s| s.from == part(&advisor, "U1")).expect("a clock");
    assert!(s.models.iter().all(Option::is_some));
    let circuit = eyes.circuit(s).expect("both have a file");
    let (every, steps) = (10e-12, 8192);
    let seats = [(circuit.at[0], circuit.sender.farads), (circuit.at[1], circuit.hearer.farads)];
    let seats = seats.map(|(at, farads)| ecad_ibis::Seat { at, farads, is_in: true });
    let meeting = ecad_ibis::Meeting::fed(&circuit.network, &seats, &circuit.feeds, every, steps, 20e9).unwrap();
    // Bits by chance, but the same ones each time.
    let (mut seed, mut bits) = (0x1234_5678u32, vec![false]);
    for _ in 1..15 {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        bits.push(seed >> 31 == 1);
    }
    let changes: Vec<(f64, bool)> = (1..bits.len()).filter(|&i| bits[i] != bits[i - 1]).map(|i| (i as f64 * 5e-9, bits[i])).collect();
    let plays = [ecad_ibis::Play { buffer: &circuit.sender, starts_high: false, changes }, ecad_ibis::Play::quiet(&circuit.hearer)];
    let heard = meeting.play(&plays).unwrap().remove(1);
    // The best moment of a bit, seen over all of them.
    let height = |shift: usize| {
        let at = |i: usize| heard[(i * 500 + shift).min(steps - 1)];
        let low = (0..bits.len()).filter(|&i| !bits[i]).map(at).fold(f64::MIN, f64::max);
        let high = (0..bits.len()).filter(|&i| bits[i]).map(at).fold(f64::MAX, f64::min);
        high - low
    };
    let best = (0..700).map(height).fold(f64::MIN, f64::max);
    assert!(s.height() <= best + 0.05, "{} V at worst, and {best} V seen", s.height());
    assert!(s.height() > 0.5 * best, "{} V at worst, and {best} V seen", s.height());
}
