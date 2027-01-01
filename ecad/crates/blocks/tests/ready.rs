use ecad_blocks::ready::{CALM, Offer, Ready, Steady, Supply, UsbC, Wish, add, offer_with, offers, usb_c};
use ecad_geom::pt;
use ecad_schematic::{Design, Nets, Page};
use std::collections::BTreeSet;
use std::path::Path;

fn empty() -> Design {
    let page = Page::parse(include_str!("empty.kicad_sch")).unwrap();
    Design::new(Path::new("/nowhere/top.kicad_sch"), page)
}

fn ask(low: f64, high: f64, output: f64, current: f64) -> Supply {
    Supply { input: (low, high), output, current, ambient: 40.0 }
}

/// The pins that are connected, each as `U1.3`.
fn nets(design: &Design) -> BTreeSet<Vec<String>> {
    let nets = Nets::new(design).all.into_iter().map(|n| {
        let mut pins: Vec<String> =
            n.nodes.iter().map(|n| format!("{}.{}", n.reference, n.pin)).collect();
        pins.sort();
        pins
    });
    nets.filter(|n| n.len() > 1).collect()
}

fn drawn(ready: &Ready) -> (Design, BTreeSet<Vec<String>>) {
    let mut design = empty();
    let (put, notes) = add(&mut design, 0, ready, None).unwrap();
    assert_eq!(put.parts.len(), notes.len());
    for n in &notes {
        let part = design.parts.iter().find(|p| p.reference == n.reference).unwrap();
        assert_eq!(part.value, n.value);
    }
    let nets = nets(&design);
    (design, nets)
}

/// What is connected, by what the parts are for: their numbers go by where they are on the page.
fn joined(ready: &Ready) -> BTreeSet<Vec<String>> {
    let mut design = empty();
    let (_, notes) = add(&mut design, 0, ready, None).unwrap();
    let mut short = std::collections::HashMap::new();
    for n in &notes {
        let word = match n.role {
            "Regulator" => "U",
            "Fast capacitor" => "fast",
            "Input capacitor" => "in",
            "Output capacitor" => "out",
            "Boost capacitor" => "boost",
            "Inductor" => "L",
            "Diode" => "D",
            "Upper divider resistor" => "upper",
            "Lower divider resistor" => "lower",
            "Feed-forward capacitor" => "forward",
            "Enable resistor" => "enable",
            "Capacitor of its own supply" => "own",
            "Frequency resistor" => "rate",
            "Soft start capacitor" => "slow",
            "Loop resistor" => "loop",
            "Loop capacitor" => "hold",
            "Loop filter capacitor" => "filter",
            other => panic!("{other}"),
        };
        short.insert(n.reference.clone(), word);
    }
    let nets = nets(&design).into_iter().map(|net| {
        let mut all: Vec<String> = net.iter().map(|p| p.split_once('.').map(|(r, pin)| format!("{}.{pin}", short[r])).unwrap()).collect();
        all.sort();
        // Equal ones beside each other count once.
        all.dedup();
        all
    });
    nets.collect()
}

fn expect(nets: &[&str]) -> BTreeSet<Vec<String>> {
    let sorted = |n: &&str| {
        let mut pins: Vec<String> = n.split(' ').map(str::to_owned).collect();
        pins.sort();
        pins
    };
    nets.iter().map(sorted).collect()
}

fn value<'a>(ready: &'a Ready, role: &str) -> &'a str {
    &ready.notes.iter().find(|n| n.role == role).unwrap().value
}

#[test]
fn usb_is_connected_right() {
    let (_, nets) = drawn(&usb_c(UsbC { data: true }));
    // The lines go on inside the protection, from 1 to 6 and from 3 to 4.
    let right = expect(&[
        "J1.A4 J1.A9 J1.B4 J1.B9 R1.1",
        "R1.2 C1.1 U1.5",
        "J1.A1 J1.A12 J1.B1 J1.B12 J1.SH C1.2 R2.2 R3.2 U1.2",
        "J1.B5 R2.1",
        "J1.A5 R3.1",
        "J1.A7 J1.B7 U1.1",
        "J1.A6 J1.B6 U1.3",
    ]);
    assert_eq!(nets, right);
    let (_, nets) = drawn(&usb_c(UsbC { data: false }));
    let right = expect(&[
        "J1.A9 J1.B9 R1.1",
        "R1.2 C1.1",
        "J1.A12 J1.B12 J1.SH C1.2 R2.2 R3.2",
        "J1.B5 R2.1",
        "J1.A5 R3.1",
    ]);
    assert_eq!(nets, right);
}

fn by(chip: &str, ask: Supply) -> Ready {
    offer_with(ask, chip).unwrap().ready
}

fn first(ask: Supply, wish: Wish) -> Offer {
    offers(ask, wish).unwrap().remove(0)
}

#[test]
fn a_linear_one_is_connected_right() {
    let (_, nets) = drawn(&by("AP2112K-3.3", ask(5.0, 5.0, 3.3, 0.2)));
    assert_eq!(nets, expect(&["C1.1 U1.1 U1.3", "C2.1 U1.5", "C1.2 C2.2 U1.2"]));
    let (_, nets) = drawn(&by("SGM2212", ask(12.0, 12.0, 5.0, 0.1)));
    let right = ["C1.1 U1.2 U1.3 U1.4", "C2.1 R1.1 U1.5 U1.6 U1.7 U1.9", "R1.2 R2.1 U1.8", "C1.2 C2.2 R2.2 U1.1"];
    assert_eq!(nets, expect(&right));
}

/// Each chip with each of its pins. The first pin of the diode is its cathode.
#[test]
fn switching_ones_are_connected_right() {
    let check = |chip: &str, a: Supply, right: &[&str]| {
        let ready = by(chip, a);
        assert_eq!(value(&ready, "Regulator"), chip);
        assert_eq!(joined(&ready), expect(right), "{chip}");
    };
    // Its feedback is the output itself.
    check("AP63203WU", ask(5.0, 5.0, 3.3, 0.5), &["fast.1 in.1 U.2 U.3", "boost.1 U.6", "boost.2 L.1 U.5", "out.1 L.2 U.1", "fast.2 in.2 out.2 U.4"]);
    let same = ["fast.1 in.1 U.2 U.3", "boost.1 U.6", "boost.2 L.1 U.5", "forward.1 out.1 L.2 upper.1", "forward.2 upper.2 lower.1 U.1", "fast.2 in.2 out.2 lower.2 U.4"];
    check("AP63200WU", ask(9.0, 15.0, 1.8, 1.5), &same);
    let right = ["fast.1 in.1 U.3 U.4", "L.1 U.2", "forward.1 out.1 L.2 upper.1", "forward.2 upper.2 lower.1 U.5", "fast.2 in.2 out.2 lower.2 U.1"];
    check("SGM61032A", ask(5.0, 5.0, 1.8, 1.5), &right);
    let right = ["fast.1 in.1 U.1 U.5", "boost.1 U.4", "boost.2 L.1 U.2", "forward.1 out.1 L.2 upper.1", "forward.2 upper.2 lower.1 U.6", "fast.2 in.2 out.2 lower.2 U.3"];
    check("SGM61137A", ask(12.0, 12.0, 3.3, 1.0), &right);
    let right = ["fast.1 in.1 enable.1 U.5", "enable.2 U.4", "boost.1 U.1", "boost.2 L.1 U.6", "forward.1 out.1 L.2 upper.1", "forward.2 upper.2 lower.1 U.3", "fast.2 in.2 out.2 lower.2 U.2"];
    check("SGM61410", ask(24.0, 24.0, 5.0, 0.5), &right);
    let right = [
        "fast.1 in.1 enable.1 U.7",
        "enable.2 U.5",
        "boost.1 U.2",
        "boost.2 L.1 U.1",
        "own.1 U.3",
        "forward.1 out.1 L.2 upper.1",
        "forward.2 upper.2 lower.1 U.4",
        "fast.2 in.2 out.2 lower.2 own.2 U.6 U.8 U.9",
    ];
    check("SGM61430", ask(12.0, 12.0, 5.0, 3.0), &right);
    let right = [
        "fast.1 in.1 U.2 U.3",
        "boost.1 U.1",
        "boost.2 D.1 L.1 U.8",
        "out.1 L.2 upper.1",
        "upper.2 lower.1 U.5",
        "rate.1 U.4",
        "slow.1 U.6",
        "fast.2 in.2 out.2 lower.2 rate.2 slow.2 D.2 U.7 U.9",
    ];
    check("SGM61630A", ask(24.0, 24.0, 5.0, 3.0), &right);
    let up = ["in.1 L.1 U.3 U.6", "L.2 U.1", "fast.1 out.1 upper.1 U.5", "upper.2 lower.1 U.4", "in.2 fast.2 out.2 lower.2 U.2"];
    check("SGM6603-ADJ", ask(1.8, 3.0, 3.3, 0.1), &up);
    check("SGM66051-ADJ", ask(3.0, 4.2, 5.0, 0.8), &up);
    let right = ["fast.1 in.1 U.2 U.4", "boost.1 U.6", "boost.2 L.1 U.5", "forward.1 out.1 L.2 upper.1", "forward.2 upper.2 lower.1 U.1", "fast.2 in.2 out.2 lower.2 U.3"];
    check("SGM61162", ask(12.0, 12.0, 3.3, 4.0), &right);
    let right = [
        "fast.1 in.1 U.1 U.16 U.2",
        "boost.1 U.13",
        "boost.2 L.1 U.10 U.11 U.12",
        "forward.1 out.1 L.2 upper.1",
        "forward.2 upper.2 lower.1 U.6",
        "rate.1 U.8",
        "slow.1 U.9",
        "filter.1 loop.1 U.7",
        "loop.2 hold.1",
        "fast.2 filter.2 hold.2 in.2 out.2 lower.2 rate.2 slow.2 U.17 U.3 U.4 U.5",
    ];
    check("SGM61060", ask(5.0, 5.0, 1.2, 6.0), &right);
    let right = [
        "fast.1 in.1 U.5 U.6 U.8",
        "L.1 U.4",
        "L.2 U.2",
        "forward.1 out.1 upper.1 U.1",
        "forward.2 upper.2 lower.1 U.10",
        "fast.2 in.2 out.2 lower.2 U.11 U.3 U.7 U.9",
    ];
    check("SGM62112-ADJ", ask(3.0, 4.2, 3.3, 0.8), &right);
}

#[test]
fn what_is_wished_comes_first() {
    let five = ask(10.5, 14.7, 5.0, 3.0);
    let all = offers(five, Wish::Quiet).unwrap();
    assert!(all.len() >= 2 && all.iter().all(|o| o.figures.ripple >= all[0].figures.ripple));
    let cool = first(ask(12.0, 12.0, 3.3, 0.3), Wish::Cool);
    let small = first(ask(12.0, 12.0, 3.3, 0.3), Wish::Small);
    assert!(cool.figures.loss <= small.figures.loss && small.figures.area < cool.figures.area);
    // What does not switch has no ripple.
    let quiet = first(ask(12.0, 12.0, 5.0, 0.05), Wish::Quiet);
    assert_eq!((quiet.chip.as_str(), quiet.figures.ripple), ("SGM2212", 0.0));
}

#[test]
fn what_does_not_fit_is_refused_with_a_reason() {
    let why = |a| offers(a, Wish::Balanced).unwrap_err();
    assert!(why(ask(12.0, 70.0, 3.3, 1.0)).contains("its input must be 4.3 to 60 V"));
    assert!(why(ask(12.0, 12.0, 3.3, 5.0)).contains("4.25A would work"));
    assert!(why(ask(50.0, 60.0, 1.2, 1.0)).contains("ns"));
    assert!(why(ask(3.0, 4.2, 5.0, 1.2)).contains("coil"));
    assert!(why(ask(12.0, 12.0, 0.5, 1.0)).contains("it makes"));
    assert!(why(ask(f64::NAN, 5.0, 3.3, 1.0)).contains("more than zero"));
    assert!(why(ask(12.0, 5.0, 3.3, 1.0)).contains("above"));
    // Who names a chip gets it, and is told that it is too hot.
    let hot = by("SGM61137A", ask(12.0, 12.0, 3.3, 3.0));
    assert!(hot.check[0].starts_with("Too hot"), "{:?}", hot.check);
    assert!(offer_with(ask(12.0, 12.0, 3.3, 3.0), "LM2596").unwrap_err().contains("known figures"));
}

/// Two signs that ground has a source would be an error in the electrical check.
#[test]
fn ground_gets_one_source_and_all_is_one_step() {
    let mut design = empty();
    let ready = by("AP2112K-3.3", ask(5.0, 5.0, 3.3, 0.2));
    let flags = |d: &Design| d.parts.iter().filter(|p| p.value == "PWR_FLAG").count();
    add(&mut design, 0, &ready, Some(pt(100_000_000, 100_000_000))).unwrap();
    assert_eq!(flags(&design), 1);
    let before = design.pages[0].1.doc.write(Default::default()).to_string();
    let (put, _) = add(&mut design, 0, &ready, None).unwrap();
    assert_eq!((flags(&design), design.sheets.len()), (1, 3));
    assert_eq!(put.parts, ["C3", "U2", "C4"]);
    design.undo().unwrap();
    assert_eq!(design.sheets.len(), 2);
    assert_eq!(design.pages[0].1.doc.write(Default::default()).to_string(), before);
}

/// A battery that starts above the output and ends below it.
#[test]
fn up_and_down_in_one() {
    for amps in [0.5, 0.8] {
        let all = offers(ask(3.0, 5.3, 3.3, amps), Wish::Balanced).unwrap();
        assert!(all[0].figures.efficiency.0 > 0.85, "{amps}");
    }
    // One that goes only down is offered where that is enough.
    assert!(offers(ask(4.5, 5.5, 3.3, 0.5), Wish::Balanced).unwrap().iter().all(|o| o.chip != "SGM62112-ADJ"));
}

/// No page keeps silent about its loop: it is calm by the figures, or it says that nobody knows.
#[test]
fn a_page_says_what_is_known_of_its_loop() {
    let asked = [(5.0, 1.2, 6.0), (12.0, 3.3, 4.0), (12.0, 5.0, 2.0), (24.0, 5.0, 2.0), (3.6, 5.0, 0.8), (3.6, 3.3, 0.5), (5.0, 3.3, 5.0), (5.0, 2.5, 0.1), (5.0, 3.3, 0.2)];
    for (input, output, amps) in asked {
        for o in offers(ask(input, input, output, amps), Wish::Balanced).unwrap() {
            let words = o.figures.steady.words();
            println!("{input} V to {output} V at {amps} A, {}: {}", o.chip, words.english());
            match &o.figures.steady {
                Steady::Known { least, .. } => assert!(*least >= CALM, "{}: {least:?}", o.chip),
                Steady::Linear => continue,
                Steady::Crossing(_) | Steady::Silent => {}
            }
            assert!(o.ready.check.iter().any(|c| c.contains("margin")), "{}: {:?}", o.chip, o.ready.check);
        }
    }
}

/// A linear one behind a switched one: quiet, and only offered if that is asked for.
#[test]
fn a_linear_one_stands_behind_a_switched_one() {
    let wanted = ask(24.0, 24.0, 5.0, 0.5);
    let is_pair = |o: &Offer| o.chip.contains(" + ");
    assert!(!offers(wanted, Wish::Balanced).unwrap().iter().any(is_pair));
    let all = offers(wanted, Wish::Quiet).unwrap();
    let pair = all.iter().find(|o| is_pair(o)).unwrap();
    let alone = all.iter().find(|o| !is_pair(o)).unwrap();
    println!("{}: {:?}; {}: {:?}", pair.chip, pair.figures.ripple, alone.chip, alone.figures.ripple);
    assert!(pair.figures.ripple < 0.3 * alone.figures.ripple);
    let (_, nets) = drawn(&pair.ready);
    nets.iter().for_each(|n| println!("{}", n.join(" ")));
    assert!(nets.iter().any(|n| n.iter().any(|p| p.starts_with("U1.")) && n.iter().any(|p| p.starts_with("U2.")) && n.iter().any(|p| p.starts_with("L1."))) || nets.iter().any(|n| n.iter().any(|p| p.starts_with("L1.")) && n.iter().any(|p| p.starts_with("U2."))));
    // It is found again by its name.
    assert_eq!(offer_with(wanted, &pair.chip).unwrap().figures.ripple, pair.figures.ripple);
}
