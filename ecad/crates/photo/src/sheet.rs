//! Draws the schematic of a board that only exists as copper: every part with a symbol, small parts beside the pin they
//! hang on, capacitors between the same two nets side by side, and names where a wire would go across the page.

use crate::names::Kind;
use ecad_geom::{HAlign, LineStyle, Nm, Pt, Rect, VAlign, pt};
use ecad_import::board::Footprint;
use ecad_import::schematic::*;
use ecad_import::{Builder, Placed, Report, Symbols};
use std::collections::{BTreeMap, HashMap};

/// The grid of schematics, and half of it.
const G: Nm = 2_540_000;
const H: Nm = G / 2;
/// Nets with more pins than this are told by name only.
const MANY: usize = 5;

/// A part with the nets of its pins.
#[derive(Clone, Debug)]
struct Comp {
    reference: String,
    value: String,
    footprint: String,
    kind: Kind,
    pins: Vec<(String, usize)>,
    in_bom: bool,
}

fn figure(shape: Shape, paint: Paint) -> SymbolThing {
    SymbolThing::Figure(Figure { shape, pen: Pen { width: 254_000, ..Pen::default() }, paint })
}

fn lines(all: &[(Nm, Nm)]) -> SymbolThing {
    figure(Shape::Lines(all.iter().map(|p| pt(p.0, p.1)).collect()), Paint::None)
}

fn pin(number: &str, at: Pt, way: Way, length: Nm) -> SymbolThing {
    SymbolThing::Pin(Pin { name: String::new(), number: number.to_owned(), kind: PinKind::Passive, shape: PinShape::Line, at, way, length, hidden: false, name_size: 0, number_size: 1_000_000 })
}

fn symbol(name: &str, prefix: &str, things: Vec<SymbolThing>) -> Symbol {
    let field = |name: &str, value: &str| Field { name: name.to_owned(), value: value.to_owned(), ..Field::default() };
    let mut s = Symbol {
        name: name.to_owned(),
        units: 1,
        name_offset: Some(H / 2),
        fields: vec![field("Reference", prefix), field("Value", name)],
        items: things.into_iter().map(|thing| SymbolItem { unit: 0, style: 0, thing }).collect(),
        ..Symbol::default()
    };
    s.hide_together();
    s
}

/// A part with two pins, lying, with the first one at the left.
fn two(kind: Kind, pins: [&str; 2]) -> Symbol {
    let (name, body, things): (&str, Nm, Vec<SymbolThing>) = match kind {
        Kind::Resistor => ("R", G, vec![figure(Shape::Rect { a: pt(-G, -1_016_000), b: pt(G, 1_016_000), radius: 0 }, Paint::None)]),
        Kind::Capacitor => ("C", 635_000, vec![lines(&[(-635_000, -1_905_000), (-635_000, 1_905_000)]), lines(&[(635_000, -1_905_000), (635_000, 1_905_000)])]),
        Kind::Inductor => ("L", G, (0..4).map(|k| {
            let x = -G + k * H;
            figure(Shape::Arc { start: pt(x, 0), mid: pt(x + H / 2, -H / 2), end: pt(x + H, 0) }, Paint::None)
        }).collect()),
        Kind::Diode | Kind::Led => {
            let mut all = vec![
                lines(&[(-H, -H), (-H, H)]),
                figure(Shape::Lines(vec![pt(H, -H), pt(H, H), pt(-H, 0), pt(H, -H)]), Paint::None),
                lines(&[(-H, 0), (H, 0)]),
            ];
            if kind == Kind::Led {
                for x in [0, 1_016_000] {
                    all.push(lines(&[(x - 508_000, -1_524_000), (x - 1_524_000, -G), (x - 1_524_000, -2_032_000)]));
                    all.push(lines(&[(x - 1_524_000, -G), (x - 1_016_000, -G)]));
                }
            }
            (if kind == Kind::Led { "LED" } else { "D" }, H, all)
        }
        Kind::Crystal => ("Crystal", H, vec![
            lines(&[(-H, -H), (-H, H)]),
            lines(&[(H, -H), (H, H)]),
            figure(Shape::Rect { a: pt(-635_000, -1_905_000), b: pt(635_000, 1_905_000), radius: 0 }, Paint::None),
        ]),
        Kind::Fuse => ("Fuse", G, vec![figure(Shape::Rect { a: pt(-G, -762_000), b: pt(G, 762_000), radius: 0 }, Paint::None), lines(&[(-G, 0), (G, 0)])]),
        Kind::Switch => ("Switch", 1_778_000, vec![lines(&[(-1_778_000, -H), (1_778_000, -H)]), lines(&[(0, -H), (0, -G)]), lines(&[(-1_778_000, 0), (-1_016_000, 0)]), lines(&[(1_016_000, 0), (1_778_000, 0)])]),
        _ => {
            let mut body = Figure { shape: Shape::Rect { a: pt(-G, -1_016_000), b: pt(G, 1_016_000), radius: 0 }, pen: Pen { width: 254_000, style: LineStyle::Dash, color: None }, paint: Paint::None };
            body.pen.style = LineStyle::Dash;
            let text = Text { text: "?".into(), at: pt(0, 0), vertical: false, style: TextStyle { h_align: HAlign::Center, v_align: VAlign::Center, ..TextStyle::default() } };
            ("Two_pins", G, vec![SymbolThing::Figure(body), SymbolThing::Text(text)])
        }
    };
    let end = 3 * H;
    let mut all = things;
    all.push(pin(pins[0], pt(-end, 0), Way::Right, end - body));
    all.push(pin(pins[1], pt(end, 0), Way::Left, end - body));
    let mut s = symbol(name, kind.letters(), all);
    // Their numbers say nothing, but for parts that have a direction.
    s.numbers_hidden = !matches!(kind, Kind::Diode | Kind::Led | Kind::TwoPads);
    s
}

/// The sign for ground, hanging from its pin.
fn ground(name: &str) -> Symbol {
    let mut own = pin("1", pt(0, 0), Way::Down, 0);
    if let SymbolThing::Pin(p) = &mut own {
        p.kind = PinKind::PowerIn;
    }
    let mut s = symbol(name, "#PWR", vec![
        own,
        lines(&[(0, 0), (0, H)]),
        lines(&[(-H, H), (H, H)]),
        lines(&[(-762_000, 1_778_000), (762_000, 1_778_000)]),
        lines(&[(-254_000, 2_286_000), (254_000, 2_286_000)]),
    ]);
    s.power = Power::Global;
    s.names_hidden = true;
    s.numbers_hidden = true;
    s.fields[0].hidden = true;
    s
}

fn wide(text: &str) -> Nm {
    let size = TextStyle::default().size;
    (ecad_text::advance(text, size) + G - 1) / H * H
}

fn wire(from: Pt, to: Pt) -> Wire {
    Wire { from, to, bus: false, pen: Pen::default() }
}

fn centered() -> TextStyle {
    TextStyle { h_align: HAlign::Center, v_align: VAlign::Center, ..TextStyle::default() }
}

/// What follows a pin: parts one behind the other, each with the pin that it starts at, and the net at the end.
struct Chain {
    first: usize,
    parts: Vec<(usize, usize)>,
    last: usize,
}

struct Sheet<'a> {
    comps: &'a [Comp],
    nets: &'a [String],
    ground: Option<usize>,
    /// How many pins each net has.
    count: Vec<usize>,
    /// Which parts have a pin on a net.
    on: HashMap<usize, Vec<usize>>,
    placed: Vec<bool>,
    symbols: Symbols,
    /// Parts of the sheet, each with a place of its own later.
    groups: Vec<Group>,
}

#[derive(Default)]
struct Group {
    parts: Vec<(Option<usize>, Placed, Vec<Field>)>,
    wires: Vec<Wire>,
    labels: Vec<Label>,
    open: Vec<Pt>,
    room: Option<Rect>,
}

impl Group {
    fn takes(&mut self, r: Rect) {
        self.room = Some(self.room.map_or(r, |o| o.union(r)));
    }

    fn wire(&mut self, from: Pt, to: Pt) {
        if from != to {
            self.wires.push(wire(from, to));
        }
        self.takes(Rect::of([from, to]));
    }

    fn label(&mut self, name: &str, at: Pt, way: Way) {
        let end = at + way.point(wide(name));
        self.takes(Rect::of([at + pt(0, -G * 3 / 4), end + pt(0, H / 2)]));
        self.labels.push(Label { kind: LabelKind::Local, name: name.to_owned(), at, way, direction: Direction::Passive, style: TextStyle::default() });
    }
}

impl Sheet<'_> {
    fn is_small(&self, net: usize) -> bool {
        Some(net) != self.ground && self.count[net] <= MANY
    }

    /// The parts that hang on a pin, one behind the other.
    fn chain(&mut self, first: usize, most: usize) -> Chain {
        let mut out = Chain { first, parts: Vec::new(), last: first };
        while out.parts.len() < most && self.is_small(out.last) {
            let free = self.on.get(&out.last).into_iter().flatten().copied().filter(|c| !self.placed[*c] && self.comps[*c].pins.len() == 2 && self.comps[*c].pins[0].1 != self.comps[*c].pins[1].1);
            // First those that lead on to somewhere, such as the resistor of an LED, then those to ground.
            let next = free.min_by_key(|c| {
                let p = &self.comps[*c].pins;
                let other = if p[0].1 == out.last { p[1].1 } else { p[0].1 };
                (!self.is_small(other), Some(other) == self.ground, self.comps[*c].reference.clone())
            });
            let Some(c) = next else { break };
            self.placed[c] = true;
            let near = usize::from(self.comps[c].pins[0].1 != out.last);
            out.parts.push((c, near));
            out.last = self.comps[c].pins[1 - near].1;
        }
        out
    }

    fn fields(&self, c: &Comp, reference: (Pt, TextStyle), value: (Pt, TextStyle)) -> Vec<Field> {
        let field = |name: &str, text: &str, (at, style): (Pt, TextStyle), hidden: bool| Field { name: name.to_owned(), value: text.to_owned(), at, vertical: false, style, hidden, show_name: false };
        let none = (reference.0, TextStyle::default());
        vec![
            field("Reference", &c.reference, reference, false),
            field("Value", &c.value, value, c.value == "?"),
            field("Footprint", &c.footprint, none.clone(), true),
            field("Datasheet", "", none.clone(), true),
            field("Description", "", none, true),
        ]
    }

    /// A part with two pins. `way` leads from its pin `near` to the other one.
    fn small(&mut self, g: &mut Group, c: usize, near: usize, at: Pt, way: Way) -> Pt {
        let comp = &self.comps[c];
        let s = self.symbols.add(two(comp.kind, [&comp.pins[0].0, &comp.pins[1].0]));
        // The first pin is at the left when it is not turned.
        let out = if near == 0 { way } else { way.back() };
        let degrees = match out {
            Way::Right => 0,
            Way::Up => 90,
            Way::Left => 180,
            Way::Down => 270,
        };
        let middle = at + way.point(3 * H);
        let side = TextStyle { v_align: VAlign::Center, ..TextStyle::default() };
        let (r, v) = if way.is_vertical() {
            ((middle + pt(G, if comp.value == "?" { 0 } else { -H * 4 / 5 }), side.clone()), (middle + pt(G, H * 4 / 5), side))
        } else {
            ((middle + pt(0, -match comp.kind { Kind::Led => 3_556_000, Kind::Capacitor | Kind::Crystal => 2_921_000, _ => 2_159_000 }), centered()), (middle + pt(0, 2_032_000), centered()))
        };
        let text = wide(&comp.reference).max(if comp.value == "?" { 0 } else { wide(&comp.value) });
        g.takes(if way.is_vertical() { Rect::of([middle + pt(-G, -3 * H), middle + pt(G + text, 3 * H)]) } else { Rect::of([middle + pt(-3 * H, -3 * H), middle + pt(3 * H, 2 * H)]) });
        let fields = self.fields(comp, r, v);
        g.parts.push((Some(c), Placed { symbol: s, unit: 1, style: 1, at: middle, turn: Turn::new(degrees, None) }, fields));
        at + way.point(6 * H)
    }

    fn sign(&mut self, g: &mut Group, at: Pt) {
        let name = self.ground.map_or("GND", |n| &self.nets[n]).to_owned();
        let s = self.symbols.add(ground(&name));
        let field = |name: &str, text: &str, at: Pt, hidden: bool| Field { name: name.to_owned(), value: text.to_owned(), at, vertical: false, style: centered(), hidden, show_name: false };
        let fields = vec![field("Reference", "#PWR", at, true), field("Value", &name, at + pt(0, 3_302_000), false), field("Footprint", "", at, true), field("Datasheet", "", at, true), field("Description", "", at, true)];
        g.takes(Rect::of([at + pt(-G, 0), at + pt(G, 4_064_000)]));
        g.parts.push((None, Placed { symbol: s, unit: 1, style: 1, at, turn: Turn::NONE }, fields));
    }

    /// Draws a chain from a pin on, to the right or to the left.
    fn draw(&mut self, g: &mut Group, chain: &Chain, mut at: Pt, way: Way) {
        let mut net = chain.first;
        let names = self.nets;
        for (c, near) in &chain.parts {
            // A name if more hangs on it than these two.
            let more = self.count[net] > 2;
            let long = if more { wide(&names[net]) } else { G };
            let to = at + way.point(long);
            g.wire(at, to);
            if more {
                g.label(&names[net], if way == Way::Left { to } else { at }, Way::Right);
            }
            at = self.small(g, *c, *near, to, way);
            net = self.comps[*c].pins[1 - near].1;
        }
        self.end(g, net, at, way);
    }

    /// What stands at the end of a wire.
    fn end(&mut self, g: &mut Group, net: usize, at: Pt, way: Way) {
        if self.count[net] < 2 {
            g.open.push(at);
            g.takes(Rect::of([at]).grown(H));
        } else if Some(net) == self.ground {
            let to = at + way.point(if way.is_vertical() { 0 } else { G });
            g.wire(at, to);
            self.sign(g, to);
        } else {
            let to = at + way.point(G);
            g.wire(at, to);
            let name = &self.nets[net];
            g.label(name, to, if way.is_vertical() { Way::Right } else { way });
        }
    }

    /// A part with many pins as a box, with what hangs on each of them.
    fn large(&mut self, c: usize) {
        self.placed[c] = true;
        let comp = &self.comps[c];
        let n = comp.pins.len();
        // Plugs have all pins at one side, chips as they are on the board: down the left side and up the right one.
        let left = if comp.kind == Kind::Connector && n <= 24 || n < 3 { 0 } else { n.div_ceil(2) };
        let sides: [Vec<usize>; 2] = [(0..left).collect(), if left == 0 { (0..n).collect() } else { (left..n).rev().collect() }];
        let mut g = Group::default();
        let mut pins: Vec<(Pt, usize, Chain)> = Vec::new();
        let mut high = 0;
        let value = if comp.value == "?" { String::new() } else { comp.value.clone() };
        if n == 1 {
            let mut things = vec![figure(Shape::Circle { center: pt(-G, 0), radius: 635_000 }, Paint::None)];
            things.push(pin(&comp.pins[0].0, pt(0, 0), Way::Left, G - 635_000));
            let mut own = symbol("Pad", "PAD", things);
            own.numbers_hidden = true;
            let s = self.symbols.add(own);
            let fields = self.fields(comp, (pt(-G, -3 * H / 2), centered()), (pt(-G, G), centered()));
            g.takes(Rect::of([pt(-G - wide(&comp.reference) / 2, -2 * G), pt(0, H)]));
            g.parts.push((Some(c), Placed { symbol: s, unit: 1, style: 1, at: Pt::default(), turn: Turn::NONE }, fields));
            let chain = self.chain(comp.pins[0].1, 3);
            self.draw(&mut g, &chain, Pt::default(), Way::Right);
            self.groups.push(g);
            return;
        }
        let half = ((wide(&value).max(wide(&comp.reference)) / 2).max(if left == 0 { G } else { 2 * G }) + G - 1) / G * G;
        for (side, own) in sides.iter().enumerate() {
            let mut y = 0;
            let mut was = None;
            for (k, i) in own.iter().enumerate() {
                let chain = self.chain(comp.pins[*i].1, 3);
                // Parts need room for their names, and a sign for ground hangs down.
                let above = !chain.parts.is_empty();
                let hangs = Some(chain.last) == self.ground;
                if k > 0 {
                    // Below a sign for ground only another one can be close.
                    y += match was {
                        Some(true) if above || !hangs => 5 * H,
                        Some(_) => 2 * G,
                        None if above => 2 * G,
                        None => G,
                    };
                }
                was = (above || hangs).then_some(hangs);
                let x = if side == 0 { -half - G } else { half + G };
                pins.push((pt(x, y), *i, chain));
            }
            high = high.max(y);
        }
        let mut things = vec![figure(Shape::Rect { a: pt(-half, -G), b: pt(half, high + G), radius: 0 }, Paint::Body)];
        things.extend(pins.iter().map(|(at, i, _)| pin(&comp.pins[*i].0, *at, if at.x < 0 { Way::Right } else { Way::Left }, G)));
        let mut own = symbol(&comp.reference.replace(['/', ':'], "_"), comp.kind.letters(), things);
        own.numbers_hidden = false;
        let s = self.symbols.add(own);
        let fields = self.fields(comp, (pt(0, -G - H), centered()), (pt(0, high + G + H), centered()));
        g.takes(Rect::of([pt(-half, -2 * G), pt(half, high + 2 * G)]));
        g.parts.push((Some(c), Placed { symbol: s, unit: 1, style: 1, at: Pt::default(), turn: Turn::NONE }, fields));
        for (at, _, chain) in &pins {
            self.draw(&mut g, chain, *at, if at.x < 0 { Way::Left } else { Way::Right });
        }
        self.groups.push(g);
    }

    /// Parts with two pins between the same nets, side by side: mostly capacitors on a supply.
    fn bank(&mut self, top: usize, bottom: usize, all: &[usize]) {
        for row in all.chunks(8) {
            let mut g = Group::default();
            let mut x = 0;
            let mut ends = Vec::new();
            for c in row {
                self.placed[*c] = true;
                let near = usize::from(self.comps[*c].pins[0].1 != top);
                let end = self.small(&mut g, *c, near, pt(x, 0), Way::Down);
                ends.push((pt(x, 0), end));
                let comp = &self.comps[*c];
                x += (3 * G + wide(&comp.reference).max(if comp.value == "?" { 0 } else { wide(&comp.value) })) / G * G;
            }
            let (first, last) = (ends[0], ends[ends.len() - 1]);
            g.wire(first.0, last.0);
            g.wire(first.1, last.1);
            if Some(top) == self.ground {
                // Both ends are at ground, so its sign stands beside them.
                g.wire(first.0 + pt(-2 * G, 0), first.0);
                self.sign(&mut g, first.0 + pt(-2 * G, 0));
            } else {
                g.wire(first.0 + pt(0, -G), first.0);
                self.end(&mut g, top, first.0 + pt(0, -G), Way::Up);
            }
            self.end(&mut g, bottom, first.1, Way::Down);
            self.groups.push(g);
        }
    }
}

/// The schematic of these parts. `footprints` are those of the board, with the kind of each that was recognised.
pub fn draw(title: &str, footprints: &[Footprint], names: &[String], kinds: &[Kind], ground: Option<&str>, note: &str, report: &mut Report) -> Schematic {
    let comps: Vec<Comp> = footprints.iter().enumerate().filter_map(|(k, f)| {
        let mut pins: BTreeMap<(u64, String), HashMap<usize, usize>> = BTreeMap::new();
        for p in f.pads.iter().filter(|p| !p.number.is_empty() && p.net != 0) {
            // 2 before 10, and A1 before A10.
            let digits: String = p.number.chars().filter(char::is_ascii_digit).collect();
            let letters = p.number.chars().filter(|c| !c.is_ascii_digit()).fold(0u64, |s, c| s * 64 + c as u64 % 64);
            *pins.entry((letters * 100_000 + digits.parse::<u64>().unwrap_or(0).min(99_999), p.number.clone())).or_default().entry(p.net as usize).or_default() += 1;
        }
        let pins: Vec<(String, usize)> = pins.into_iter().filter_map(|((_, n), nets)| Some((n, nets.into_iter().max_by_key(|n| (n.1, std::cmp::Reverse(n.0)))?.0))).collect();
        let kind = kinds.get(k).copied().unwrap_or(Kind::Connector);
        // A single pad that leads nowhere says nothing.
        (!pins.is_empty() && !f.board_only).then(|| Comp { reference: f.reference().to_owned(), value: if k < kinds.len() { f.field("Value").to_owned() } else { "?".to_owned() }, footprint: if f.library.is_empty() { f.name.clone() } else { format!("{}:{}", f.library, f.name) }, kind, pins, in_bom: !f.not_in_bom })
    }).collect();
    let mut count = vec![0; names.len()];
    let mut on: HashMap<usize, Vec<usize>> = HashMap::new();
    for (k, c) in comps.iter().enumerate() {
        for (_, n) in &c.pins {
            count[*n] += 1;
            on.entry(*n).or_default().push(k);
        }
    }
    let ground = ground.and_then(|g| names.iter().position(|n| n == g));
    let mut s = Sheet { comps: &comps, nets: names, ground, count, on, placed: vec![false; comps.len()], symbols: Symbols::default(), groups: Vec::new() };
    let mut order: Vec<usize> = (0..comps.len()).filter(|c| comps[*c].pins.len() != 2).collect();
    order.sort_by_key(|c| (comps[*c].pins.len() == 1, comps[*c].kind == Kind::Connector, std::cmp::Reverse(comps[*c].pins.len()), *c));
    for c in order {
        s.large(c);
    }
    // What is left between two nets, the same two together.
    let mut pairs: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    for c in (0..comps.len()).filter(|c| !s.placed[*c]) {
        let (a, b) = (comps[c].pins[0].1, comps[c].pins[1].1);
        // Ground is below, and the net with more pins above.
        let top = if Some(a) == ground { b } else if Some(b) == ground { a } else if s.count[a] >= s.count[b] { a } else { b };
        pairs.entry((top, if top == a { b } else { a })).or_default().push(c);
    }
    for ((top, bottom), all) in pairs {
        s.bank(top, bottom, &all);
    }
    let Sheet { groups, symbols, .. } = s;

    // Groups in rows, about as wide as a page is.
    let room = |g: &Group| g.room.unwrap_or(Rect::of([Pt::default()])).grown(G);
    let area: f64 = groups.iter().map(|g| room(g).size()).map(|(w, h)| (w + i64::from(2 * G)) as f64 * (h + i64::from(2 * G)) as f64).sum();
    let widest = groups.iter().map(|g| room(g).size().0).max().unwrap_or(0);
    let limit = ((area * 1.9).sqrt() as i64).max(widest) as Nm;
    let places = shelves(&groups.iter().map(|g| { let (w, h) = room(g).size(); pt(w as Nm, h as Nm) }).collect::<Vec<_>>(), limit);
    let mut to = Builder::new(title, &symbols.all, report);
    let (mut wires, mut labels, mut open) = (Vec::new(), Vec::new(), Vec::new());
    for (g, place) in groups.into_iter().zip(places) {
        let snap = |v: Nm| v.div_euclid(G) * G;
        let min = room(&g).min;
        let by = pt(snap(place.x - min.x) + G, snap(place.y - min.y) + G);
        for (c, mut placed, mut fields) in g.parts {
            placed.at += by;
            fields.iter_mut().for_each(|f| f.at += by);
            let id = c.map_or_else(|| format!("sign {}", to.page.parts.len()), |c| comps[c].reference.clone());
            let part = to.add(&id, placed, fields);
            part.not_in_bom = c.is_some_and(|c| !comps[c].in_bom);
        }
        wires.extend(g.wires.iter().map(|w| wire(w.from + by, w.to + by)));
        labels.extend(g.labels.into_iter().map(|l| Label { at: l.at + by, ..l }));
        open.extend(g.open.iter().map(|p| *p + by));
    }
    to.join(wires, &[]);
    to.name(labels);
    to.leave_open(&open);
    if !note.is_empty() {
        let top = to.page.bounds(&symbols.all).min;
        to.page.texts.push(Text { text: note.to_owned(), at: top + pt(G, -2 * G), vertical: false, style: TextStyle::default() });
    }
    let mut page = to.finish(None);
    page.name = title.to_owned();
    page.number = "1".to_owned();
    let mut out = Schematic { tops: vec![0], pages: vec![page], symbols: symbols.all, ..Schematic::default() };
    out.number_power();
    out
}

/// Puts boxes of these sizes beside and below each other, none further right than `limit` if it fits: each as high up as
/// it can be.
fn shelves(sizes: &[Pt], limit: Nm) -> Vec<Pt> {
    let mut placed: Vec<Rect> = Vec::new();
    let mut out = Vec::new();
    for size in sizes {
        let mut xs: Vec<Nm> = placed.iter().map(|r| r.max.x).chain([0]).collect();
        let mut ys: Vec<Nm> = placed.iter().map(|r| r.max.y).chain([0]).collect();
        xs.sort_unstable();
        xs.dedup();
        ys.sort_unstable();
        ys.dedup();
        let free = |at: Pt| {
            let r = Rect::of([at, at + *size]);
            (r.max.x <= limit || at.x == 0) && !placed.iter().any(|p| p.min.x < r.max.x && r.min.x < p.max.x && p.min.y < r.max.y && r.min.y < p.max.y)
        };
        let at = ys.iter().find_map(|y| xs.iter().map(|x| pt(*x, *y)).find(|p| free(*p))).unwrap_or(pt(0, ys.last().copied().unwrap_or(0)));
        placed.push(Rect::of([at, at + *size]));
        out.push(at);
    }
    out
}
