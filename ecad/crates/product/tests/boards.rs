//! Made-up boards with one mistake each, and some with none.

use ecad_product::*;
use ecad_roles::NetKind;
use ecad_schematic::PinKind;
use std::sync::Arc;

const PH4: &str = "Connector_JST:JST_PH_B4B-PH-K_1x04_P2.00mm_Vertical";
const PH2: &str = "Connector_JST:JST_PH_B2B-PH-K_1x02_P2.00mm_Vertical";
const HEADER: &str = "Connector_PinHeader_2.54mm:PinHeader_2x03_P2.54mm_Vertical";
const SOCKET: &str = "Connector_PinSocket_2.54mm:PinSocket_2x03_P2.54mm_Vertical";

#[derive(Default)]
struct Make(Member);

impl Make {
    fn part(mut self, reference: &str, footprint: &str, sort: Sort, value: &str, pins: &[(&str, Option<PinKind>, &str)]) -> Make {
        let part = self.0.parts.len();
        let pins = pins.iter().enumerate().map(|(i, (name, kind, net))| {
            let at = (!net.is_empty()).then(|| {
                let at = self.0.nets.iter().position(|n| n.name == *net).unwrap_or_else(|| {
                    let kind = NetKind::of_name(net).unwrap_or(NetKind::Signal);
                    self.0.nets.push(Net { name: (*net).into(), kind, volts: ecad_intent::volts(net), amps: None, pins: vec![] });
                    self.0.nets.len() - 1
                });
                self.0.nets[at].pins.push((part, i));
                at
            });
            Pin { number: (i + 1).to_string(), name: (*name).into(), kind: *kind, net: at }
        });
        let pins = pins.collect();
        self.0.parts.push(Part { reference: reference.into(), value: value.into(), footprint: footprint.into(), symbol: String::new(), sort, pins, stands: None });
        self
    }

    fn plug(self, reference: &str, footprint: &str, nets: &[&str]) -> Make {
        let pins: Vec<_> = nets.iter().map(|n| ("", Some(PinKind::Passive), *n)).collect();
        self.part(reference, footprint, Sort::Plug, "", &pins)
    }

    fn chip(self, reference: &str, pins: &[(&str, PinKind, &str)]) -> Make {
        let pins: Vec<_> = pins.iter().map(|p| (p.0, Some(p.1), p.2)).collect();
        self.part(reference, "Package_SO:SOIC-8", Sort::Chip, reference, &pins)
    }

    fn resistor(self, reference: &str, value: &str, nets: [&str; 2]) -> Make {
        self.part(reference, "", Sort::Resistor, value, &nets.map(|n| ("", Some(PinKind::Passive), n)))
    }

    fn amps(mut self, net: &str, amps: f64) -> Make {
        self.0.nets.iter_mut().find(|n| n.name == net).unwrap().amps = Some(amps);
        self
    }

    /// Puts a plug with two rows on the board, numbered to and fro as a pin header is, or as its socket.
    fn stands(mut self, reference: &str, is_socket: bool) -> Make {
        let part = self.0.parts.iter_mut().find(|p| p.reference == reference).unwrap();
        let pads = (0..part.pins.len()).map(|i| {
            let x = 2.54 * (i % 2) as f64;
            Pad { number: (i + 1).to_string(), at: [if is_socket { -x } else { x }, -2.54 * (i / 2) as f64], is_through: true }
        });
        part.stands = Some(Stands { at: [0.0; 2], degrees: 0.0, is_behind: false, pads: pads.collect() });
        self
    }
}

fn product(boards: &[&str], links: Vec<Link>) -> Product {
    let mut p = Product::new("test");
    for b in boards {
        p.add("/x/t.ecad_product".as_ref(), format!("/x/{b}.kicad_pro").as_ref(), None);
    }
    p.links = links;
    p
}

fn cable(a: &str, b: &str) -> Link {
    Link::new(End::parse(a).unwrap(), End::parse(b).unwrap(), By::Cable(Cable::default()))
}

fn plugged(a: &str, b: &str) -> Link {
    Link::new(End::parse(a).unwrap(), End::parse(b).unwrap(), By::Plugged)
}

fn look(p: &Product, boards: Vec<Make>) -> Vec<Finding> {
    judge(&Whole::new(p, boards.into_iter().map(|b| Some(Arc::new(b.0))).collect()))
}

fn kinds(all: &[Finding]) -> Vec<&str> {
    all.iter().map(|f| f.kind).collect()
}

use PinKind::*;

fn main_board(nets: &[&str; 4]) -> Make {
    Make::default()
        .plug("J1", PH4, nets)
        .plug("J9", "Connector_USB:USB_C_Receptacle", &["VBUS", "GND"])
        .chip("U2", &[("IN", PowerIn, "VBUS"), ("OUT", PowerOut, "+3V3"), ("GND", PowerIn, "GND")])
        .chip("U1", &[("VDD", PowerIn, "+3V3"), ("GND", PowerIn, "GND"), ("PB7", Bidirectional, "SDA"), ("PB6", Bidirectional, "SCL")])
        .resistor("R1", "4.7k", ["SDA", "+3V3"])
        .resistor("R2", "4.7k", ["SCL", "+3V3"])
}

fn sensor(nets: &[&str; 4]) -> Make {
    Make::default().plug("J1", PH4, nets).chip("U1", &[("VDD", PowerIn, "+3V3"), ("GND", PowerIn, "GND"), ("SDA", Bidirectional, "SDA"), ("SCL", Input, "SCL")])
}

const RIGHT: [&str; 4] = ["GND", "+3V3", "SDA", "SCL"];

#[test]
fn nothing_wrong_is_silent() {
    let p = product(&["Main", "Sensor"], vec![cable("Main.J1", "Sensor.J1")]);
    let found = look(&p, vec![main_board(&RIGHT), sensor(&RIGHT)]);
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn swapped_lines_are_crossed_by_the_cable() {
    let mut p = product(&["Main", "Sensor"], vec![cable("Main.J1", "Sensor.J1")]);
    let other = ["GND", "+3V3", "SCL", "SDA"];
    let found = look(&p, vec![main_board(&RIGHT), sensor(&other)]);
    assert_eq!(found[0].kind, "swapped", "{found:#?}");
    assert_eq!(found[0].says, "Lines are swapped: SDA meets SCL and SCL meets SDA.");
    let Some(Fix::Pins(pins)) = &found[0].fix else { panic!("{found:#?}") };
    p.links[0].pins = Some(pins.clone());
    let found = look(&p, vec![main_board(&RIGHT), sensor(&other)]);
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn a_short_is_the_worst() {
    let mut p = product(&["Main", "Sensor"], vec![cable("Main.J1", "Sensor.J1")]);
    let other = ["+3V3", "GND", "SDA", "SCL"];
    let found = look(&p, vec![main_board(&RIGHT), sensor(&other)]);
    assert_eq!(found[0].kind, "short");
    assert!(found[0].says.starts_with("GND of Main lies on +3V3 of Sensor"), "{}", found[0].says);
    // Said to be fine, it stays, but marked, and still is when it is read again.
    p.accepted.push(found[0].key.clone());
    let again = look(&p, vec![main_board(&RIGHT), sensor(&other)]);
    assert_eq!(again.iter().filter(|f| f.is_accepted).count(), 1);
    // Plugged, there is no cable that could cross them.
    p.links[0].by = By::Plugged;
    assert!(look(&p, vec![main_board(&RIGHT), sensor(&other)]).iter().all(|f| f.fix.is_none()));
}

#[test]
fn voltages_and_what_nothing_feeds() {
    let p = product(&["Main", "Motor"], vec![cable("Main.J1", "Motor.J1")]);
    let motor = |supply| Make::default().plug("J1", PH4, &["GND", supply, "SDA", "SCL"]).chip("U1", &[("VDD", PowerIn, supply), ("GND", PowerIn, "GND")]);
    let found = look(&p, vec![main_board(&RIGHT), motor("+5V")]);
    assert_eq!(found[0].kind, "other-voltage", "{found:#?}");
    let without = Make::default().plug("J1", PH4, &["GND", "+5V", "SDA", "SCL"]);
    let found = look(&p, vec![without, motor("+5V")]);
    assert_eq!(kinds(&found), ["unfed"], "{found:#?}");
}

#[test]
fn boards_without_common_ground() {
    let p = product(&["Main", "Sensor"], vec![cable("Main.J1", "Sensor.J1")]);
    let found = look(&p, vec![main_board(&["", "+3V3", "SDA", "SCL"]), sensor(&RIGHT)]);
    assert!(kinds(&found).contains(&"no-ground"), "{found:#?}");
}

#[test]
fn two_that_send() {
    let p = product(&["Main", "Radio"], vec![cable("Main.J1", "Radio.J1")]);
    let board = |tx: &str, rx: &str, first: &str, second: &str| {
        Make::default().plug("J1", PH4, &["GND", "+3V3", first, second]).plug("J2", PH2, &["+3V3", "GND"]).chip("U1", &[("TXD", Output, tx), ("RXD", Input, rx)])
    };
    let found = look(&p, vec![board("TX", "RX", "TX", "RX"), board("TX", "RX", "TX", "RX")]);
    assert_eq!(found[0].kind, "both-send", "{found:#?}");
    assert_eq!(found[0].fix, Some(Fix::Pins([["1", "1"], ["2", "2"], ["3", "4"], ["4", "3"]].map(|p| p.map(String::from)).to_vec())));
    let found = look(&p, vec![board("TX", "RX", "TX", "RX"), board("TX", "RX", "RX", "TX")]);
    assert!(found.is_empty(), "{found:#?}");
    // One name for the line on both boards is right, whoever it is named after.
    let found = look(&p, vec![board("GPS_RX", "GPS_TX", "GPS_TX", "GPS_RX"), board("GPS_TX", "GPS_RX", "GPS_TX", "GPS_RX")]);
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn pull_ups_of_all_boards_count() {
    let p = product(&["Main", "Sensor"], vec![cable("Main.J1", "Sensor.J1")]);
    let strong = |value: &str| sensor(&RIGHT).resistor("R1", value, ["SDA", "+3V3"]).resistor("R2", value, ["SCL", "+3V3"]);
    assert!(look(&p, vec![main_board(&RIGHT), strong("4k7")]).is_empty());
    assert_eq!(kinds(&look(&p, vec![main_board(&RIGHT), strong("1k")])), ["strong-pull-up"; 2]);
    let none = look(&p, vec![sensor(&RIGHT).plug("J2", PH2, &["+3V3", "GND"]), sensor(&RIGHT)]);
    assert_eq!(kinds(&none), ["no-pull-up"; 2], "{none:#?}");
}

#[test]
fn a_header_on_both_boards_swaps_the_rows() {
    let nets = ["+5V", "GND", "SDA", "SCL", "IO1", "GND"];
    let p = product(&["Main", "Hat"], vec![plugged("Main.J1", "Hat.J1")]);
    let board = |footprint, is_socket| Make::default().plug("J1", footprint, &nets).plug("J2", PH2, &["+5V", "GND"]).stands("J1", is_socket);
    let found = look(&p, vec![board(HEADER, false), board(SOCKET, true)]);
    assert_eq!(kinds(&found), ["wrong-way-round"], "{found:#?}");
    let found = look(&p, vec![board(HEADER, false), board(HEADER, false)]);
    assert!(kinds(&found).contains(&"same-half"), "{found:#?}");
    // A socket drawn like a header: with the usual pins one could solder it to the other side.
    let found = look(&p, vec![board(HEADER, false), board(SOCKET, false)]);
    assert!(kinds(&found).contains(&"other-side"), "{found:#?}");
}

#[test]
fn cables_carry_what_flows() {
    let motor = |amps| {
        let main = Make::default().plug("J1", PH2, &["+5V", "GND"]).plug("J2", PH2, &["+5V", "GND"]).amps("+5V", amps);
        (main, Make::default().plug("J1", PH2, &["+5V", "GND"]).chip("U1", &[("V", PowerIn, "+5V"), ("G", PowerIn, "GND")]))
    };
    let mut p = product(&["Main", "Motor"], vec![cable("Main.J1", "Motor.J1")]);
    let (a, b) = motor(1.5);
    let whole = Whole::new(&p, vec![Some(Arc::new(a.0)), Some(Arc::new(b.0))]);
    let made = cables::harnesses(&whole);
    assert_eq!(made[0].runs[0].wire_mm2, Some(0.22));
    let orders = cables::orders(&made);
    assert_eq!((orders[0].number.as_str(), orders[0].count), ("PHR-2", 2));
    assert_eq!((orders[1].number.as_str(), orders[1].count), ("SPH-002T-P0.5S", 4));
    assert!(cables::wires_csv(&made).contains("W1,Main.J1,1,+5V,Motor.J1,1,+5V,0.22,200,1,RD,,200,\n"));
    assert!(judge(&whole).is_empty(), "{:#?}", judge(&whole));
    let (a, b) = motor(4.0);
    assert!(kinds(&look(&p, vec![a, b])).contains(&"weak-plug"));
    p.links[0].by = By::Cable(Cable { length_mm: 200.0, wire_mm2: Some(0.08), shield: Shield::None });
    let (a, b) = motor(1.5);
    let found = look(&p, vec![a, b]);
    assert_eq!((found[0].kind, found[0].fix.clone()), ("thin-wires", Some(Fix::Wire(0.22))), "{found:#?}");
    p.links[0].by = By::Cable(Cable { length_mm: 200.0, wire_mm2: Some(1.5), shield: Shield::None });
    let (a, b) = motor(1.5);
    assert_eq!(kinds(&look(&p, vec![a, b])), ["wire-size"]);
}

#[test]
fn plugs_that_belong_together_are_found() {
    let p = product(&["Main", "Sensor", "Other"], vec![]);
    let boards = [main_board(&RIGHT).plug("J2", PH4, &["GND", "+3V3", "TX", "RX"]), sensor(&RIGHT), Make::default().plug("J1", PH2, &["A", "B"])];
    let members = boards.into_iter().map(|b| Some(Arc::new(b.0))).collect();
    let found = suggest(&Whole::new(&p, members));
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].link.title(), "Main.J1 – Sensor.J1");
    assert!(found[0].is_sure && found[0].link.cable().is_some());
}

#[test]
fn what_is_gone_is_told() {
    let p = product(&["Main", "Sensor"], vec![cable("Main.J1", "Sensor.J7")]);
    let found = look(&p, vec![main_board(&RIGHT), sensor(&RIGHT)]);
    assert_eq!(found[0].says, "Main.J1 – Sensor.J7 joins nothing: Sensor has no J7");
}

const PH6: &str = "Connector_JST:JST_PH_B6B-PH-K_1x06_P2.00mm_Vertical";

/// A main board with one plug for two sensors on the same bus, and a line of its own for each.
fn bus() -> (Product, Vec<Option<Arc<Member>>>) {
    let main = Make::default().plug("J1", PH6, &["GND", "+3V3", "SDA", "SCL", "INT_A", "INT_B"]).amps("+3V3", 1.5);
    let one = |own: &str| Make::default().plug("J1", PH6, &["+3V3", "GND", "SCL", "SDA", own, "NC"]).amps("+3V3", 1.5);
    let boards = [main, one("INT_A"), one("INT_B")].map(|b| Some(Arc::new(b.0))).to_vec();
    let mut p = product(&["Main", "Left", "Right"], vec![]);
    let ends = |b: &str| [End::new("Main", "J1"), End::new(b, "J1")];
    branch(&mut p, &boards, ends("Left"), 200.0, None).unwrap();
    branch(&mut p, &boards, ends("Right"), 300.0, None).unwrap();
    (p, boards)
}

#[test]
fn a_cable_branches_to_two_boards() {
    let (mut p, boards) = bus();
    let whole = Whole::new(&p, boards.clone());
    let numbers = |i: usize| whole.links[i].wires.iter().map(|w| w.numbers.join("=")).collect::<Vec<_>>().join(" ");
    // The bus goes to both, each line of its own only to its board.
    assert_eq!(numbers(0), "1=2 2=1 3=4 4=3 5=5");
    assert_eq!(numbers(1), "1=2 2=1 3=4 4=3 6=5");
    let all = cables::harnesses(&whole);
    assert_eq!((all.len(), all[0].name.as_str(), all[0].splices.len()), (1, "H1", 4), "{:#?}", all[0].splices);
    let h = &all[0];
    // Four lines of the bus: one wire to the splice and two from there. The other two go straight through.
    let straight = h.runs.iter().filter(|r| r.feet.iter().all(|f| matches!(f, cables::Foot::Pin(..)))).count();
    assert_eq!((h.runs.len() - straight, straight), (12, h.runs.len() - 12), "{:#?}", h.runs);
    for r in &h.runs {
        // Both ways of a splice are one net, so they look alike.
        let own: Vec<_> = h.runs.iter().filter(|o| o.feet.iter().any(|f| matches!(f, cables::Foot::Splice(_)) && r.feet.contains(f))).collect();
        assert!(own.iter().all(|o| o.color == r.color));
    }
    let to = |board: &str, pin: &str| -> f64 {
        // From the pin of a sensor back to the main board, over the splice if there is one.
        let end = |f: &cables::Foot| matches!(f, cables::Foot::Pin(e, n) if e.board == board && n == pin);
        let last = h.runs.iter().find(|r| r.feet.iter().any(end)).unwrap();
        let first = h.runs.iter().find(|r| *r != last && matches!(r.feet[0], cables::Foot::Pin(..)) && last.feet.iter().any(|f| matches!(f, cables::Foot::Splice(_)) && r.feet.contains(f)));
        last.length_mm + first.map_or(0.0, |r| r.length_mm)
    };
    assert_eq!([to("Left", "1"), to("Left", "4"), to("Right", "1")], [200.0, 200.0, 300.0]);
    let at_main = h.at(&End::new("Main", "J1"));
    assert_eq!(at_main.len(), 6);
    assert_eq!([at_main[0].1.color.code(), at_main[1].1.color.code()], ["BK", "RD"]);
    // Both sensors together take more than one contact carries, which neither cable shows alone.
    assert!((at_main[1].1.amps - 3.0).abs() < 1e-9);
    let found = judge(&whole);
    assert!(kinds(&found).contains(&"weak-shared-pin") && !kinds(&found).contains(&"weak-plug"), "{found:#?}");
    let orders = cables::orders(&all);
    let count = |what: &str| orders.iter().filter(|o| o.what.contains(what)).map(|o| o.count).sum::<usize>();
    assert_eq!([count("housing"), count("splice")], [3, 4]);
    assert!(count("sleeve") >= 1, "{orders:#?}");
    // A colour that somebody wants, and it is kept in the file.
    p.links[0].colors.insert("3".to_owned(), Color::parse("PK").unwrap());
    let p = Product::parse(&p.write()).unwrap();
    let all = cables::harnesses(&Whole::new(&p, boards));
    let colors: Vec<String> = all[0].at(&End::new("Main", "J1")).iter().map(|r| r.1.color.code()).collect();
    assert_eq!(colors[2], "PK");
    assert_eq!(colors.iter().collect::<std::collections::BTreeSet<_>>().len(), 6, "{colors:?}");
}

#[test]
fn the_drawing_says_all_that_a_workshop_needs() {
    let (p, boards) = bus();
    let whole = Whole::new(&p, boards);
    let h = &cables::harnesses(&whole)[0];
    let plan = plan::Plan::of(h);
    assert_eq!((plan.sides[0].len(), plan.sides[1].len(), plan.knots.len()), (1, 2, 1), "{plan:#?}");
    let sheets = plan::sheets(&p.name, h, "2026-12-31");
    let texts: Vec<&str> = sheets.iter().flat_map(|s| s.texts()).collect();
    for word in ["Cable H1", "Main.J1: JST PH, PHR-6", "INT_A", "S1 to S4", "Wires", "What it is made of", "none", "2026-12-31"] {
        assert!(texts.iter().any(|t| t.contains(word)), "{word} is not in {texts:#?}");
    }
    for w in &h.tree.ways {
        let long = format!("{} mm", w.length_mm);
        assert!(texts.contains(&long.as_str()), "{long}");
    }
    if let Some(folder) = std::env::var_os("PLAN_TO") {
        for (i, s) in sheets.iter().enumerate() {
            std::fs::write(std::path::Path::new(&folder).join(format!("plan-{i}.svg")), s.svg()).unwrap();
        }
    }
}

#[test]
fn pairs_are_twisted() {
    let nets = ["CANH", "CANL", "USB_D+", "USB_D-", "TX_P", "GND"];
    let p = product(&["Main", "Motor"], vec![cable("Main.J1", "Motor.J1")]);
    let board = || Some(Arc::new(Make::default().plug("J1", PH6, &nets).0));
    let whole = Whole::new(&p, vec![board(), board()]);
    let all = cables::harnesses(&whole);
    let twisted: Vec<Option<usize>> = all[0].runs.iter().map(|r| r.twisted).collect();
    assert_eq!(twisted, [Some(2), Some(1), Some(4), Some(3), None, None]);
    assert_eq!((all[0].name.as_str(), all[0].trunks[0].sleeve), ("W1", None));
}

/// What goes where over all cables, by the nets that become one.
fn meets(p: &Product, boards: &[Option<Arc<Member>>]) -> Vec<Vec<String>> {
    let whole = Whole::new(p, boards.to_vec());
    let mut all: Vec<Vec<String>> = whole.nets.iter().map(|n| n.iter().map(|a| whole.says(*a)).collect::<Vec<_>>()).collect();
    all.iter_mut().for_each(|n| n.sort());
    all.sort();
    all
}

#[test]
fn a_table_goes_back_into_the_product() {
    let (mut p, boards) = bus();
    p.links[0].colors.insert("3".to_owned(), Color::parse("PK").unwrap());
    p.links[0].twists = Some(vec![["3".to_owned(), "4".to_owned()]]);
    if let By::Cable(c) = &mut p.links[1].by {
        (c.shield, c.wire_mm2) = (Shield::First, Some(0.34));
    }
    let made = cables::harnesses(&Whole::new(&p, boards.clone()));
    for text in [cables::wires_csv(&made), wireviz::write(&made)] {
        let read = if text.starts_with('#') { wireviz::read(&text, "H1") } else { table::read(&text, "H1") }.unwrap_or_else(|e| panic!("{e}\n{text}"));
        let mut other = p.clone();
        other.links.clear();
        other.settle();
        let (at, doubts) = other.take(&boards, &read).unwrap();
        assert_eq!(at.len(), 2, "{doubts:?}\n{text}");
        assert_eq!(meets(&other, &boards), meets(&p, &boards), "{text}");
        assert_eq!(other.bundles[0].ways.iter().map(|w| w.length_mm).sum::<f64>(), p.bundles[0].ways.iter().map(|w| w.length_mm).sum::<f64>());
        let again = cables::harnesses(&Whole::new(&other, boards.clone()));
        let cut = |h: &cables::Harness| h.runs.iter().map(|r| r.cut_mm).sum::<f64>();
        assert!((cut(&again[0]) - cut(&made[0])).abs() < 0.5, "{}{}{text}", cables::wires_csv(&again), cables::wires_csv(&made));
        assert_eq!(again[0].at(&End::new("Main", "J1"))[2].1.color.code(), "PK");
        let right = other.links.iter().find(|l| l.ends[1].board == "Right").unwrap();
        assert_eq!(right.cable().unwrap().shield, Shield::First, "{text}");
        // What is there already is not there twice.
        other.take(&boards, &read).unwrap();
        assert_eq!((other.links.len(), other.bundles.len()), (2, 1));
    }
    // A plug that no board has changes nothing.
    let before = p.clone();
    for (from, says) in [("Main.J7", "J7"), ("J1", "several boards"), ("J9", "no board")] {
        let read = table::read(&format!("From,Pin,To,Pin,Length mm\n{from},1,Left.J1,1,100\n"), "x").unwrap();
        let why = p.take(&boards, &read).unwrap_err();
        assert!(why.contains(says), "{why}");
    }
    assert!(p.take(&boards, &table::read("From,Pin,To,Pin\nMain.J1,7,Left.J1,1\n", "x").unwrap()).unwrap_err().contains("no pin 7"));
    assert_eq!(p, before);
}

#[test]
fn a_shield_needs_a_ground_to_go_to() {
    let nets = ["+5V", "CANH", "CANL", "SIG"];
    let mut p = product(&["Main", "Motor"], vec![cable("Main.J1", "Motor.J1")]);
    let boards = || vec![Some(Arc::new(Make::default().plug("J1", PH4, &["GND", "CANH", "CANL", "SIG"]).0)), Some(Arc::new(Make::default().plug("J1", PH4, &nets).0))];
    if let By::Cable(c) = &mut p.links[0].by {
        c.shield = Shield::First;
    }
    let has = |p: &Product| judge(&Whole::new(p, boards())).iter().any(|f| f.kind == "bare-shield");
    assert!(!has(&p));
    let h = &cables::harnesses(&Whole::new(&p, boards()))[0];
    assert_eq!(h.jackets[0].shield, Some(vec![cables::Foot::Pin(End::new("Main", "J1"), "1".to_owned())]));
    if let By::Cable(c) = &mut p.links[0].by {
        c.shield = Shield::Both;
    }
    assert!(has(&p));
    // All of it is kept in the file.
    p.warmth = Warmth { around: 60.0, most: 90.0 };
    p.plugs.insert(End::new("Main", "J1"), Made { seal: "7158".into(), ..Made::default() });
    p.links[0].twists = Some(Vec::new());
    assert_eq!(Product::parse(&p.write()).unwrap(), p);
}
