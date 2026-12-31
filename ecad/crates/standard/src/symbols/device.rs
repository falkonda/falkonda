//! Parts that a schematic is made of: resistors, coils, diodes, transistors. Single ones stand in `device.txt`;
//! families that differ only in the order or number of their pins are counted here.

use super::figures::draw;
use super::sign::{Leg, STEP, Shape, Sign, Tell};

type Legs = Vec<Leg>;

const KINDS: [&str; 3] = ["input", "power_in", "power_out"];

/// What the pins of a part say besides where they are.
struct Kind {
    reference: &'static str,
    tell: Tell,
    about: String,
    keywords: &'static str,
    filters: &'static str,
}

/// Reads `number=name@x,y`, the way to the part with the length, and the kind.
fn leg(word: &str) -> Leg {
    let read = || {
        let (who, place) = word.rsplit_once('@')?;
        let (number, name) = who.split_once('=').unwrap_or((who, ""));
        let way = place.find(['r', 'l', 'u', 'd'])?;
        let (x, y) = place[..way].split_once(',')?;
        let rest = &place[way + 1..];
        let end = rest.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(rest.len());
        Some(Leg {
            kind: match &rest[end..] {
                "" | "hidden" => "passive",
                kind => KINDS.into_iter().find(|&k| k == kind)?,
            },
            at: (x.parse().ok()?, y.parse().ok()?),
            turn: match place.as_bytes()[way] {
                b'r' => 0,
                b'u' => 90,
                b'l' => 180,
                _ => 270,
            },
            length: rest[..end].parse().ok()?,
            name: name.to_owned(),
            number: number.to_owned(),
            is_hidden: &rest[end..] == "hidden",
        })
    };
    read().unwrap_or_else(|| panic!("{word:?} is no pin"))
}

fn legs(words: &str) -> Legs {
    words.split_whitespace().map(leg).collect()
}

/// The part with its texts beside it if wires come from above and below, else above and below it.
fn sign(
    name: String,
    kind: Kind,
    shape: Shape,
    legs: Legs,
    others: Vec<(Shape, Legs)>,
) -> (String, String) {
    let (low, high) = shape.bounds();
    let from = |turn: u32| legs.iter().filter(move |l| l.turn == turn);
    let is_tall = from(270).next().is_some() && legs.iter().all(|l| l.at.0 <= high.0 + 2.54);
    let texts = if is_tall {
        let x = high.0 + 1.27;
        // Over and under a wire that comes from the right.
        let y = if from(180).any(|l| l.at.1.abs() < 1.27) { 2.54 } else { 1.27 };
        [Some(((x, y), "left")), Some(((x, -y), "left"))]
    } else {
        // Beside the wires.
        let beside = |turn| match from(turn).map(|l| l.at.0).reduce(f64::max) {
            Some(x) => (x + 1.27, "left"),
            None => ((low.0 + high.0) / 2.0, ""),
        };
        let (above, below) = (beside(270), beside(90));
        [Some(((above.0, high.1 + 1.27), above.1)), Some(((below.0, low.1 - 1.27), below.1))]
    };
    let is_drawn = kind.reference == "NT";
    Sign {
        name,
        reference: kind.reference,
        about: kind.about,
        keywords: kind.keywords,
        filters: kind.filters,
        tell: kind.tell,
        is_power: false,
        texts,
        is_drawn,
        shape,
        legs,
        others,
    }
    .file()
}

/// Those that stand in the table.
fn single() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in include_str!("device.txt").lines().filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        let [name, kind, pins, drawing, about, keywords, filters] = cells[..] else {
            panic!("{line:?} has {} cells", cells.len());
        };
        let (reference, tell) = kind.split_once(' ').expect("a reference and what pins say");
        let tell = match tell {
            "all" => Tell::All,
            "names" => Tell::Names,
            "numbers" => Tell::Numbers,
            _ => Tell::Nothing,
        };
        let stem = name.trim_end_matches('~');
        for is_full in [false, true] {
            if is_full && stem == name {
                continue;
            }
            let kind = Kind {
                reference,
                tell,
                about: format!("{about}{}", if is_full { ", filled" } else { "" }),
                keywords,
                filters,
            };
            let name = format!("{stem}{}", if is_full { "_Filled" } else { "" });
            out.push(sign(name, kind, draw(drawing, is_full), legs(pins), Vec::new()));
        }
    }
    out
}

/// All orders of these letters.
fn orders(letters: &str) -> Vec<String> {
    if letters.len() < 2 {
        return vec![letters.to_owned()];
    }
    let mut out = Vec::new();
    for (i, first) in letters.char_indices() {
        let rest: String =
            letters.char_indices().filter(|&(k, _)| k != i).map(|(_, c)| c).collect();
        out.extend(orders(&rest).into_iter().map(|r| format!("{first}{r}")));
    }
    out.sort();
    out.dedup();
    out
}

/// Two diodes in one case. How they are joined, and all orders of the pins.
fn two_diodes(out: &mut Vec<(String, String)>) {
    for (before, figure, what) in [
        ("D", "diode", "diodes"),
        ("D_Schottky", "schottky", "Schottky diodes"),
        ("D_Zener", "zener", "Zener diodes"),
    ] {
        for (join, letters, about) in [
            ("CommonAnode", "AKK", "anodes joined"),
            ("CommonCathode", "KAA", "cathodes joined"),
            ("Series", "ACK", "in series"),
        ] {
            if before == "D_Zener" && join == "Series" {
                continue;
            }
            for order in orders(letters) {
                for ending in ["", "_Parallel", "_Split"] {
                    let name = format!("{before}_Dual_{join}_{order}{ending}");
                    // The pin that both have.
                    let common = Some(match join {
                        "CommonAnode" => 'A',
                        "CommonCathode" => 'K',
                        _ => 'C',
                    });
                    let mut seen = 0;
                    let (mut first, mut second) = (String::new(), String::new());
                    for (i, c) in order.chars().enumerate() {
                        let number = i + 1;
                        let is_common = Some(c) == common;
                        // Of the two others the first of its kind, or the anode of two in series.
                        let is_first = if join == "Series" { c == 'A' } else { seen == 0 };
                        seen += usize::from(!is_common);
                        let word = if c == 'C' { "common".to_owned() } else { c.to_string() };
                        let place = match (ending, join, is_common, is_first) {
                            ("", _, true, _) => "0,-5.08u2.54",
                            ("", _, _, true) => "-7.62,0r3.81",
                            ("", ..) => "7.62,0l3.81",
                            ("_Parallel", "CommonCathode", true, _) => "5.08,0l2.54",
                            ("_Parallel", "CommonCathode", _, true) => "-5.08,2.54r2.54",
                            ("_Parallel", "CommonCathode", ..) => "-5.08,-2.54r2.54",
                            ("_Parallel", _, true, _) => "-5.08,0r2.54",
                            // In series the cathode is above.
                            ("_Parallel", _, _, one) if one != (join == "Series") => {
                                "5.08,2.54l2.54"
                            }
                            ("_Parallel", ..) => "5.08,-2.54l2.54",
                            (_, "CommonAnode", true, _) | (_, "CommonCathode", false, _) => {
                                "-3.81,0r2.54"
                            }
                            (_, "Series", false, _) => "-3.81,0r2.54",
                            _ => "3.81,0l2.54",
                        };
                        let list = if ending == "_Split" && !is_common && !is_first {
                            &mut second
                        } else {
                            &mut first
                        };
                        list.push_str(&format!("{number}={word}@{place} "));
                    }
                    let f = figure;
                    let node =
                        order.chars().position(|c| Some(c) == common).expect("one is common") + 1;
                    let (drawing, other) = match (ending, join) {
                        ("", "CommonAnode") => (
                            format!(
                                "@{f} -2.54,0; @{f} 2.54,0 180; l -1.27,0 1.27,0; l 0,0 0,-2.54; O 0,0"
                            ),
                            None,
                        ),
                        ("", "CommonCathode") => (
                            format!(
                                "@{f} -2.54,0 180; @{f} 2.54,0; l -1.27,0 1.27,0; l 0,0 0,-2.54; O 0,0"
                            ),
                            None,
                        ),
                        ("", _) => (
                            format!(
                                "@{f} -2.54,0 180; @{f} 2.54,0 180; l -1.27,0 1.27,0; l 0,0 0,-2.54; O 0,0"
                            ),
                            None,
                        ),
                        ("_Parallel", "CommonCathode") => (
                            format!(
                                "@{f} 0,2.54 180; @{f} 0,-2.54 180; l -2.54,2.54 -1.27,2.54; l -2.54,-2.54 -1.27,-2.54; \
                                     l 1.27,2.54 2.54,2.54 2.54,-2.54 1.27,-2.54; O 2.54,0"
                            ),
                            None,
                        ),
                        ("_Parallel", join) => {
                            let low = if join == "Series" { 0 } else { 180 };
                            (
                                format!(
                                    "@{f} 0,2.54 180; @{f} 0,-2.54 {low}; l 2.54,2.54 1.27,2.54; l 2.54,-2.54 1.27,-2.54; \
                                         l -1.27,2.54 -2.54,2.54 -2.54,-2.54 -1.27,-2.54; O -2.54,0"
                                ),
                                None,
                            )
                        }
                        // The second half says on which pin its other end is.
                        (_, "CommonAnode") => (
                            format!("@{f} 0,0 180"),
                            Some(format!("@{f} 0,0 180; O -1.27,0; T {node} -2.032,0.762 1.016")),
                        ),
                        (_, "CommonCathode") => (
                            format!("@{f} 0,0 180"),
                            Some(format!("@{f} 0,0 180; O 1.27,0; T {node} 2.032,0.762 1.016")),
                        ),
                        _ => (
                            format!("@{f} 0,0 180"),
                            Some(format!("@{f} 0,0; O 1.27,0; T {node} 2.032,0.762 1.016")),
                        ),
                    };
                    let kind = Kind {
                        reference: "D",
                        tell: Tell::Numbers,
                        about: format!(
                            "Two {what}, {about}, pins {}{}",
                            order.replace('C', "common ").trim(),
                            match ending {
                                "_Parallel" => ", drawn above each other",
                                "_Split" => ", drawn apart",
                                _ => "",
                            }
                        ),
                        keywords: "diode dual",
                        filters: "",
                    };
                    let others = other.map(|o| (draw(&o, false), legs(&second)));
                    out.push(sign(
                        name,
                        kind,
                        draw(&drawing, false),
                        legs(&first),
                        others.into_iter().collect(),
                    ));
                }
            }
        }
    }
}

/// Red, green and blue in one case, in all orders, and other cases with several.
fn colours(out: &mut Vec<(String, String)>) {
    let kind = |about: String| Kind {
        reference: "D",
        tell: Tell::Numbers,
        about,
        keywords: "LED light diode RGB colour",
        filters: "LED* LED_SMD:* LED_THT:*",
    };
    let height = |c: char| match c {
        'R' => 5.08,
        'G' => 0.0,
        _ => -5.08,
    };
    let three = "P -2.54,8.128 2.54,-6.858; @led 0,5.08; @led 0,0; @led 0,-5.08; T R 1.905,6.858 1.016; T G 1.905,1.778 1.016; \
                 T B 1.905,-3.302 1.016; l -2.54,5.08 2.54,5.08; l -2.54,0 2.54,0; l -2.54,-5.08 2.54,-5.08";
    for common in ['A', 'K'] {
        // Joined on the side of the one pin.
        let (side, x, way) = if common == 'A' { (2.032, 5.08, 'l') } else { (-2.032, -5.08, 'r') };
        let other = if common == 'A' { ('K', 'r') } else { ('A', 'l') };
        for order in orders(&format!("{common}BGR")) {
            let pins = order.chars().enumerate().map(|(i, c)| match c == common {
                true => format!("{}={c}@{x},0{way}2.54", i + 1),
                false => format!("{}={c}{}@{},{}{}2.54", i + 1, other.0, -x, height(c), other.1),
            });
            let pins = pins.collect::<Vec<_>>().join(" ");
            let drawing = format!("{three}; l {side},5.08 {side},-5.08; O {side},0");
            let drawing = drawing
                .replace("l -2.54,5.08 2.54,5.08", &format!("l {},5.08 {side},5.08", -x / 2.0))
                .replace("l -2.54,-5.08 2.54,-5.08", &format!("l {},-5.08 {side},-5.08", -x / 2.0));
            let what = if common == 'A' { "anode" } else { "cathode" };
            let about = format!("Red, green and blue LED, common {what}, pins {order}");
            out.push(sign(
                format!("LED_{order}"),
                kind(about),
                draw(&drawing, false),
                legs(&pins),
                vec![],
            ));
        }
    }
    let six = "1=RK@-5.08,5.08r2.54 2=GK@-5.08,0r2.54 3=BK@-5.08,-5.08r2.54 4=BA@5.08,-5.08l2.54 5=GA@5.08,0l2.54 6=RA@5.08,5.08l2.54";
    let about = "Red, green and blue LED, each with its own two pins".to_owned();
    out.push(sign("LED_RGB".into(), kind(about.clone()), draw(three, false), legs(six), vec![]));
    let pad = format!("{six} 7=PAD@0,-12.7u5.08");
    let drawing = format!("{three}; L -2.54,-7.62 2.54,-7.62");
    out.push(sign(
        "LED_RGB_EP".into(),
        kind(format!("{about}, with a pad for the heat")),
        draw(&drawing, false),
        legs(&pad),
        vec![],
    ));

    let round = "E 0,0 4.572";
    for order in ["AAK", "AKA", "KAK", "KKA"] {
        // The one of which there is only one stands alone on the left.
        let alone = if order.matches('A').count() == 1 { 'A' } else { 'K' };
        let mut seen = 0;
        let pins = order.chars().enumerate().map(|(i, c)| {
            if c == alone {
                return format!("{}={c}@-7.62,0r3.048", i + 1);
            }
            seen += 1;
            format!("{}={c}{seen}@7.62,{}l3.81", i + 1, if seen == 1 { 2.54 } else { -2.54 })
        });
        let pins = pins.collect::<Vec<_>>().join(" ");
        let turn = if alone == 'A' { " m" } else { "" };
        let drawing = format!(
            "{round}; @led 0,2.54{turn}; @diode 0,-2.54{turn}; l -4.572,0 -2.54,0; l -1.27,2.54 -2.54,2.54 -2.54,-2.54 -1.27,-2.54; \
             l 1.27,2.54 3.81,2.54; l 1.27,-2.54 3.81,-2.54; O -2.54,0"
        );
        let kind = kind(format!("Two LEDs in one case, pins {order}"));
        out.push(sign(
            format!("LED_Dual_{order}"),
            kind,
            draw(&drawing, false),
            legs(&pins),
            vec![],
        ));
    }
    for (order, places) in [
        ("AAKK", ["l1", "l2", "r1", "r2"]),
        ("AKAK", ["l1", "r1", "l2", "r2"]),
        ("AKKA", ["l1", "r1", "r2", "l2"]),
        ("KAKA", ["l1", "r1", "l2", "r2"]),
    ] {
        let pins = order.chars().zip(places).enumerate().map(|(i, (c, place))| {
            let (side, row) = place.split_at(1);
            let y = if row == "1" { 2.54 } else { -2.54 };
            let place =
                if side == "l" { format!("-7.62,{y}r3.048") } else { format!("7.62,{y}l3.81") };
            format!("{}={c}{row}@{place}", i + 1)
        });
        let pins = pins.collect::<Vec<_>>().join(" ");
        let turn = if order.starts_with('A') { " m" } else { "" };
        let drawing = format!(
            "{round}; @led 0,2.54{turn}; @diode 0,-2.54{turn}; l -4.572,2.54 -1.27,2.54; l -4.572,-2.54 -1.27,-2.54; \
             l 1.27,2.54 3.81,2.54; l 1.27,-2.54 3.81,-2.54"
        );
        out.push(sign(
            format!("LED_Dual_{order}"),
            kind(format!("Two LEDs in one case, pins {order}")),
            draw(&drawing, false),
            legs(&pins),
            vec![],
        ));
    }
    let drawing = format!(
        "{round}; @led 0,2.54; @diode 0,-2.54 180; l -4.572,0 -2.54,0; l -1.27,2.54 -2.54,2.54 -2.54,-2.54 -1.27,-2.54; \
         l 1.27,2.54 2.54,2.54 2.54,-2.54 1.27,-2.54; l 2.54,0 4.572,0; O -2.54,0; O 2.54,0"
    );
    let pins = legs("1=KA@7.62,0l3.81 2=AK@-7.62,0r3.048");
    out.push(sign(
        "LED_Dual_Bidirectional".into(),
        kind("Two LEDs against each other on two pins".into()),
        draw(&drawing, false),
        pins,
        vec![],
    ));
}

/// Transistors with numbers at their pins, in the orders in which cases have them.
fn transistors(out: &mut Vec<(String, String)>) {
    // The drawing, what it is, orders, and per letter its name and place.
    let upper = "2.54,5.08d2.54";
    let lower = "2.54,-5.08u2.54";
    let gate = "-5.08,0r5.334input";
    let fet = [('D', "D", upper), ('S', "S", lower), ('G', "G", gate)];
    let igbt = [('C', "C", upper), ('E', "E", lower), ('G', "G", gate)];
    let thyristor = [
        ('A', "A", "0,3.81d2.54"),
        ('K', "K", "0,-3.81u2.54"),
        ('G', "G", "-3.81,-2.54r2.54input"),
    ];
    let light = [('C', "C", upper), ('E', "E", lower), ('B', "B", "-5.08,0r5.08input")];
    let all_fets = "DGS DSG GDS GSD SDG SGD";
    let families: [(&str, &str, &str, &str, &str, [(char, &str, &str); 3]); 5] = [
        ("Q_NJFET", "Q", "N-channel JFET", all_fets, "@njfet 0,0", fet),
        ("Q_PJFET", "Q", "P-channel JFET", all_fets, "@pjfet 0,0", fet),
        ("Q_NIGBT", "Q", "N-channel IGBT", "CEG CGE ECG ECGC EGC GCE GCEC GEC", "@nigbt 0,0", igbt),
        ("Q_SCR", "D", "Thyristor", "AGK AKG GAK GKA KAG KGA", "@scr 0,0", thyristor),
        ("Q_Photo_NPN", "Q", "Phototransistor", " CE EC CBE EBC", "@photonpn 0,0", light),
    ];
    for (stem, reference, what, orders, drawing, places) in families {
        for order in orders.split(' ') {
            let real = if order.is_empty() { "CE" } else { order };
            let mut had = Vec::new();
            let pins = real.chars().enumerate().map(|(i, c)| {
                let (_, name, place) =
                    places.iter().find(|p| p.0 == c).expect("a letter with a place");
                // The metal of the case is the collector once more.
                let place = if had.contains(&c) { "5.08,5.08d2.54" } else { place };
                had.push(c);
                format!("{}={name}@{place}", i + 1)
            });
            let pins = pins.collect::<Vec<_>>().join(" ");
            let mut drawing = drawing.to_owned();
            if order.len() == 4 {
                drawing.push_str("; l 2.54,2.54 5.08,2.54; O 2.54,2.54");
            }
            if real.contains('B') {
                drawing.push_str("; l 0,0 0.635,0");
            }
            let kind = Kind {
                reference,
                tell: Tell::Numbers,
                about: format!("{what}, pins {real}"),
                keywords: "transistor",
                filters: "",
            };
            let name = if order.is_empty() { stem.to_owned() } else { format!("{stem}_{order}") };
            out.push(sign(name, kind, draw(&drawing, false), legs(&pins), vec![]));
        }
    }
    for (letter, figure) in [('N', "nujt"), ('P', "pujt")] {
        let kind = Kind {
            reference: "Q",
            tell: Tell::Numbers,
            about: format!("{letter}-channel unijunction transistor, pins B2, E, B1"),
            keywords: "transistor UJT",
            filters: "",
        };
        let pins = legs(&format!("1=B2@{upper} 2=E@-5.08,0r2.54input 3=B1@{lower}"));
        out.push(sign(
            format!("Q_{letter}UJT_BEB"),
            kind,
            draw(&format!("@{figure} 0,0"), false),
            pins,
            vec![],
        ));
    }
}

/// Two coils on one core.
fn coupled(out: &mut Vec<(String, String)>) {
    for (core, bars, what) in [
        ("", "", ""),
        ("_Ferrite", "ferrite", " on a ferrite core"),
        ("_Iron", "iron", " on an iron core"),
    ] {
        for is_small in [false, true] {
            for order in ["", "1243", "1324", "1342", "1423"] {
                // Numbers at the upper left, upper right, lower left and lower right end.
                let numbers = match order {
                    "" => ["1", "2", "3", "4"],
                    "1243" => ["1", "2", "4", "3"],
                    "1324" => ["1", "3", "2", "4"],
                    "1342" => ["1", "3", "4", "2"],
                    _ => ["1", "4", "2", "3"],
                };
                let (x, y, length) =
                    if is_small { (2.54, 1.27, 0.508) } else { (5.08, 2.54, 2.54) };
                let places = [(-x, y, 'r'), (x, y, 'l'), (-x, -y, 'r'), (x, -y, 'l')];
                let pins = numbers.iter().zip(places);
                let pins = pins.map(|(n, (x, y, way))| format!("{n}={n}@{x},{y}{way}{length}"));
                let pins = pins.collect::<Vec<_>>().join(" ");
                let size = if is_small { 0.8 } else { 1.0 };
                // A coil bulges away from the core.
                let mut drawing = format!("@coil 0,{y} 90 m *{size}; @coil 0,-{y} 90 *{size}");
                drawing = drawing.replace("90 m", "90");
                drawing =
                    drawing.replace(&format!("@coil 0,-{y} 90"), &format!("@coil 0,-{y} -90"));
                let (half, off) = (2.54 * size, if is_small { 0.254 } else { 0.508 });
                for side in [-off, off] {
                    match bars {
                        "iron" => drawing.push_str(&format!("; L -{half},{side} {half},{side}")),
                        "ferrite" => {
                            for i in 0..4 {
                                let from = -half + f64::from(i) * half * 0.55;
                                drawing.push_str(&format!(
                                    "; L {from:.4},{side} {:.4},{side}",
                                    from + half * 0.35
                                ));
                            }
                        }
                        _ => {}
                    }
                }
                drawing.push_str(&format!(
                    "; O {},{}; O {},{}",
                    -half * 0.85,
                    y - 0.6 * size,
                    -half * 0.85,
                    0.6 * size - y
                ));
                let kind = Kind {
                    reference: "L",
                    tell: Tell::Numbers,
                    about: format!(
                        "Two coupled coils{what}{}{}",
                        if is_small { ", small" } else { "" },
                        if order.is_empty() {
                            String::new()
                        } else {
                            format!(", ends in the order {order}")
                        }
                    ),
                    keywords: "inductor choke coupled transformer",
                    filters: "Choke_* *Coil* Inductor_* L_*",
                };
                let name = format!(
                    "L{core}_Coupled{}{}{order}",
                    if is_small { "_Small" } else { "" },
                    if order.is_empty() { "" } else { "_" }
                );
                out.push(sign(name, kind, draw(&drawing, false), legs(&pins), vec![]));
            }
        }
    }
}

/// Several resistors or capacitors in one case.
fn networks(out: &mut Vec<(String, String)>) {
    const ONE_ROW: &str = "R?Array?SIP*";
    let words: &'static str = "R network parallel array";
    let row = |n: usize| -STEP * (n / 2) as f64;
    let is_even = |n: usize| usize::from(n.is_multiple_of(2));
    for n in 3..=13 {
        let x = |i: usize| row(n) + STEP * i as f64;
        for (ending, zigzag) in [("", false), ("_US", true)] {
            let mut pins = format!("1=common@{},5.08d2.54", x(0));
            let mut drawing = format!(
                "P {},2.54 {},-3.81; l {},2.54 {},1.778; l {},1.778 {},1.778",
                x(0) - 1.27,
                x(n - 1) + 1.27,
                x(0),
                x(0),
                x(0),
                x(n - 1)
            );
            for i in 0..n {
                pins.push_str(&format!(" {}=R{}@{},-5.08u1.27", i + 2, i + 1, x(i)));
                drawing.push_str(&match zigzag {
                    true => format!("; @zig {},-1.016 *0.8", x(i)),
                    false => format!("; R {},1.016 {},-3.048", x(i) - 0.762, x(i) + 0.762),
                });
                drawing.push_str(&format!(
                    "; l {},1.778 {},1.016; l {},-3.048 {},-3.81",
                    x(i),
                    x(i),
                    x(i),
                    x(i)
                ));
                if i + 1 < n {
                    drawing.push_str(&format!("; O {},1.778", x(i)));
                }
            }
            let kind = Kind {
                reference: "RN",
                tell: Tell::Numbers,
                about: format!(
                    "{n} resistors with one end on a common pin{}",
                    if zigzag { ", zigzag" } else { "" }
                ),
                keywords: words,
                filters: ONE_ROW,
            };
            out.push(sign(
                format!("R_Network{n:02}{ending}"),
                kind,
                draw(&drawing, false),
                legs(&pins),
                vec![],
            ));
        }
        let half = |k: usize| legs(&format!("{}=R{k}.2@0,-3.81u1.27", k + 1));
        let mut first = legs("1=R1@0,3.81d1.27");
        first.extend(half(1));
        // The other ones say that their upper end is pin 1.
        let other = "@res 0,0; O 0,2.54; T 1 0.762,3.175 1.016";
        let kind = Kind {
            reference: "RN",
            tell: Tell::Numbers,
            about: format!("{n} resistors with one end on a common pin, drawn apart"),
            keywords: words,
            filters: ONE_ROW,
        };
        let others = (2..=n).map(|k| (draw(other, false), half(k))).collect();
        out.push(sign(
            format!("R_Network{n:02}_Split"),
            kind,
            draw("@res 0,0", false),
            first,
            others,
        ));
    }
    for n in 4..=8 {
        let x = |i: usize| row(n) + STEP * i as f64;
        let mut pins = format!("1=common@{},-5.08u2.54", x(0));
        let mut drawing = format!(
            "P {},2.54 {},-2.54; l {},-2.54 {},-1.778; l {},-1.778 {},-1.778",
            x(0) - 1.27,
            x(n - 1) + 1.27,
            x(0),
            x(0),
            x(0),
            x(n - 1)
        );
        for i in 0..n {
            pins.push_str(&format!(" {}=C{}@{},5.08d2.54", i + 2, i + 1, x(i)));
            drawing.push_str(&format!(
                "; @cap {x},0.381 *0.5; l {x},2.54 {x},0.762; l {x},0 {x},-1.778",
                x = x(i)
            ));
        }
        let kind = Kind {
            reference: "CN",
            tell: Tell::Numbers,
            about: format!("{n} capacitors with one end on a common pin"),
            keywords: "C network parallel array",
            filters: "C?Array?SIP*",
        };
        out.push(sign(
            format!("C_Network{n:02}"),
            kind,
            draw(&drawing, false),
            legs(&pins),
            vec![],
        ));
    }
    let kind = |about: String, filters| Kind {
        reference: "RN",
        tell: Tell::Numbers,
        about,
        keywords: "R network parallel isolated array",
        filters,
    };
    for n in 2..=11 {
        let x = |i: usize| row(n) + STEP * i as f64;
        const TWO_ROWS: &str = "DIP* SOIC* R*Array*Concave* R*Array*Convex* MSOP*";
        // Across from each other.
        let mut pins = String::new();
        let mut drawing = format!("P {},2.54 {},-2.54", x(0) - 1.27, x(n - 1) + 1.27);
        for i in 0..n {
            let x = x(i);
            pins.push_str(&format!(
                "{}=R{k}.1@{x},-5.08u2.54 {}=R{k}.2@{x},5.08d2.54 ",
                i + 1,
                2 * n - i,
                k = i + 1
            ));
            drawing.push_str(&format!(
                "; @res {x},0 *0.75; l {x},2.54 {x},1.905; l {x},-2.54 {x},-1.905"
            ));
        }
        let about = format!("{n} separate resistors, ends across from each other");
        out.push(sign(
            format!("R_Pack{n:02}"),
            kind(about.clone(), TWO_ROWS),
            draw(&drawing, false),
            legs(&pins),
            vec![],
        ));
        let half = |k: usize| {
            legs(&format!("{k}=R{k}.1@0,-3.81u1.27 {}=R{k}.2@0,3.81d1.27", 2 * n + 1 - k))
        };
        let others = (2..=n).map(|k| (draw("@res 0,0", false), half(k))).collect();
        out.push(sign(
            format!("R_Pack{n:02}_Split"),
            kind(format!("{about}, drawn apart"), TWO_ROWS),
            draw("@res 0,0", false),
            half(1),
            others,
        ));
        if n > 7 {
            continue;
        }
        // All ends in one row.
        let start = -STEP * (n / 2 * 3 - is_even(n)) as f64;
        let mut pins = String::new();
        let mut drawing =
            format!("P {},2.54 {},-1.27", start - 1.27, start + STEP * (3 * n - 2) as f64 + 1.27);
        for i in 0..n {
            let (a, b) = (start + STEP * (3 * i) as f64, start + STEP * (3 * i + 1) as f64);
            pins.push_str(&format!(
                "{}=R{k}.1@{a},-5.08u3.81 {}=R{k}.2@{b},-5.08u3.81 ",
                2 * i + 1,
                2 * i + 2,
                k = i + 1
            ));
            drawing.push_str(&format!("; R {},1.397 {},-0.889; l {b},-1.27 {b},1.905 {a},1.905 {a},1.397; l {a},-0.889 {a},-1.27", a - 0.508, a + 0.508));
        }
        let about = format!("{n} separate resistors, all ends in one row");
        out.push(sign(
            format!("R_Pack{n:02}_SIP"),
            kind(about.clone(), ONE_ROW),
            draw(&drawing, false),
            legs(&pins),
            vec![],
        ));
        let half = |k: usize| {
            legs(&format!("{}=R{k}.1@0,-3.81u1.27 {}=R{k}.2@0,3.81d1.27", 2 * k - 1, 2 * k))
        };
        let others = (2..=n).map(|k| (draw("@res 0,0", false), half(k))).collect();
        out.push(sign(
            format!("R_Pack{n:02}_SIP_Split"),
            kind(format!("{about}, drawn apart"), ONE_ROW),
            draw("@res 0,0", false),
            half(1),
            others,
        ));
    }
    for n in 2..=11 {
        // Each pin below is the middle of a divider between the two common ones.
        let x = |i: usize| 2.0 * row(n) + 2.0 * STEP * i as f64;
        let end = x(n - 1) + STEP;
        let mut pins = format!("1=COM1@{},7.62d2.54", x(0));
        let mut drawing = format!(
            "P {},5.08 {},-5.08; l {},5.08 {},4.445; l {},4.445 {},4.445; l {end},5.08 {end},-4.445; l {},-4.445 {end},-4.445",
            x(0) - 1.27,
            end + 1.27,
            x(0),
            x(0),
            x(0),
            x(n - 1),
            x(0) + STEP
        );
        for i in 0..n {
            let (a, b) = (x(i), x(i) + STEP);
            pins.push_str(&format!(" {}=R{}@{a},-7.62u2.54", i + 2, i + 1));
            drawing.push_str(&format!(
                "; l {a},4.445 {a},3.556; R {},3.556 {},0.762; l {a},0.762 {a},-5.08; l {a},0 {b},0 {b},-0.762; R {},-0.762 {},-3.556; l {b},-3.556 {b},-4.445; O {a},0",
                a - 0.762, a + 0.762, b - 0.762, b + 0.762
            ));
        }
        // The line of the second common pin goes up beside the last divider.
        drawing = drawing.replace(
            &format!("l {end},5.08 {end},-4.445"),
            &format!(
                "l {end},5.08 {end},1.27 {},1.27 {},-4.445 {end},-4.445",
                end + 1.016,
                end + 1.016
            ),
        );
        pins.push_str(&format!(" {}=COM2@{end},7.62d2.54", n + 2));
        let mut kind = kind(format!("{n} voltage dividers between two common pins"), ONE_ROW);
        kind.keywords = "R network divider array";
        out.push(sign(
            format!("R_Network_Dividers_x{n:02}_SIP"),
            kind,
            draw(&drawing, false),
            legs(&pins),
            vec![],
        ));
    }
    let half = |a: usize| {
        legs(&format!(
            "{a}={a}@0,3.81d1.27 {b}={b}@3.81,0l1.27 {c}={c}@0,-3.81u1.27",
            b = a + 1,
            c = a + 2
        ))
    };
    let kind = Kind {
        reference: "RV",
        tell: Tell::Numbers,
        about: "Two potentiometers on one axis, drawn apart".to_owned(),
        keywords: "variable resistor stereo",
        filters: "Potentiometer*",
    };
    let drawing = || draw("@res 0,0; @wiper 0,0", false);
    out.push(sign(
        "R_Potentiometer_Dual_Separate".into(),
        kind,
        drawing(),
        half(1),
        vec![(drawing(), half(4))],
    ));
}

pub(crate) fn all() -> Vec<(String, String)> {
    let mut out = single();
    two_diodes(&mut out);
    colours(&mut out);
    transistors(&mut out);
    coupled(&mut out);
    networks(&mut out);
    out
}
