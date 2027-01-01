//! Designs that nobody drew: schematics put together by chance from circuits that are right, to try the whole way to the
//! finished board. The same seed gives the same design on every machine.
//!
//! Three kinds take turns. [`Kind::List`] is what a person could ask for, by [`crate::list`]. [`Kind::Mix`] puts any
//! circuits side by side, sensible or not, with any supplies. [`Kind::Supplies`] is nothing but power.
//! Every output goes to one net only, every input is driven, and what is left over goes to connectors, so a fault that
//! is found on the way is one of ours.

mod circuit;
mod luck;

pub use circuit::{Circuit, SIZES, Size, Wants, circuits};
pub use luck::Luck;

use crate::Refusal;
use crate::list::plate::{Legs, Plate, To, V33, bit, capacitor, net, resistor};
use crate::list::{CHOICES, Column, Group, List, Piece, carry_out, draw as draw_list, power};
use crate::ready::{self, Ready, Supply, UsbC, Wish};
use ecad_schematic::{Design, Shape};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Kind {
    List,
    Mix,
    Supplies,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::List, Kind::Mix, Kind::Supplies];

    pub fn name(self) -> &'static str {
        match self {
            Kind::List => "list",
            Kind::Mix => "mix",
            Kind::Supplies => "supplies",
        }
    }
}

/// What a seed became.
#[derive(Clone, Debug)]
pub struct Told {
    pub kind: Kind,
    /// What is on it, in one line.
    pub what: String,
    /// More options for `ecad make`.
    pub options: Vec<String>,
    /// The project, which can hold rules of its own.
    pub project: String,
}

/// Which kind a seed is: of ten designs three are lists, six are mixes and one is all power.
pub fn kind(seed: u64) -> Kind {
    match seed % 10 {
        0 | 3 | 7 => Kind::List,
        5 => Kind::Supplies,
        _ => Kind::Mix,
    }
}

/// Draws the design of a seed on a schematic that has nothing on it yet.
pub fn draw(design: &mut Design, seed: u64) -> Result<Told, Refusal> {
    let mut luck = Luck::new(seed);
    let kind = kind(seed);
    let what = match kind {
        Kind::List => list(design, &mut luck)?,
        Kind::Mix => mix(design, &mut luck)?,
        Kind::Supplies => supplies(design, &mut luck)?,
    };
    let options = wishes(design.parts.len(), &mut luck);
    Ok(Told { kind, what, options, project: project(&mut luck) })
}

/// What a person may ask of the board. Most ask for nothing.
fn wishes(parts: usize, luck: &mut Luck) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if luck.percent(10) {
        out.extend(["--layers", ["2", "4", "6"][luck.below(3)]].map(str::to_owned));
    }
    if luck.percent(8) {
        // So much room that all parts fit, or nobody could say whose fault it is.
        let side = (parts as f64 * 160.0 + 3500.0).sqrt().ceil();
        let (long, short) = ((side * 1.3).ceil(), (side * 0.85).ceil());
        let shape = match luck.below(4) {
            0 => format!("circle {}", (side * 1.25).ceil()),
            1 => format!("{long}x{short} r3"),
            2 => format!("{}x{}", (side * 1.8).ceil(), (side * 0.65).ceil()),
            _ => format!("{short}x{long}"),
        };
        out.extend(["--shape".to_owned(), shape]);
    }
    out
}

/// A project file. A few ask for wide tracks and large vias, as people do who etch their boards at home. The gap stays what the
/// pads of small packages have between them.
fn project(luck: &mut Luck) -> String {
    let rules = if luck.percent(6) {
        r#",
  "board": { "design_settings": { "rules": { "min_clearance": 0.15, "min_track_width": 0.25 } } },
  "net_settings": {
    "classes": [ { "name": "Default", "clearance": 0.15, "track_width": 0.3, "via_diameter": 0.8, "via_drill": 0.4 } ],
    "meta": { "version": 4 }
  }"#
    } else {
        ""
    };
    let head = r#"{ "meta": { "filename": "d.kicad_pro", "version": 1 }"#;
    format!("{head}{rules} }}\n")
}

fn list(design: &mut Design, luck: &mut Luck) -> Result<String, Refusal> {
    // Some lists ask for what no processor has the pins for, or more than the supply can give. Those are taken back a bit.
    for _ in 0..50 {
        let mut wanted = List::default();
        let most = luck.from_to(1, 9);
        for _ in 0..most {
            let Some(choice) = luck.one(CHOICES) else { break };
            // The large numbers are rare, as they are in life.
            let many = if luck.percent(70) { 1 } else { luck.from_to(1, choice.most) };
            let _ = wanted.set(choice.key, many.min(choice.most));
        }
        if luck.percent(50) {
            wanted.cell = [100.0, 250.0, 500.0, 1200.0, 2000.0, 5000.0][luck.below(6)];
        }
        if CHOICES.iter().filter(|c| c.group != Group::Processor).all(|c| c.key == "usb" || !wanted.has(c.key)) {
            continue;
        }
        if wanted.complete().is_err() || crate::list::attempt(&wanted).is_err() {
            continue;
        }
        draw_list(design, &wanted)?;
        return Ok(format!("{}: {}", wanted.processor().unwrap_or_default(), wanted.text()));
    }
    Err(Refusal::No("fifty lists in a row could not be drawn"))
}

/// A supply that circuits can live on.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Rail {
    name: &'static str,
    volts: f64,
    sign: &'static str,
}

const RAILS: [Rail; 3] = [
    Rail { name: "3V3", volts: 3.3, sign: "power:+3V3" },
    Rail { name: "5V", volts: 5.0, sign: "power:+5V" },
    Rail { name: "12V", volts: 12.0, sign: "power:+12V" },
];

fn rail(name: &str) -> Option<Rail> {
    RAILS.iter().find(|r| r.name == name).copied()
}

fn piece(ready: Ready, joins: Vec<(&'static str, To)>, column: Column) -> Piece {
    Piece { ready, joins, column }
}

/// Where the power comes from: blocks, and the sign and the range of what they give.
fn source(luck: &mut Luck, highest: f64, legs: &Legs) -> Result<(Vec<Piece>, To, (f64, f64), String), Refusal> {
    let way = if highest > 5.0 { luck.from_to(1, 2) } else { luck.below(4) };
    Ok(match way {
        0 => {
            let joins = vec![("VBUS", power::VBUS)];
            (vec![piece(ready::usb_c(UsbC { data: false }), joins, Column::Power)], power::VBUS, (4.5, 5.5), "USB".into())
        }
        1 => (vec![piece(power::plug(legs)?, Vec::new(), Column::Power)], power::PLUG, (if highest > 5.0 { 13.5 } else { 7.0 }, 24.0), "a plug of 7 to 24 V".into()),
        2 => {
            let (low, high) = if highest > 5.0 { (14.0, 28.0) } else { [(7.0, 9.6), (10.5, 14.7), (20.0, 28.8), (6.5, 6.5)][luck.below(4)] };
            (vec![piece(jack(legs)?, Vec::new(), Column::Power)], power::PLUG, (low, high), format!("a jack with {low} to {high} V"))
        }
        _ => {
            // Somebody else makes the supplies, and they come in over a connector.
            (Vec::new(), To::Open, (0.0, 0.0), "supplies from outside".into())
        }
    })
}

/// A round jack with a fuse and a diode.
fn jack(legs: &Legs) -> Result<Ready, Refusal> {
    let mut p = Plate::new(legs);
    let why = "takes the plug of a power supply";
    p.chip(&bit("Connector:Barrel_Jack", "DC in", "Connector_BarrelJack:BarrelJack_Horizontal", "Power input", why), &[("1", net("JACK")), ("2", To::Ground)])?;
    p.hang(net("JACK"), vec![
        (bit("Device:Fuse", "3A", "Fuse:Fuse_1206_3216Metric", "Fuse", "goes before the cable does"), net("FUSED")),
        (bit("Diode:SS34", "SS34", "Diode_SMD:D_SMA", "Polarity diode", "keeps plus and minus from being swapped"), power::PLUG),
    ])?;
    p.hang(power::PLUG, vec![(bit("Device:C_Polarized", "100uF 35V", "Capacitor_SMD:CP_Elec_8x10", "Input capacitor", "takes the jump when it is plugged in"), To::Ground)])?;
    p.flag(power::PLUG);
    let below = p.below();
    Ok(Ready::new("Jack".into(), "Power from a round plug".into(), Vec::new(), p.d, below))
}

/// A row of two or more pins: its symbol by their number, and the footprints that fit.
const ROWS: [(&str, usize); 10] = [
    ("Connector_Generic:Conn_01x02", 2),
    ("Connector_Generic:Conn_01x03", 3),
    ("Connector_Generic:Conn_01x04", 4),
    ("Connector_Generic:Conn_01x05", 5),
    ("Connector_Generic:Conn_01x06", 6),
    ("Connector_Generic:Conn_01x08", 8),
    ("Connector_Generic:Conn_01x10", 10),
    ("Connector_Generic:Conn_02x07_Odd_Even", 14),
    ("Connector_Generic:Conn_02x10_Odd_Even", 20),
    ("Connector_Generic:Conn_02x20_Odd_Even", 40),
];

fn fitting(pins: usize, luck: &mut Luck) -> String {
    let forms: &[&str] = match pins {
        14 => &["Connector_PinHeader_2.54mm:PinHeader_2x07_P2.54mm_Vertical", "Connector_IDC:IDC-Header_2x07_P2.54mm_Vertical"],
        20 => &["Connector_PinHeader_2.54mm:PinHeader_2x10_P2.54mm_Vertical", "Connector_PinHeader_1.27mm:PinHeader_2x10_P1.27mm_Vertical_SMD"],
        40 => &["Connector_PinHeader_2.54mm:PinHeader_2x20_P2.54mm_Vertical", "Connector_PinSocket_2.54mm:PinSocket_2x20_P2.54mm_Vertical"],
        2..=6 => &[
            "Connector_PinHeader_2.54mm:PinHeader_1x0N_P2.54mm_Vertical", "Connector_PinHeader_2.54mm:PinHeader_1x0N_P2.54mm_Horizontal",
            "Connector_PinSocket_2.54mm:PinSocket_1x0N_P2.54mm_Vertical", "Connector_JST:JST_PH_BNB-PH-K_1x0N_P2.00mm_Vertical",
            "Connector_JST:JST_XH_BNB-XH-A_1x0N_P2.50mm_Vertical", "Connector_JST:JST_SH_SM0NB-SRSS-TB_1x0N-1MP_P1.00mm_Horizontal",
            "TerminalBlock_Phoenix:TerminalBlock_Phoenix_MKDS-1,5-N-5.08_1x0N_P5.08mm_Horizontal",
        ],
        8 => &["Connector_PinHeader_2.54mm:PinHeader_1x08_P2.54mm_Vertical", "Connector_PinSocket_2.54mm:PinSocket_1x08_P2.54mm_Vertical"],
        _ => &["Connector_PinHeader_2.54mm:PinHeader_1x10_P2.54mm_Vertical", "Connector_PinSocket_2.54mm:PinSocket_1x10_P2.54mm_Vertical"],
    };
    luck.one(forms).map(|f| f.replace('N', &pins.to_string())).unwrap_or_default()
}

/// Leads nets to the outside, with ground and, if there is room, the supplies.
fn rows(mut nets: Vec<(String, Wants)>, rails: &[Rail], luck: &mut Luck, legs: &Legs) -> Result<Vec<Piece>, Refusal> {
    let mut out = Vec::new();
    while !nets.is_empty() {
        let most = luck.from_to(2, 40);
        let take = nets.len().min(most.saturating_sub(1).max(1));
        let some: Vec<(String, Wants)> = nets.drain(..take).collect();
        let Some(&(symbol, count)) = ROWS.iter().find(|r| r.1 > some.len()).or(ROWS.last()) else { break };
        let numbers: Vec<String> = (1..=count).map(|n| n.to_string()).collect();
        let mut pins = numbers.iter().map(String::as_str);
        let mut joins: Vec<(&str, To)> = Vec::new();
        joins.extend(pins.next().map(|n| (n, To::Ground)));
        for (name, wants) in &some {
            // Seen from the connector it is the other way round.
            let shape = match wants {
                Wants::In | Wants::Volts => Shape::Output,
                Wants::Out | Wants::Gives => Shape::Input,
                _ => Shape::Bidirectional,
            };
            joins.extend(pins.next().map(|n| (n, To::Port(name.clone(), shape))));
        }
        let mut more = rails.iter().map(|r| To::Supply(r.sign)).cycle();
        for (i, n) in pins.enumerate() {
            let to = match i % 3 {
                0 if !rails.is_empty() => more.next().unwrap_or(To::Ground),
                1 => To::Ground,
                _ => To::Open,
            };
            joins.push((n, to));
        }
        let mut p = Plate::new(legs);
        let footprint: &'static str = Box::leak(fitting(count, luck).into_boxed_str());
        p.chip(&bit(symbol, "To the outside", footprint, "Connector", "leads lines to the outside"), &joins)?;
        let below = p.below();
        out.push(piece(Ready::new("To the outside".into(), "Lines that go to the outside".into(), Vec::new(), p.d, below), Vec::new(), Column::Rest));
    }
    Ok(out)
}

/// A connector over which supplies come in.
fn fed(rails: &[Rail], luck: &mut Luck, legs: &Legs) -> Result<Ready, Refusal> {
    let mut p = Plate::new(legs);
    let count = rails.len() + 1;
    let &(symbol, count) = ROWS.iter().find(|r| r.1 >= count).ok_or(Refusal::No("there is no row of so many pins"))?;
    let numbers: Vec<String> = (1..=count).map(|n| n.to_string()).collect();
    let joins: Vec<(&str, To)> = numbers.iter().enumerate().map(|(i, n)| (n.as_str(), rails.get(i).map_or(To::Ground, |r| To::Supply(r.sign)))).collect();
    let footprint: &'static str = Box::leak(fitting(count, luck).into_boxed_str());
    p.chip(&bit(symbol, "Power in", footprint, "Power input", "takes the supplies that another board makes"), &joins)?;
    for r in rails {
        p.stores(&To::Supply(r.sign), &[("10uF 25V X5R", "steadies what comes in")])?;
        p.flag(To::Supply(r.sign));
    }
    let below = p.below();
    Ok(Ready::new("Power from outside".into(), "Supplies that another board makes".into(), Vec::new(), p.d, below))
}

/// A supply for this, by any wish, and with less current if so much can not be.
fn supply(input: (f64, f64), output: f64, luck: &mut Luck) -> Option<(Ready, f64)> {
    let wish = [Wish::Balanced, Wish::Quiet, Wish::Cool, Wish::Small, Wish::Cheap][luck.below(5)];
    let most = [0.1, 0.3, 0.5, 1.0, 2.0, 3.0];
    let from = luck.from_to(1, most.len());
    most[..from].iter().rev().find_map(|&current| {
        let all = ready::offers(Supply { input, output, current, ambient: 40.0 }, wish).ok()?;
        // Not always the best one: people take the others, too.
        let pick = if luck.percent(70) { 0 } else { luck.below(all.len()) };
        all.into_iter().nth(pick).map(|o| (o.ready, current))
    })
}

/// How nets are called. Nobody keeps people from writing anything there.
fn named(name: &str, style: usize, number: usize) -> String {
    match style {
        0 | 1 => format!("{name}_{number}"),
        2 => format!("{} {number}", name.to_lowercase()),
        3 => format!("~{{{name}}}{number}"),
        4 => format!("Größe {name}°{number}"),
        5 => format!("{name}-{number}+"),
        _ => format!("{name}.{number} (a long name, as people write who like to be exact)"),
    }
}

fn mix(design: &mut Design, luck: &mut Luck) -> Result<String, Refusal> {
    let all = circuits()?;
    let legs = Legs::new();
    // Many small ones, few large ones.
    let count = match luck.below(10) {
        0..=4 => luck.from_to(1, 4),
        5..=8 => luck.from_to(4, 9),
        _ => luck.from_to(9, 20),
    };
    let sizes = if luck.percent(85) { 3 } else { 4 };
    let size = *luck.one(&SIZES[..sizes]).ok_or(Refusal::No("there are no sizes"))?;
    let mut chosen: Vec<(&Circuit, Option<Rail>)> = Vec::new();
    while chosen.len() < count {
        let circuit = luck.one(all).ok_or(Refusal::No("there are no circuits"))?;
        let rail = luck.one(&circuit.rails).and_then(|r| rail(r));
        // Now and then the same one several times.
        let times = if luck.percent(15) { luck.from_to(2, 8) } else { 1 };
        chosen.extend(std::iter::repeat_n((circuit, rail), times.min(count - chosen.len())));
    }
    let rails: Vec<Rail> = RAILS.iter().filter(|r| chosen.iter().any(|c| c.1 == Some(**r))).copied().collect();
    let highest = rails.iter().map(|r| r.volts).fold(0.0, f64::max);

    let (mut pieces, from, range, source_says) = source(luck, highest, &legs)?;
    // Who brings ground says so to the electrical check. Supplies and USB do.
    let mut is_grounded = false;
    if from == To::Open {
        if !rails.is_empty() {
            pieces.push(piece(fed(&rails, luck, &legs)?, Vec::new(), Column::Power));
        }
    } else {
        is_grounded = from == power::VBUS;
        for r in &rails {
            let is_same = from == power::VBUS && r.volts == 5.0;
            match if is_same { None } else { supply(range, r.volts, luck) } {
                Some((ready, _)) => {
                    is_grounded = true;
                    pieces.push(piece(ready, vec![("VIN", from.clone()), ("VOUT", To::Supply(r.sign))], Column::Power));
                }
                None if is_same => pieces.push(piece(link(&from, r, &legs)?, Vec::new(), Column::Power)),
                None => pieces.push(piece(fed(&[*r], luck, &legs)?, Vec::new(), Column::Power)),
            }
        }
    }

    if !is_grounded {
        pieces.push(piece(ground(&legs)?, Vec::new(), Column::Power));
    }

    // What waits for what.
    let style = luck.below(12);
    let mut waiting: BTreeMap<&'static str, Vec<(usize, usize)>> = BTreeMap::new();
    let mut joins: Vec<Vec<(&'static str, To)>> = vec![Vec::new(); chosen.len()];
    let mut shared: BTreeSet<&str> = BTreeSet::new();
    for (i, (circuit, _)) in chosen.iter().enumerate() {
        for (k, (name, wants)) in circuit.ports.iter().enumerate() {
            let heap = match wants {
                Wants::In => "in",
                Wants::Out => "out",
                Wants::Io => "io",
                Wants::Volts => "volts",
                Wants::Gives => "gives",
                Wants::Outside => "outside",
                Wants::Bus => {
                    shared.insert(name);
                    continue;
                }
            };
            waiting.entry(heap).or_default().push((i, k));
        }
    }
    waiting.values_mut().for_each(|all| luck.mix(all));
    let mut number = 0;
    let mut outside: Vec<(String, Wants)> = Vec::new();
    let mut join = |ends: &[(usize, usize)], outside: Option<&mut Vec<(String, Wants)>>| {
        let Some(&(i, k)) = ends.first() else { return };
        number += 1;
        let (name, wants) = chosen[i].0.ports[k];
        let name = named(name, style, number);
        for &(i, k) in ends {
            joins[i].push((chosen[i].0.ports[k].0, net(&name)));
        }
        if let Some(outside) = outside {
            outside.push((name, wants));
        }
    };
    let mut pop = |heap: &str| waiting.get_mut(heap).and_then(Vec::pop);
    // Outputs drive one to three inputs, and processors take what is left.
    while let Some(out) = pop("gives") {
        let mut ends = vec![out];
        ends.extend(pop("volts"));
        let is_alone = ends.len() == 1;
        join(&ends, is_alone.then_some(&mut outside));
    }
    while let Some(out) = pop("out") {
        let mut ends = vec![out];
        if luck.percent(40) {
            (0..luck.from_to(1, 3)).for_each(|_| ends.extend(pop("in")));
        }
        ends.extend(if ends.len() == 1 { pop("io").or_else(|| pop("in")) } else { None });
        let is_alone = ends.len() == 1;
        join(&ends, is_alone.then_some(&mut outside));
    }
    while let Some(one) = pop("in").or_else(|| pop("volts")) {
        let io = pop("io");
        let ends: Vec<_> = [Some(one), io].into_iter().flatten().collect();
        join(&ends, io.is_none().then_some(&mut outside));
    }
    let mut free = Vec::new();
    while let Some(one) = pop("io").or_else(|| pop("outside")) {
        // Half of the pins that are left stay free.
        if chosen[one.0].0.ports[one.1].1 == Wants::Outside || luck.percent(50) {
            join(&[one], Some(&mut outside));
        } else {
            free.push(one);
        }
    }
    for (i, k) in free {
        joins[i].push((chosen[i].0.ports[k].0, To::Open));
    }
    let what: Vec<&str> = chosen.iter().map(|c| c.0.title).collect();
    let mut what = what.join(", ");
    if what.chars().count() > 300 {
        what = what.chars().take(300).collect::<String>() + "...";
    }
    for ((circuit, rail), joins) in chosen.iter().zip(joins) {
        let to = rail.map_or(To::Ground, |r| To::Supply(r.sign));
        pieces.push(piece(circuit.draw(to, size, &legs)?, joins, Column::Rest));
    }
    if shared.contains("SDA") {
        // The lines are held up by the lowest supply, which all of them bear.
        let up = rails.first().map_or(V33, |r| To::Supply(r.sign));
        pieces.push(piece(pull_ups(up, &legs)?, Vec::new(), Column::Rest));
    }
    // A bus leads out, too, or a single chip would hang on nothing.
    outside.extend(shared.iter().map(|n| ((*n).to_owned(), Wants::Bus)));
    pieces.extend(rows(outside, &rails, luck, &legs)?);
    carry_out(design, pieces, &[], &legs)?;
    Ok(format!("{source_says}, small parts {}: {what}", size.0))
}

/// A place for the clamp of a probe.
fn ground(legs: &Legs) -> Result<Ready, Refusal> {
    let mut p = Plate::new(legs);
    let why = "the clamp of a probe goes here";
    p.chip(&bit("Connector:TestPoint", "GND", "TestPoint:TestPoint_Loop_D2.50mm_Drill1.0mm", "Test point", why), &[("1", To::Ground)])?;
    p.flag(To::Ground);
    let below = p.below();
    Ok(Ready::new("Ground".into(), "Ground to hold on to".into(), Vec::new(), p.d, below))
}

/// Joins what comes from USB with the 5 V of the board by a fuse.
fn link(from: &To, rail: &Rail, legs: &Legs) -> Result<Ready, Refusal> {
    let mut p = Plate::new(legs);
    let why = "limits what is taken from the cable";
    p.hang(from.clone(), vec![(bit("Device:Polyfuse", "1A", "Fuse:Fuse_1206_3216Metric", "Fuse", why), To::Supply(rail.sign))])?;
    p.stores(&To::Supply(rail.sign), &[("10uF 16V X5R", "steadies 5 V")])?;
    p.flag(To::Supply(rail.sign));
    let below = p.below();
    Ok(Ready::new("5 V".into(), "5 V of the cable behind a fuse".into(), Vec::new(), p.d, below))
}

fn pull_ups(up: To, legs: &Legs) -> Result<Ready, Refusal> {
    let mut p = Plate::new(legs);
    for name in ["SDA", "SCL"] {
        let to = To::Port(name.into(), Shape::Bidirectional);
        p.hang(up.clone(), vec![(resistor("4.7k", "I2C pull-up", "holds the line up while nobody talks"), to)])?;
    }
    let below = p.below();
    Ok(Ready::new("Pull-ups".into(), "Hold the lines of I2C up".into(), Vec::new(), p.d, below))
}

/// One to four supplies out of one source, each with a terminal.
fn supplies(design: &mut Design, luck: &mut Luck) -> Result<String, Refusal> {
    let legs = Legs::new();
    let (mut pieces, mut from, mut range, mut says) = source(luck, 0.0, &legs)?;
    if from == To::Open {
        (from, range, says) = (power::PLUG, (20.0, 28.8), "a jack with 20 to 28.8 V".into());
        pieces.push(piece(jack(&legs)?, Vec::new(), Column::Power));
    }
    let mut made = 0;
    for k in 1..=luck.from_to(1, 4) {
        let output = [0.9, 1.0, 1.2, 1.5, 1.8, 2.5, 2.8, 3.0, 3.3, 3.6, 4.2, 5.0, 6.0, 9.0, 12.0, 15.0][luck.below(16)];
        let Some((ready, current)) = supply(range, output, luck) else { continue };
        let name = format!("OUT{k}_{output}V");
        pieces.push(piece(ready, vec![("VIN", from.clone()), ("VOUT", net(&name))], Column::Power));
        let mut p = Plate::new(&legs);
        let form = "TerminalBlock_Phoenix:TerminalBlock_Phoenix_MKDS-3-2-5.08_1x02_P5.08mm_Horizontal";
        let port = To::Both(name.clone(), Shape::Input);
        p.chip(&bit("Connector:Screw_Terminal_01x02", "Output", form, "Output terminal", "leads the voltage out"), &[("1", port), ("2", To::Ground)])?;
        p.hang(net(&name), vec![(resistor("10k", "Load", "empties the output when it is off"), To::Ground)])?;
        p.hang(net(&name), vec![(capacitor("10uF 25V X5R", "Output capacitor", "steadies the terminal"), To::Ground)])?;
        let below = p.below();
        pieces.push(piece(Ready::new("Output".into(), format!("{output} V, up to {current} A"), Vec::new(), p.d, below), Vec::new(), Column::Rest));
        says.push_str(&format!(", {output} V at {current} A"));
        made += 1;
    }
    if made == 0 {
        return supplies(design, luck);
    }
    carry_out(design, pieces, &[], &legs)?;
    Ok(says)
}
