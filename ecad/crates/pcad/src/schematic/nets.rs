//! The nets of a schematic: their names, their pins, and the wires between them.

use ecad_say::word;
use super::drawing::{self, near_turn, round, text};
use super::{Design, Drawer};
use crate::names;
use crate::tree::Node;
use ecad_geom::{Nm, Pt, pt};
use ecad_import::apart::{Segment, keep_apart};
use ecad_import::lines::{segments, touches};
use ecad_import::schematic::{Direction, Label, LabelKind, Pen, TextStyle, Turn, Way, Wire};
use ecad_import::{Level, Port};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// How far a wire goes aside to enter a bus.
const ENTRY: Nm = 2_540_000;

/// The longest port with a pin on both sides.
const LONGEST_PORT: Nm = 60_000_000;

/// A pin on a sheet that is at a net.
pub struct End {
    pub net: usize,
    pub at: Pt,
    /// The way to its drawing.
    pub way: Way,
    /// It gives the net its name.
    pub is_power: bool,
}

pub struct Nets<'a> {
    pub names: Vec<String>,
    /// Their numbers by the names in the file.
    all: HashMap<&'a str, usize>,
    /// The net at each pin of each part.
    pins: HashMap<&'a str, HashMap<String, usize>>,
    /// How many pins each has, and the sheets with something of it.
    counts: Vec<usize>,
    sheets: Vec<BTreeSet<usize>>,
    /// Names that the program made up.
    pub made_up: Vec<bool>,
    buses: BTreeMap<String, BTreeSet<usize>>,
}

/// Names such as `NET00012` are given where nobody gave one.
fn is_made_up(name: &str) -> bool {
    let name = name.trim();
    name.get(..3).is_some_and(|n| n.eq_ignore_ascii_case("net")) && name.len() > 6 && name[3..].bytes().all(|b| b.is_ascii_digit())
}

/// A name for a group of nets, which can't have blanks or brackets.
fn bus_name(name: &str) -> String {
    let clean = |c: char| if c.is_whitespace() || "{}[]/\\".contains(c) { '_' } else { c };
    let name: String = name.trim().chars().map(clean).collect();
    if name.is_empty() { "Bus".to_owned() } else { name }
}

impl<'a> Nets<'a> {
    pub fn new(d: &Design<'a>) -> Nets<'a> {
        let mut out = Nets {
            names: Vec::new(),
            all: HashMap::new(),
            pins: HashMap::new(),
            counts: Vec::new(),
            sheets: Vec::new(),
            made_up: Vec::new(),
            buses: BTreeMap::new(),
        };
        let mut on: HashMap<&str, BTreeSet<usize>> = HashMap::new();
        for (i, s) in d.sheets.iter().enumerate() {
            s.all("symbol").for_each(|n| _ = on.entry(n.word("refdesref")).or_default().insert(i));
        }
        for n in d.root.all("netlist").flat_map(|l| l.all("net")) {
            let net = out.add(n.text(0));
            for p in n.all("node") {
                // Pins have the same bars over their names here as in the symbols.
                let pin = names::plain(&names::bars(p.text(1).trim()));
                out.pins.entry(p.text(0)).or_default().insert(pin, net);
                out.counts[net] += 1;
                if let Some(sheets) = on.get(p.text(0)).filter(|s| s.len() == 1) {
                    out.sheets[net].extend(sheets);
                }
            }
        }
        for (i, s) in d.sheets.iter().enumerate() {
            for line in s.all("wire").filter_map(|w| w.get("line")).chain(s.all("port")) {
                if line.has("netnameref") {
                    let net = out.add(line.word("netnameref"));
                    out.sheets[net].insert(i);
                }
            }
        }
        for s in &d.sheets {
            let buses = Buses::of(s);
            for w in s.all("wire").filter_map(|w| w.get("line")) {
                let points: Vec<Pt> = w.all("pt").map(|p| round(p.point())).collect();
                for p in [points.first(), points.last()].into_iter().flatten() {
                    if let (Some(name), Some(net)) = (buses.at(*p), out.all.get(w.word("netnameref"))) {
                        out.buses.entry(bus_name(name)).or_default().insert(*net);
                    }
                }
            }
        }
        out
    }

    fn add(&mut self, name: &'a str) -> usize {
        if let Some(i) = self.all.get(name) {
            return *i;
        }
        let i = self.names.len();
        self.all.insert(name, i);
        self.names.push(names::net(name));
        self.made_up.push(is_made_up(name) || name.trim().is_empty());
        self.counts.push(0);
        self.sheets.push(BTreeSet::new());
        i
    }

    pub fn of(&self, part: &str, pin: &str) -> Option<usize> {
        self.pins.get(part)?.get(pin).copied()
    }

    /// What the buses hold.
    pub fn aliases(&self) -> Vec<(String, Vec<String>)> {
        self.buses.iter().map(|(name, nets)| (name.clone(), nets.iter().map(|n| self.names[*n].clone()).collect())).collect()
    }
}

/// The buses of a sheet.
struct Buses<'a>(Vec<(&'a str, Wire, &'a Node)>);

impl<'a> Buses<'a> {
    fn of(sheet: &'a Node) -> Buses<'a> {
        let one = |b: &'a Node| {
            let points: Vec<Pt> = b.all("pt").map(|p| round(p.point())).collect();
            segments(&points, true, Pen::default()).map(|w| (b.text(0), w, b)).collect::<Vec<_>>()
        };
        Buses(sheet.all("bus").flat_map(one).collect())
    }

    /// Where a wire that ends here meets a bus: on it, or a step aside.
    fn meets(&self, p: Pt) -> Option<(&'a str, Pt)> {
        let on = |p: Pt| self.0.iter().find(|b| touches(&b.1, p)).map(|b| (b.0, p));
        let aside = [(1, -1), (1, 1), (-1, -1), (-1, 1)];
        on(p).or_else(|| aside.into_iter().find_map(|(x, y)| on(p + pt(x * ENTRY, y * ENTRY))))
    }

    fn at(&self, p: Pt) -> Option<&'a str> {
        self.meets(p).map(|m| m.0)
    }
}

fn label(name: &str, at: Pt, way: Way, style: TextStyle) -> Label {
    let (kind, direction) = (LabelKind::Local, Direction::Bidirectional);
    Label { kind, name: name.to_owned(), at, way, direction, style }
}

/// The place on a wire that is nearest to another one.
fn nearest(wires: &[Wire], from: Pt) -> Option<Pt> {
    let near = |w: &Wire| {
        let inside = |v: Nm, a: Nm, b: Nm| v.clamp(a.min(b), a.max(b));
        let p = pt(inside(from.x, w.from.x, w.to.x), inside(from.y, w.from.y, w.to.y));
        if w.has(p) { p } else { w.from }
    };
    wires.iter().map(near).min_by_key(|p| p.distance_sq(from))
}

/// A port of the file.
struct Sign<'a> {
    node: &'a Node,
    net: usize,
    at: Pt,
    way: Way,
}

impl<'a> Drawer<'a, '_> {
    /// Leads a wire that ends at a bus into it. Gives back where its name stands.
    fn enter(&mut self, buses: &Buses, corners: &mut [Pt]) -> Option<(Pt, Way)> {
        let [end, next, ..] = *corners else { return None };
        let (_, on) = buses.meets(end)?;
        let way = Way::of(next - end);
        if on != end {
            self.to.page.entries.push(Wire { from: end, to: on, bus: false, pen: Pen::default() });
            return Some((end, way));
        }
        let d = next - end;
        let by = ENTRY.min((d.x.abs() + d.y.abs()) / 2 / 100 * 100);
        let start = end + way.point(by);
        let to = [way.left().back(), way.left()].map(|w| end + w.point(by)).into_iter().find(|p| buses.0.iter().any(|b| touches(&b.1, *p)))?;
        if (d.x == 0) == (d.y == 0) {
            return None;
        }
        corners[0] = start;
        self.to.page.entries.push(Wire { from: start, to, bus: false, pen: Pen::default() });
        Some((start, way))
    }

    /// The wires of the sheet with their names.
    pub fn lines(&mut self) {
        let nets = self.nets;
        let buses = Buses::of(self.sheet);
        let mut own: Vec<Segment> = nets.names.iter().map(|n| Segment { net: n.clone(), ..Segment::default() }).collect();
        // Those that say no net.
        own.push(Segment { net: "a wire without a net".to_owned(), ..Segment::default() });
        let mut shown: Vec<Label> = Vec::new();
        for w in self.sheet.all("wire") {
            let Some(line) = w.get("line") else { continue };
            let net = nets.all.get(line.word("netnameref")).copied().filter(|_| line.has("netnameref"));
            let i = net.unwrap_or(nets.names.len());
            let mut corners: Vec<Pt> = line.all("pt").map(|p| self.to.snap(round(p.point()))).collect();
            corners.dedup();
            for _ in 0..2 {
                if let (Some((at, way)), Some(net)) = (self.enter(&buses, &mut corners), net) {
                    shown.push(label(&nets.names[net], at, way, drawing::style(&self.letters(None, "(WireStyle)"))));
                    own[i].pins.push(at);
                }
                corners.reverse();
            }
            let wires: Vec<Wire> = segments(&corners, false, Pen::default()).collect();
            if let Some(net) = net.filter(|_| w.is("dispname") && !wires.is_empty()) {
                shown.extend(self.shown_name(w, &wires, &nets.names[net]));
            }
            own[i].wires.extend(wires);
        }
        for e in &self.ends {
            own[e.net].pins.push(e.at);
        }
        let ports = self.ports(&mut own, &mut shown);
        for p in &ports {
            own[p.net].pins.push(p.at);
        }
        let places = self.to.page.places(&self.shelf.symbols.all);
        let changed = keep_apart(&mut own, &self.open, &places);
        let shorter = word!("Wires that end where something else is without being connected to it now end a little earlier, because here they would connect");
        let around = word!("Wires that ran over something without being connected to it now lead around it, because here they would connect");
        let touching = word!("Wires that touch something without being connected to it in the original, but are here. Please move them apart");
        for (level, text, nets) in [
            (Level::Changed, shorter, changed.shorter),
            (Level::Changed, around, changed.around),
            (Level::Lost, touching, changed.touching),
        ] {
            nets.into_iter().for_each(|n| self.to.report.item(level, text, n));
        }
        let mut all: Vec<Wire> = buses.0.iter().map(|b| b.1).collect();
        all.extend(own.iter().flat_map(|s| &s.wires));
        self.to.join(all, &[]);
        for p in &ports {
            self.sign(p);
        }
        for (name, w, node) in &buses.0 {
            // A bus without a name could not hold its nets here.
            let name = format!("{{{}}}", bus_name(name));
            let made = self.shown_name(node, &[*w], &name);
            let made = made.unwrap_or_else(|| label(&name, w.from, Way::of(w.to - w.from), TextStyle::default()));
            shown.push(made);
        }
        self.wire_names(&own, shown);
    }

    /// A name where the file shows it.
    fn shown_name(&self, n: &Node, wires: &[Wire], name: &str) -> Option<Label> {
        let first = wires.first()?;
        let letters = self.letters(n.get("text"), "(WireStyle)");
        let Some(t) = n.get("text").filter(|t| t.has("pt")) else {
            return Some(label(name, first.from, Way::of(first.to - first.from), drawing::style(&letters)));
        };
        let made = text(name, t, &letters, t.place(), Turn::NONE);
        let style = TextStyle { h_align: Default::default(), v_align: Default::default(), ..made.style.clone() };
        Some(label(name, nearest(wires, made.at)?, drawing::way(&made), style))
    }

    /// The ports of the sheet. Those with a pin on both sides hold the wires there together.
    fn ports(&mut self, own: &mut [Segment], shown: &mut Vec<Label>) -> Vec<Sign<'a>> {
        let mut out = Vec::new();
        for p in self.sheet.all("port") {
            let at = self.to.snap(round(p.place()));
            let Some(net) = self.nets.all.get(p.word("netnameref")).copied() else {
                let text = word!("Ports that are at no net");
                self.to.report.item(Level::Info, text, self.to.title);
                continue;
            };
            let kind = p.word("porttype").to_ascii_lowercase();
            let usual = if kind.ends_with("vert") { pt(0, 1) } else { pt(1, 0) };
            let usual = Way::of(near_turn(p).apply(usual));
            // Away from the only wire that is there.
            let wires = &own[net].wires;
            let from: BTreeSet<i32> = wires.iter().filter_map(|w| match at {
                _ if w.from == at => Some(Way::of(w.to - at).degrees()),
                _ if w.to == at => Some(Way::of(w.from - at).degrees()),
                _ => None,
            }).collect();
            let from: Vec<Way> = Way::ALL.into_iter().filter(|w| from.contains(&w.degrees())).collect();
            let way = if from.contains(&usual) && !from.contains(&usual.back()) { usual.back() } else { usual };
            if kind.contains("_dbl_") {
                let ends = wires.iter().flat_map(|w| [w.from, w.to]).chain(own[net].pins.iter().copied());
                let ahead = |q: &Pt| {
                    let d = *q - at;
                    let is_level = if way.is_vertical() { d.x == 0 } else { d.y == 0 };
                    is_level && *q != at && Way::of(d) == way && d.x.abs() + d.y.abs() < LONGEST_PORT
                };
                if let Some(other) = ends.filter(ahead).min_by_key(|q| q.distance_sq(at)) {
                    own[net].wires.push(Wire { from: at, to: other, bus: false, pen: Pen::default() });
                    let style = drawing::style(&self.letters(None, "(PortStyle)"));
                    let from = if matches!(way, Way::Right | Way::Up) { at } else { other };
                    let way = if way.is_vertical() { Way::Up } else { Way::Right };
                    shown.push(label(&self.nets.names[net], from, way, style));
                    continue;
                }
            }
            out.push(Sign { node: p, net, at, way });
        }
        out
    }

    fn sign(&mut self, p: &Sign) {
        let kind = p.node.word("porttype").to_ascii_lowercase();
        // The pointed side says where the signal goes.
        let points = match kind.split('_').next().unwrap_or_default() {
            "leftangle" => Some(Way::Left),
            "rightangle" => Some(Way::Right),
            _ => None,
        };
        let points = points.map(|w| w.turned(near_turn(p.node)));
        let direction = match points {
            Some(w) if w == p.way => Direction::Output,
            Some(_) => Direction::Input,
            None if kind.starts_with("bothangle") => Direction::Bidirectional,
            None => Direction::Passive,
        };
        let style = drawing::style(&self.letters(None, "(PortStyle)"));
        let kind = if kind.starts_with("nooutline") { LabelKind::Local } else { LabelKind::Global };
        self.to.port(&Port { kind, name: self.nets.names[p.net].clone(), at: p.at, way: p.way, direction, style });
    }

    /// Writes the names of nets where the file has them, and where they are needed.
    fn wire_names(&mut self, own: &[Segment], shown: Vec<Label>) {
        let nets = self.nets;
        let (mut unseen, mut whole, mut ports) = (Vec::new(), Vec::new(), Vec::new());
        let ends = std::mem::take(&mut self.ends);
        let mut by_net: HashMap<usize, Vec<&End>> = HashMap::new();
        ends.iter().for_each(|e| by_net.entry(e.net).or_default().push(e));
        for (i, name) in nets.names.iter().enumerate() {
            let wires = &own[i].wires;
            let open = unreached(by_net.get(&i).map_or(&[], |v| v), wires, nets.counts[i]);
            let is_elsewhere = nets.sheets[i].iter().any(|s| *s != self.index);
            let list = if !open.is_empty() || is_elsewhere || !nets.made_up[i] { &mut unseen } else { &mut whole };
            if !wires.is_empty() {
                list.push((name.clone(), wires.clone()));
            }
            ports.extend(open.into_iter().map(|(at, way)| (i, at, way)));
        }
        self.to.name(shown);
        for (net, at, way) in ports {
            self.port(net, at, way);
        }
        self.to.name_unseen(unseen);
        self.to.hold_together(&whole);
    }
}

/// The pins of a net on this sheet that no wire leads to, although the net has more of them.
fn unreached(pins: &[&End], wires: &[Wire], count: usize) -> Vec<(Pt, Way)> {
    let Some(first) = pins.first() else { return Vec::new() };
    // Pins that touch each other are connected without a wire.
    if (pins.len() == count || count < 2) && pins.iter().all(|p| p.at == first.at) {
        return Vec::new();
    }
    let mut out: Vec<(Pt, Way)> = Vec::new();
    for p in pins {
        let is_named = pins.iter().any(|q| q.is_power && q.at == p.at);
        if !is_named && !wires.iter().any(|w| touches(w, p.at)) && !out.iter().any(|o| o.0 == p.at) {
            out.push((p.at, p.way.back()));
        }
    }
    out
}
