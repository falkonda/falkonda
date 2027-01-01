//! The nets of a schematic: their names, their pins, and the wires between them.

use ecad_say::word;
use super::drawing::round;
use super::shelf::{self, Shelf, sign};
use super::{Design, Drawer, label_style_of, way_of_text};
use crate::attributes::net_name;
use crate::path::{ERROR, Frame, Path};
use crate::tree::Node;
use ecad_geom::{Pt, pt};
use ecad_import::apart::{Segment, keep_apart};
use ecad_import::lines::{segments, touches};
use ecad_import::schematic::{Direction, Label, LabelKind, Pen, TextStyle, Way, Wire};
use ecad_import::{KnownPin, Level, Port};
use std::collections::{BTreeSet, HashMap};

pub struct Nets<'a> {
    pub all: Vec<&'a Node>,
    pub names: Vec<String>,
    /// The nets at the pins of each part, with what the net says about them.
    at: HashMap<&'a str, Vec<(usize, &'a Node)>>,
    /// Where each terminal of each symbol is on its sheet, with the way that leads to its drawing.
    places: HashMap<(&'a str, i64), (Pt, Way)>,
    /// The sheet of each symbol.
    sheets: HashMap<&'a str, &'a str>,
    blocks: HashMap<&'a str, &'a Node>,
    /// Parts that are no signs.
    parts: HashMap<&'a str, String>,
}

impl<'a> Nets<'a> {
    pub fn new(d: &Design<'a>, shelf: &Shelf) -> Nets<'a> {
        let all: Vec<&Node> = d.every("NET").collect();
        let mut out = Nets {
            names: all.iter().map(|n| net_name(n)).collect(),
            all,
            at: HashMap::new(),
            places: HashMap::new(),
            sheets: HashMap::new(),
            blocks: d.every("BLOCK").map(|b| (b.text(0), b)).collect(),
            parts: HashMap::new(),
        };
        for (i, n) in out.all.iter().enumerate() {
            for t in n.all("TERM") {
                out.at.entry(t.text(1)).or_default().push((i, t));
            }
        }
        for s in d.every("SYMBOL") {
            let Some(symbol) = d.symbols.get(s.text(1)) else { continue };
            out.sheets.insert(s.text(0), s.text(2));
            for (t, p, way) in shelf::terminals(d, s, symbol) {
                out.places.insert((s.text(0), t), (p, way));
            }
            if sign(s).is_none() && shelf.stands.contains_key(s.text(0)) {
                out.parts.insert(s.text(0), d.name_of(s));
            }
        }
        out
    }

    /// The net at the first pin of a sign.
    pub fn at_first_pin(&self, symbol: &str) -> Option<(usize, &'a Node)> {
        self.at.get(symbol).and_then(|l| l.first()).copied()
    }

    /// The sheet that the first wire is on, for files that list no sheets.
    pub fn sheet_of_first(&self) -> Option<&'a str> {
        self.all.iter().flat_map(|n| n.all("CONN")).map(|c| c.text(3)).find(|s| *s != "NO_SHEET")
    }

    /// The place of a node of a net.
    fn place(&self, net: &'a Node, id: &str) -> Option<Pt> {
        let node = net.nodes.iter().find(|n| n.text(0) == id && n.name != "CONN")?;
        let frame = Frame::default();
        match node.name.as_str() {
            "TERM" => self.places.get(&(node.text(1), node.int(2))).map(|p| p.0),
            "BLOCKTERM" => self.block_terminal(node),
            "BUSTERM" => node.all("PT").nth(1).map(|p| round(frame.point(p))),
            "JPT" | "DANGLER" => node.get("PT").map(|p| round(frame.point(p))),
            _ => None,
        }
    }

    pub fn block_terminal(&self, node: &Node) -> Option<Pt> {
        let block = self.blocks.get(node.text(1))?;
        let t = block.all("TERMINAL").find(|t| t.text(0) == node.text(2))?;
        Some(round(Frame::default().of(t)))
    }

    /// The sheets that something of a net is on.
    pub fn sheets_of(&self, net: usize) -> BTreeSet<&'a str> {
        let mut out = BTreeSet::new();
        for n in &self.all[net].nodes {
            match n.name.as_str() {
                "TERM" => out.extend(self.sheets.get(n.text(1)).copied()),
                "CONN" => {
                    out.insert(n.text(3));
                }
                _ => {}
            }
        }
        out.remove("NO_SHEET");
        out
    }

    /// The ends of a net at a block that wires of a sheet lead to.
    pub fn used_ends(&self, net: usize, block: &str, sheet: &str) -> Vec<&'a Node> {
        let n = self.all[net];
        let is_used = |t: &&Node| {
            n.all("CONN").any(|c| c.text(3) == sheet && [c.text(0), c.text(1)].contains(&t.text(0)))
        };
        n.nodes.iter().filter(|t| t.name == "BLOCKTERM" && t.text(1) == block).filter(is_used).collect()
    }

    /// The pins of all parts with their nets, to compare them with ours.
    pub fn pins(&self, keys: &HashMap<&str, (usize, String)>, shelf: &Shelf) -> Vec<KnownPin> {
        let mut out = Vec::new();
        for (id, part) in &self.parts {
            let (Some((page, key)), Some(stand)) = (keys.get(id), shelf.stands.get(*id)) else { continue };
            let list = self.at.get(id);
            for (t, number) in &stand.numbers {
                let net = list.and_then(|l| l.iter().find(|(_, n)| n.int(2) == *t)).map(|l| l.0);
                out.push(KnownPin { net, page: *page, key: key.clone(), number: number.clone(), part: part.clone() });
            }
        }
        out.sort_by(|a, b| (&a.part, &a.number).cmp(&(&b.part, &b.number)));
        out
    }
}

fn label(name: &str, at: Pt, way: Way, style: TextStyle) -> Label {
    let (kind, direction) = (LabelKind::Local, Direction::Bidirectional);
    Label { kind, name: name.to_owned(), at, way, direction, style }
}

impl<'a> Drawer<'a, '_> {
    /// The corners of a wire of the file.
    fn corners(&mut self, net: &'a Node, c: &'a Node) -> Vec<Pt> {
        let ends = [c.text(0), c.text(1)].map(|id| self.nets.place(net, id));
        let mut out: Vec<Pt> = match c.get("PATH") {
            Some(p) => {
                let path = Path::read(p, Frame::default());
                if path.parts.iter().any(|p| p.0.is_some()) {
                    self.to.report.item(Level::Changed, word!("Round wires are made of straight ones now"), self.to.title);
                }
                let mut all: Vec<Pt> = path.chain().flat(ERROR * 20.0).into_iter().map(round).collect();
                if path.is_closed() {
                    all.push(round(path.start));
                }
                all
            }
            None => ends.into_iter().flatten().collect(),
        };
        // A wire that ends beside the thing it leads to.
        if let (Some(first), Some(last)) = (out.first().copied(), out.last().copied()) {
            let off = |p: Pt, end: Option<Pt>| end.filter(|e| p.distance(*e) > 1_000.0);
            let (a, b) = (off(first, ends[0]), off(last, ends[1]));
            if a.is_some() || b.is_some() {
                self.to.report.item(Level::Changed, word!("Wires that ended beside the pin they lead to go up to it now"), net_name(net));
            }
            if let Some(a) = a {
                out.insert(0, a);
            }
            out.extend(b);
        }
        out.into_iter().map(|p| self.to.snap(p)).collect()
    }

    /// The wires of the sheet with their names.
    pub fn lines(&mut self) {
        let (d, nets, id) = (self.d, self.nets, self.id);
        let mut buses = Vec::new();
        for b in d.every("BUS").filter(|b| b.text(2) == id) {
            let Some(shape) = crate::path::Shape::of(b, Frame::default()) else { continue };
            let corners: Vec<Pt> = std::iter::once(shape.path.start)
                .chain(shape.path.parts.iter().map(|p| p.1))
                .map(|p| self.to.snap(round(p)))
                .collect();
            buses.extend(segments(&corners, true, Pen::default()));
            if let Some((name, l)) = b.get("BUSNAME").and_then(|n| Some((n.text(0), n.get("SIGLOC")?))) {
                let made = super::text(name, l, &d.letters(l.text(0)), Frame::default(), d.version);
                self.to.page.texts.push(made);
            }
        }
        self.boxes();
        let mut own: Vec<Segment> =
            nets.names.iter().map(|n| Segment { net: n.clone(), ..Segment::default() }).collect();
        let mut shown: Vec<Label> = Vec::new();
        for (i, net) in nets.all.iter().enumerate() {
            for c in net.all("CONN").filter(|c| c.text(3) == id) {
                let corners = self.corners(net, c);
                own[i].wires.extend(segments(&corners, false, Pen::default()));
            }
            for t in net.all("TERM").filter(|t| nets.sheets.get(t.text(1)) == Some(&id)) {
                if let Some((p, _)) = nets.places.get(&(t.text(1), t.int(2))) {
                    own[i].pins.push(self.to.snap(*p));
                }
            }
            for b in net.all("BUSTERM") {
                let [from, to] = [0, 1].map(|k| b.all("PT").nth(k).map(|p| round(Frame::default().point(p))));
                let (Some(from), Some(to)) = (from, to) else { continue };
                if !buses.iter().any(|w| touches(w, from)) {
                    continue;
                }
                let (from, to) = (self.to.snap(from), self.to.snap(to));
                self.to.page.entries.push(Wire { from: to, to: from, bus: false, pen: Pen::default() });
                own[i].pins.push(to);
                let way = Way::of(if to.x == from.x { to - from } else { pt(to.x - from.x, 0) });
                shown.push(label(&nets.names[i], to, way, label_style_of(d, b)));
            }
        }
        let mut open = Vec::new();
        for ((part, t), (p, _)) in &nets.places {
            let is_open = || nets.at.get(part).is_none_or(|l| !l.iter().any(|(_, n)| n.int(2) == *t));
            if nets.parts.contains_key(part) && nets.sheets.get(part) == Some(&id) && is_open() {
                open.push(self.to.snap(*p));
            }
        }
        open.sort_by_key(|p| (p.x, p.y));
        self.inner_ends(&mut own);
        let places = self.to.page.places(&self.shelf.symbols.all);
        let changed = keep_apart(&mut own, &open, &places);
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
        let mut all = buses;
        all.extend(own.iter().flat_map(|s| &s.wires));
        self.to.join(all, &[]);
        self.wire_names(&own, shown);
    }

    /// Writes the names of nets where the file has them, and where they are needed.
    fn wire_names(&mut self, own: &[Segment], mut shown: Vec<Label>) {
        let (d, nets, id) = (self.d, self.nets, self.id);
        let (mut unseen, mut whole) = (Vec::new(), Vec::new());
        let mut ports = Vec::new();
        for (i, net) in nets.all.iter().enumerate() {
            let (wires, name) = (&own[i].wires, &nets.names[i]);
            for t in net.all("TERM").filter(|t| nets.sheets.get(t.text(1)) == Some(&id) && nets.parts.contains_key(t.text(1))) {
                let Some(l) = t.get("SIGLOC") else { continue };
                let from = round(Frame::default().of(l));
                let near = |w: &Wire| {
                    let inside = |v: i32, a: i32, b: i32| v.clamp(a.min(b), a.max(b));
                    let p = pt(inside(from.x, w.from.x, w.to.x), inside(from.y, w.from.y, w.to.y));
                    if w.has(p) { p } else { w.from }
                };
                if let Some(at) = wires.iter().map(near).min_by_key(|p| p.distance_sq(from)) {
                    shown.push(label(name, at, way_of_text(l, d.version), label_style_of(d, t)));
                }
            }
            let open = self.unreached(net, wires);
            let is_elsewhere = nets.sheets_of(i).iter().any(|s| *s != id);
            let is_named = net.get("SIGNAME").is_some_and(|s| !s.text(0).trim().is_empty());
            let list = if !open.is_empty() || is_elsewhere || is_named { &mut unseen } else { &mut whole };
            if !wires.is_empty() {
                list.push((name.clone(), wires.clone()));
            }
            for (at, way) in open {
                let (kind, direction) = (LabelKind::Global, Direction::Bidirectional);
                ports.push(Port { kind, name: name.clone(), at, way, direction, style: TextStyle::default() });
            }
        }
        self.to.name(shown);
        ports.iter().for_each(|p| self.to.port(p));
        self.to.name_unseen(unseen);
        self.to.hold_together(&whole);
    }

    /// The pins of a net on this sheet that no wire leads to, although the net has more pins.
    fn unreached(&mut self, net: &'a Node, wires: &[Wire]) -> Vec<(Pt, Way)> {
        let nets = self.nets;
        let mut pins: Vec<(Pt, Way, bool)> = Vec::new();
        let mut count = 0;
        for t in net.all("TERM") {
            count += 1;
            if nets.sheets.get(t.text(1)) != Some(&self.id) {
                continue;
            }
            if let Some((p, way)) = nets.places.get(&(t.text(1), t.int(2))) {
                pins.push((self.to.snap(*p), way.back(), !nets.parts.contains_key(t.text(1))));
            }
        }
        let Some(first) = pins.first() else { return Vec::new() };
        // Pins that touch each other are connected without a wire.
        if pins.len() == count && pins.iter().all(|p| p.0 == first.0) {
            return Vec::new();
        }
        let mut out: Vec<(Pt, Way)> = Vec::new();
        for (at, way, _) in &pins {
            let is_named = pins.iter().any(|p| p.2 && p.0 == *at);
            if !is_named && !wires.iter().any(|w| touches(w, *at)) && !out.iter().any(|o| o.0 == *at) {
                out.push((*at, *way));
            }
        }
        out
    }
}
