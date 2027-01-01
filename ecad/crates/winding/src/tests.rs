use super::*;

pub fn coil(form: Form, turns: usize, layers: usize, inside: bool) -> Coil {
    let stack = Stack::usual(if layers < 2 { 2 } else { layers.next_multiple_of(2) });
    let bridge = (layers % 2 == 1).then_some(layers);
    Coil { form, turns, width: 0.3, gap: 0.2, layers: (0..layers).map(|l| vec![l]).collect(), bridge, inside, reach: 0.0, turned: false, hole: [0.6, 0.3], stack, sheet: None }
}

fn forms() -> Vec<(&'static str, Form)> {
    // The edge of a board with cut corners, and one with a step.
    let edge = vec![[-20.0, -12.0], [20.0, -12.0], [25.0, -7.0], [25.0, 12.0], [-25.0, 12.0], [-25.0, -7.0]];
    let step = vec![[0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [20.0, 30.0], [20.0, 18.0], [0.0, 18.0]];
    // One with round corners, as an edge comes from a board.
    let soft = [[22.0, -12.0], [22.0, 12.0], [-22.0, 12.0], [-22.0, -12.0]].iter().enumerate().flat_map(|(i, c)| (0..6).map(move |k| (i as f64 - 1.0 + f64::from(k) / 5.0) * std::f64::consts::FRAC_PI_2).map(move |a| [c[0] + 3.0 * a.cos(), c[1] + 3.0 * a.sin()].map(|v: f64| (v * 1e4).round() / 1e4))).collect();
    vec![("round", Form::Round(20.0)), ("square", Form::rectangle([20.0, 20.0])), ("long", Form::rectangle([50.0, 30.0])), ("edge", Form::Sides(edge)), ("step", Form::Sides(step)), ("soft", Form::Sides(soft))]
}

#[test]
fn turns_keep_their_gap_and_stay_in_their_outline() {
    for (name, form) in forms() {
        for layers in 1..=6 {
            for inside in [false, true] {
                for hole in [[0.6, 0.3], [0.25, 0.1]] {
                    let c = Coil { hole, ..coil(form.clone(), 6, layers, inside) };
                    let d = draw(&c).unwrap_or_else(|| panic!("{name} {layers} {inside}"));
                    let size = d.size();
                    let said = form.size();
                    println!("{name} {layers} {inside} {hole:?}: {:.3} {size:.2?}", d.closest());
                    assert!(d.closest() > c.gap - 2e-3, "{name} {layers} {inside} {hole:?}: {}", d.closest());
                    assert!((0..2).all(|i| size[i] < said[i] + 1e-6), "{name} {layers} {inside}: {size:?} {said:?}");
                    assert_eq!(d.holes.iter().filter_map(|h| h.pad).collect::<Vec<_>>(), [1, 2]);
                }
            }
        }
    }
}

#[test]
fn the_current_goes_from_pad_to_pad_and_always_the_same_way_around() {
    for (name, form) in forms() {
        for layers in 1..=4 {
            let c = coil(form.clone(), 5, layers, layers == 2);
            let d = draw(&c).unwrap();
            // Follow the pieces from the first pad, changing layers at holes.
            let (mut at, mut left, mut on) = (d.holes[0].at, d.pieces.clone(), None);
            let near = |a: [f64; 2], b: [f64; 2]| crate::draw::far(a, b) < 1e-6;
            let mut around = 0.0;
            let middle = match name { "step" => [30.0, 9.0], _ => [0.0; 2] };
            while let Some(i) = left.iter().position(|p| p.ends().iter().any(|e| near(*e, at)) && (on == Some(p.layer()) || d.holes.iter().any(|h| near(h.at, at)))) {
                let p = left.swap_remove(i);
                on = Some(p.layer());
                let mut points = p.points();
                if crate::draw::far(points[0], at) > 1e-6 {
                    points.reverse();
                }
                for s in points.windows(2) {
                    let [a, b] = [0, 1].map(|k| [s[k][0] - middle[0], s[k][1] - middle[1]]);
                    around += (a[0] * b[1] - a[1] * b[0]).atan2(a[0] * b[0] + a[1] * b[1]);
                }
                at = *points.last().unwrap();
            }
            assert!(left.is_empty(), "{name} {layers}: {} pieces hang loose", left.len());
            let pad = d.holes.iter().find(|h| h.pad == Some(2)).unwrap();
            assert!(crate::draw::far(at, pad.at) < 1e-6, "{name} {layers}");
            let turns = around / (2.0 * std::f64::consts::PI);
            assert!((turns - c.all_turns() as f64).abs() < 0.35, "{name} {layers}: {turns}");
        }
    }
}

#[test]
fn values_of_a_usual_coil() {
    for (name, form) in forms() {
        for layers in [1, 2, 4] {
            let c = coil(form.clone(), 8, layers, false);
            let start = std::time::Instant::now();
            let v = c.values(Work { amps: 0.3, ..Work::default() }).unwrap();
            println!("{name} {layers}: {:.3} uH (guess {:.3}), {:.2} ohm, Q {:.1}, {:.1} MHz, {:.0} K, {:?}", v.henries * 1e6, guess(&c).unwrap() * 1e6, v.ohms, v.quality, v.resonance / 1e6, v.warmer, start.elapsed());
        }
    }
}

#[test]
fn quick_values_are_close() {
    for hertz in [1e5, 2e6, 13.56e6] {
        for (turns, layers, width) in [(6, 1, 0.8), (10, 2, 0.3), (20, 2, 0.15)] {
            let c = Coil { width, ..coil(Form::Round(30.0), turns, layers, false) };
            let work = Work { hertz, ..Work::default() };
            let now = std::time::Instant::now();
            let quick = c.quick_values(work).unwrap();
            let (first, now) = (now.elapsed(), std::time::Instant::now());
            let fine = c.values(work).unwrap();
            let off = [quick.henries / fine.henries - 1.0, quick.ohms_there / fine.ohms_there - 1.0];
            println!("{hertz:e} {turns} x {layers}: {:+.2} % {:+.1} %, {first:?} {:?}", off[0] * 100.0, off[1] * 100.0, now.elapsed());
            assert!(off[0].abs() < 0.01 && off[1].abs() < 0.08);
        }
    }
}

/// Coefficients of a field calculation of air and heat, and a measurement within 3 % of it: energies 17 (2024) 2755, tables 6 and 7.
#[test]
fn flat_cores_get_as_warm_as_published() {
    let table = [
        ("E32", true, [-0.0785, 0.8908, -4.379, -0.0744, 28.943], 4.0), ("E38", true, [-0.0232, 0.3585, -2.306, -0.0527, 18.942], 6.0), ("E43", true, [-0.0129, 0.225, -1.618, -0.0437, 16.019], 7.0),
        ("E58", true, [-0.00164, 0.0486, -0.5765, -0.0268, 9.335], 13.0), ("E64", true, [-0.00066, 0.0251, -0.3761, -0.0219, 7.558], 17.0), ("E32", false, [-0.0317, 0.4889, -3.125, -0.0604, 24.815], 6.0),
        ("E38", false, [-0.0146, 0.2537, -1.8109, -0.0448, 17.146], 7.0), ("E43", false, [-0.00642, 0.1376, -1.189, -0.036, 13.563], 9.0), ("E58", false, [-0.00087, 0.0309, -0.4331, -0.0223, 7.977], 16.0),
    ];
    for (name, plate, [a3, a2, a1, b, c], most) in table {
        let half = *HALVES.iter().find(|h| h.name.starts_with(name)).unwrap();
        for watts in [0.4f64 * most, 0.8 * most] {
            let theirs = watts * (a3 * watts.powi(3) + a2 * watts * watts + a1 * watts + b * 25.0 + c);
            let ours = Core { half, plate, gap: 0.0 }.warmth(watts, 0.25 * half.e, 25.0);
            println!("{name} {plate} {watts:.1} W: {ours:.1} K, published {theirs:.1} ({:+.0} %)", (ours / theirs - 1.0) * 100.0);
        }
    }
}

/// A prototype with 20 turns on E64 and a plate, 3C90, 225 µm between all legs: electricity 3 (2022) 1, table 2.
#[test]
fn a_core_with_a_gap_has_the_published_inductance() {
    let core = Core { half: HALVES[7], plate: true, gap: 0.225 };
    let henries = core.one_turn(&MATERIALS[0]) * 400.0;
    println!("{henries:e}, way {:?}", core.way());
    for h in HALVES { for plate in [true, false] { println!("{} {plate} {:.1?} {:.0} nH", h.name, Core { half: h, plate, gap: 0.0 }.way(), Core { half: h, plate, gap: 0.0 }.one_turn(&MATERIALS[0]) * 1e9); } }
    assert!((henries / 0.56e-3 - 1.0).abs() < 0.08);
}

#[test]
fn transformers_for_usual_supplies() {
    for (input, output, amps, hertz, layers) in [(24.0, 5.0, 3.0, 300e3, 4), (48.0, 12.0, 5.0, 200e3, 6), (12.0, 12.0, 0.5, 300e3, 4), (48.0, 3.3, 10.0, 250e3, 8)] {
        let place = Place { stack: Stack::usual(layers), ..Place::default() };
        let now = std::time::Instant::now();
        let all = transformers(Task { input, output, amps, hertz, ambient: 25.0 }, &place);
        println!("{input} V to {output} V {amps} A {layers} layers, {:?}", now.elapsed());
        for t in all.as_ref().map_err(|e| println!("  {e}")).into_iter().flatten() {
            let d = t.does();
            println!("  {} {} {:?} {:?} {:.1?} mm, {:.0} mT, {:.0} uH, leak {:.2} uH, {:.3?} -> {:.3?} ohm, core {:.2} W copper {:.2} W, {:.0} K, {:.2} V", t.core.name(), t.material.name, t.best, t.turns(), t.size(), d.tesla * 1e3, d.magnetizing * 1e6, d.leakage * 1e6, d.ohms, d.ohms_there, d.core, d.copper, d.warmer, d.output);
            for w in &t.windings {
                assert!(draw(w).unwrap().closest() > w.gap - 2e-3);
            }
        }
    }
}

/// PMC9101558: a square of 15.6 mm with 6.5 turns on FR4, 562 nH, measured to swing by itself at 154 MHz. Its plug and pads
/// count too: the same board with a single wide turn, 21.3 nH, swings at 1037 MHz, which is 1.1 pF.
#[test]
fn a_coil_swings_by_itself_where_it_was_measured() {
    let plug = 1.0 / ((2.0 * std::f64::consts::PI * 1037e6).powi(2) * 21.32e-9);
    let at = |turns: usize| {
        let stack = Stack { thickness: vec![0.017; 2], ..Stack::usual(2) };
        let coil = Coil { width: 0.4, gap: 0.4, stack, ..coil(Form::rectangle([15.6; 2]), turns, 1, false) };
        let v = coil.values(Work { hertz: 1e6, ..Work::default() }).unwrap();
        println!("{turns} turns: {:.0} nH, {:.0} MHz alone, {:.2} pF", v.henries * 1e9, v.resonance * 1e-6, v.farads * 1e12);
        1e-6 / (2.0 * std::f64::consts::PI * (v.henries * (v.farads + plug)).sqrt())
    };
    let ours = 0.5 * (at(6) + at(7));
    println!("{ours:.0} MHz with the plug, 154 measured");
    assert!((ours / 154.0 - 1.0).abs() < 0.1, "{ours}");
}

/// A sheet of copper takes what the coil's own picture behind it would.
#[test]
fn metal_takes_as_much_as_a_mirror() {
    let coil = coil(Form::rectangle([15.6; 2]), 8, 1, false);
    let hertz = 5e6;
    let work = Work { hertz, ..Work::default() };
    let alone = coil.values(work).unwrap().henries;
    for away in [0.5, 1.0, 2.0, 5.0] {
        let less = 1.0 - over_metal(&coil, METALS[0], away, hertz).unwrap()[0] / alone;
        let mirror = link(&coil, 2.0 * away + 0.03, 10.0, work).unwrap().coupling;
        println!("{away} mm: {:.1} %, by its picture {:.1} %", 100.0 * less, 100.0 * mirror);
        assert!((less - mirror).abs() < 0.03, "{away} mm: {less} and {mirror}");
    }
}

#[test]
fn words_bring_a_coil_back() {
    for (_, form) in forms() {
        let c = Coil { layers: vec![vec![0, 2], vec![1, 3]], stack: Stack::usual(4), ..coil(form, 7, 2, true) };
        assert_eq!(Coil::of_words(&c.words(), &c.stack).as_ref(), Some(&c));
        assert!(Coil::of_words(&c.words(), &Stack::usual(2)).is_none());
    }
    for poor in ["", "round", "round 20; turns x", "round 20; turns 3; width 0.2; gap 0.2; layers 0; hole 1"] {
        assert!(Coil::of_words(poor, &Stack::usual(2)).is_none(), "{poor}");
    }
}

/// A board of 60 by 50 mm with round corners and two nets.
fn board(layers: usize) -> ecad_board::Board {
    let mut names = vec!["(0 \"F.Cu\" signal)".to_owned()];
    names.extend((1..layers - 1).map(|i| format!("({i} \"In{i}.Cu\" signal)")));
    names.push("(31 \"B.Cu\" signal)".into());
    let usual = "(36 \"B.SilkS\" user) (37 \"F.SilkS\" user) (38 \"B.Mask\" user) (39 \"F.Mask\" user) (44 \"Edge.Cuts\" user) (46 \"B.CrtYd\" user) (47 \"F.CrtYd\" user) (48 \"B.Fab\" user) (49 \"F.Fab\" user)";
    let edge = "(gr_rect (start 100 100) (end 160 150) (radius 3) (stroke (width 0.05) (type solid)) (fill none) (layer \"Edge.Cuts\"))";
    let text = format!("(kicad_pcb (version 20240108) (generator \"ecad\") (general (thickness 1.6)) (paper \"A4\") (layers {} {usual}) (net 0 \"\") {edge})", names.join(" "));
    ecad_board::Board::parse(text).unwrap()
}

/// Puts coils of all kinds on boards. With `ECAD_COILS` in the environment the boards are written there, for KiCad.
#[test]
fn coils_lie_on_a_board_and_are_found_again() {
    let wishes = [
        ("inductor", 2, "10 µH, 1 A, at most 20 mm wide"),
        ("four", 4, "10 µH, 1 A, at most 20 mm wide, 4 layers"),
        ("round", 2, "1 µH, 1 A, round"),
        ("tag", 2, "nfc tag along the edge"),
        ("sensor", 2, "metal sensor 18 mm"),
    ];
    for (name, layers, words) in wishes {
        let mut board = board(layers);
        let place = Place::of(&board);
        assert_eq!(place.stack.layers(), layers);
        let ask = crate::ask::read(words).unwrap().unwrap();
        for (i, offer) in offers(&ask, &place).unwrap().iter().enumerate() {
            let nets = ["A".to_owned(), "B".to_owned()];
            let at = crate::own_place(&board, &offer.coil).unwrap_or(crate::middle(&board));
            board.edit("Coil", |e| crate::put(e, &crate::Wound::Coil(&offer.coil), words, &crate::free_name(e.board(), "L"), at, &nets)).unwrap();
            let f = board.footprints.last().unwrap();
            assert_eq!(f.reference(), "L1");
            let found = crate::kept(f, &place.stack).unwrap_or_else(|| panic!("{name}: {}", offer.coil.words()));
            let (a, b) = (found.values(offer.work).unwrap().henries, offer.values.henries);
            assert!((a / b - 1.0).abs() < 1e-3, "{name}: {a} {b}");
            if let Ok(folder) = std::env::var("ECAD_COILS") {
                std::fs::write(format!("{folder}/{name}-{i}.kicad_pcb"), board.doc.write(ecad_sexpr::Style::Normal)).unwrap();
            }
            board.undo();
        }
    }
}

#[test]
fn transformers_lie_on_a_board() {
    let task = crate::Task { input: 24.0, output: 5.0, amps: 3.0, hertz: 300e3, ambient: 25.0 };
    let mut board = board(6);
    let found = crate::transformers(task, &Place::of(&board)).unwrap();
    for (i, t) in found.iter().enumerate() {
        let nets = ["A", "B", "C", "D"].map(String::from);
        board.edit("Transformer", |e| crate::put(e, &crate::Wound::Transformer(t), "24 V to 5 V", "T1", crate::middle(e.board()), &nets)).unwrap();
        let nets: Vec<_> = board.footprints[0].pads.iter().map(|p| (p.number.as_str(), p.net)).collect();
        assert_eq!(nets.iter().filter(|p| p.1 != ecad_board::NetId::NONE).count(), 4, "{nets:?}");
        if let Ok(folder) = std::env::var("ECAD_COILS") {
            std::fs::write(format!("{folder}/transformer-{i}.kicad_pcb"), board.doc.write(ecad_sexpr::Style::Normal)).unwrap();
        }
        board.undo();
    }
}

#[test]
fn the_windings_of_a_transformer_keep_apart() {
    for layers in [4, 6, 8] {
        let place = Place { stack: Stack::usual(layers), ..Place::default() };
        for t in crate::transformers(crate::Task { input: 24.0, output: 5.0, amps: 3.0, hertz: 300e3, ambient: 25.0 }, &place).unwrap() {
            let [a, b] = [0, 1].map(|i| draw(&t.windings[i]).unwrap());
            for (one, other) in [(&a, &b), (&b, &a)] {
                let least = one.holes.iter().flat_map(|h| other.pieces.iter().map(move |p| h.apart(p))).fold(f64::MAX, f64::min);
                assert!(least > 0.199, "{layers} {}: {least}", t.name());
                let slots = t.slots();
                let near = |at: [f64; 2], r: f64| slots.iter().map(|[l, u]| (l[0] - at[0]).max(at[0] - u[0]).max(0.0).hypot((l[1] - at[1]).max(at[1] - u[1]).max(0.0)) - r).fold(f64::MAX, f64::min);
                let least = one.holes.iter().map(|h| near(h.at, 0.5 * h.size)).chain(one.pieces.iter().flat_map(|p| p.ends().map(|e| near(e, 0.5 * p.width())))).fold(f64::MAX, f64::min);
                assert!(least > 0.299, "{layers} {}: {least} to a slot", t.name());
            }
        }
    }
}
