//! Symbols from the types of parts and their drawings.

use super::design::*;
use ecad_geom::{HAlign, LineStyle, Nm, Pt, Rect, VAlign, Vec2, pt};
use ecad_import::letters::{self, plain};
use ecad_import::schematic::{
    self as to, Field, Figure, Paint, Pen, PinKind, PinShape, Power, Shape, Symbol, SymbolItem,
    SymbolThing, TextStyle, Turn, Way,
};
use ecad_schematic::Mirror;

/// Nanometres in a mil.
pub const MIL: Nm = 25_400;

/// The size of our letters for the height of a text in PADS, which counts the room around them.
const LETTERS: (f64, f64) = (0.64, 0.69);

/// Here y goes down.
pub fn place(p: Pt) -> Pt {
    pt(length(p.x), length(-p.y))
}

pub fn length(v: i32) -> Nm {
    // Damaged files can have something very far away.
    v.clamp(-80_000, 80_000) * MIL
}

impl Stand {
    pub fn turn_here(self) -> Turn {
        let (angle, mirror) = match self.mirror & 3 {
            0 => (self.angle, None),
            1 => (self.angle, Some(Mirror::LeftRight)),
            2 => (self.angle, Some(Mirror::UpsideDown)),
            _ => (self.angle + 180, None),
        };
        Turn::new(angle.div_euclid(90) * 90, mirror)
    }
}

impl Hold {
    /// Which way the text goes from its place: along its line, and up from it.
    fn ways(self, stands: bool) -> (i32, i32) {
        let (right, top) = if stands { (2, 1) } else { (1, 2) };
        let has = |bit: u8| self.0 & bit != 0;
        let along = if has(4) { 0 } else if has(right) { -1 } else { 1 };
        (along, if has(8) { 0 } else if has(top) { -1 } else { 1 })
    }
}

/// A text as one sees it: whether it stands upright, and how it is held.
pub fn style(look: &Look, stand: Stand) -> (bool, TextStyle) {
    let own = Stand { angle: look.angle, ..Stand::default() };
    let to_page = |p: Pt| stand.turn(own.turn(p));
    let stands = look.angle.rem_euclid(180) == 90;
    let (along, up) = look.hold.ways(stands);
    let vertical = to_page(pt(1, 0)).x == 0;
    // The place to its middle, on the page.
    let middle = to_page(pt(along, up));
    let (h, v) = if vertical { (middle.y, -middle.x) } else { (middle.x, middle.y) };
    let height = if look.height > 0 { look.height.min(20_000) } else { 80 };
    let size = |k: f64| (f64::from(height * MIL) * k / 100.0).round() as Nm * 100;
    let style = TextStyle {
        size: pt(size(LETTERS.0), size(LETTERS.1)),
        bold: look.font.bold,
        italic: look.font.italic,
        color: None,
        h_align: [HAlign::Right, HAlign::Center, HAlign::Left][(h.signum() + 1) as usize],
        v_align: [VAlign::Top, VAlign::Center, VAlign::Bottom][(v.signum() + 1) as usize],
    };
    (vertical, style)
}

fn pen(p: &Piece) -> Pen {
    Pen { width: length(p.width.max(0)), style: LineStyle::Solid, color: None }
}

/// The lines of a piece. `to` says where a place of it is.
pub fn figures(p: &Piece, to: &dyn Fn(Pt) -> Pt, body: bool) -> Vec<Figure> {
    let paint = match p.kind {
        PieceKind::Filled | PieceKind::FilledCircle => Paint::Outline,
        PieceKind::Closed | PieceKind::Circle if body => Paint::Body,
        _ => Paint::None,
    };
    let pen = pen(p);
    let of = |shape: Shape, paint: Paint| Figure { shape, pen, paint };
    if matches!(p.kind, PieceKind::Circle | PieceKind::FilledCircle) {
        let [a, .., b] = p.corners[..] else { return Vec::new() };
        let (a, b) = (to(a.at), to(b.at));
        let center = pt(a.x.midpoint(b.x), a.y.midpoint(b.y));
        let radius = (a.distance(b) / 2.0).round() as Nm;
        return vec![of(Shape::Circle { center, radius }, paint)];
    }
    let mut corners = p.corners.clone();
    let closed = matches!(p.kind, PieceKind::Closed | PieceKind::Filled);
    if closed && corners.first().map(|c| c.at) != corners.last().map(|c| c.at) {
        let first = Corner { arc: None, ..corners[0] };
        corners.push(first);
    }
    if corners.iter().all(|c| c.arc.is_none()) {
        let line: Vec<Pt> = corners.iter().map(|c| to(c.at)).collect();
        if let [a, b, c, d, e] = line[..]
            && a == e
            && ((a.x == b.x && b.y == c.y && c.x == d.x && d.y == a.y)
                || (a.y == b.y && b.x == c.x && c.y == d.y && d.x == a.x))
        {
            return vec![of(Shape::Rect { a, b: c, radius: 0 }, paint)];
        }
        return if line.len() > 1 { vec![of(Shape::Lines(line), paint)] } else { Vec::new() };
    }
    let mut out = Vec::new();
    let mut line = vec![to(corners[0].at)];
    // A shape with curves can only be filled as one line with many corners.
    let whole = paint != Paint::None;
    for w in corners.windows(2) {
        let Some(arc) = w[0].arc else {
            line.push(to(w[1].at));
            continue;
        };
        if whole {
            let steps = 36;
            let part = |i: i32| to(arc.point(f64::from(i) / f64::from(steps), w[1].at));
            line.extend((1..steps).map(part));
            line.push(to(w[1].at));
            continue;
        }
        if line.len() > 1 {
            out.push(of(Shape::Lines(std::mem::take(&mut line)), paint));
        }
        let (start, end) = (to(w[0].at), to(w[1].at));
        out.push(of(Shape::Arc { start, mid: to(arc.point(0.5, w[1].at)), end }, paint));
        line = vec![end];
    }
    if line.len() > 1 {
        out.push(of(Shape::Lines(line), paint));
    }
    out
}

impl Arc {
    /// A place on it, from 0 at its begin to 1 at its end.
    fn point(self, part: f64, end: Pt) -> Pt {
        let (a, b) = self.square;
        let half = |a: i32, b: i32| (f64::from(a) + f64::from(b)) / 2.0;
        let middle = Vec2::new(half(a.x, b.x), half(a.y, b.y));
        // How far it goes is not always written right, but where it ends is.
        let begin = f64::from(self.begin) / 10.0;
        let to = end.vec() - middle;
        let sweep = to.y.atan2(to.x).to_degrees() - begin;
        let sweep = if self.sweep < 0 { -(-sweep).rem_euclid(360.0) } else { sweep.rem_euclid(360.0) };
        let (sin, cos) = (begin + sweep * part).to_radians().sin_cos();
        let radius = (f64::from(b.x) - f64::from(a.x)).abs() / 2.0;
        pt((middle.x + radius * cos).round() as i32, (middle.y + radius * sin).round() as i32)
    }
}

pub fn pin_kind(kind: char) -> PinKind {
    match kind {
        'S' => PinKind::Output,
        'L' => PinKind::Input,
        'B' => PinKind::Bidirectional,
        'C' => PinKind::OpenCollector,
        'O' => PinKind::OpenEmitter,
        'T' => PinKind::TriState,
        'P' | 'G' => PinKind::PowerIn,
        // Those that end a line, and those that nobody has set.
        _ => PinKind::Passive,
    }
}

/// How a pin is drawn: its length, what is at its end, and lines that we have no pins for.
fn pin_look(drawing: Option<&Drawing>) -> (Pt, PinShape, Vec<&Piece>) {
    let mut end = Pt::default();
    let (mut bubble, mut clock) = (false, false);
    let mut rest = Vec::new();
    let straight = |p: Pt| (p.x == 0) != (p.y == 0);
    let far = |p: Pt| p.x.abs() + p.y.abs();
    let pieces = drawing.map_or(&[][..], |d| &d.pieces);
    // The line that begins where the wire ends comes first.
    let is_line = |p: &&Piece| {
        let ends = [p.corners.first(), p.corners.last()].map(|c| c.map(|c| c.at));
        p.kind == PieceKind::Open && p.corners.len() == 2 && ends.contains(&Some(Pt::default()))
    };
    let line = pieces.iter().find(is_line);
    if let Some(l) = line {
        let other = if l.corners[0].at == Pt::default() { 1 } else { 0 };
        if straight(l.corners[other].at) {
            end = l.corners[other].at;
        }
    }
    let drawn = line.filter(|_| end != Pt::default());
    for p in pieces.iter().filter(|p| !drawn.is_some_and(|l| std::ptr::eq(*p, l))) {
        let at: Vec<Pt> = p.corners.iter().map(|c| c.at).collect();
        let along = |p: Pt| (p.x == 0) == (end.x == 0) && (p.y == 0) == (end.y == 0);
        match (p.kind, &at[..]) {
            (PieceKind::Circle, [a, b])
                if !bubble && end != Pt::default() && (*a == end || *b == end) && along(*a) && along(*b) =>
            {
                bubble = true;
                end = if far(*a) > far(*b) { *a } else { *b };
            }
            (PieceKind::Open, [_, tip, _])
                if !clock && end != Pt::default() && along(*tip) && far(*tip) > far(end) =>
            {
                clock = true;
            }
            _ => rest.push(p),
        }
    }
    let shape = match (bubble, clock) {
        (true, true) => PinShape::InvertedClock,
        (true, false) => PinShape::Inverted,
        (false, true) => PinShape::Clock,
        _ => PinShape::Line,
    };
    (end, shape, rest)
}

/// The number of a pin. Other programs let it stand for several pads.
pub fn number(kind: &Type, number: &str) -> String {
    match kind.pads.iter().find(|p| p.0 == number) {
        Some((_, pads)) => format!("[{pads}]"),
        None => number.to_owned(),
    }
}

/// A part, ready to be a symbol.
pub struct Maker<'a> {
    pub design: &'a Design,
    pub items: Vec<SymbolItem>,
    /// What could not be found.
    pub missing: Vec<String>,
}

impl<'a> Maker<'a> {
    pub fn new(design: &'a Design) -> Maker<'a> {
        Maker { design, items: Vec::new(), missing: Vec::new() }
    }

    fn put(&mut self, unit: u32, style: u32, thing: SymbolThing) {
        self.items.push(SymbolItem { unit, style, thing });
    }

    /// The body of a drawing without its pins.
    fn body(&mut self, unit: u32, style: u32, d: &Drawing) {
        for p in &d.pieces {
            for f in figures(p, &place, true) {
                self.put(unit, style, SymbolThing::Figure(f));
            }
        }
        for t in &d.texts {
            let (vertical, style_of) = self::style(&t.look, Stand::default());
            let text = to::Text {
                text: plain(t.text.trim_end()),
                at: place(t.look.at),
                vertical,
                style: style_of,
            };
            if !text.text.is_empty() {
                self.put(unit, style, SymbolThing::Text(text.centered()));
            }
        }
    }

    fn pin(&mut self, unit: u32, style: u32, d: &Drawing, t: &Terminal, own: to::Pin) {
        let look = self.design.drawings.get(&t.drawing);
        let (end, shape, rest) = pin_look(look);
        let end = t.stand.turn(end);
        let on_page = |p: Pt| place(t.stand.apply(p));
        for f in rest.iter().flat_map(|p| figures(p, &on_page, false)) {
            self.put(unit, style, SymbolThing::Figure(f));
        }
        let size = |h: i32| self::style(&Look { height: h, ..Look::default() }, Stand::default()).1;
        let pin = to::Pin {
            shape,
            at: place(t.stand.at),
            way: if end == Pt::default() { inward(d, t.stand.at) } else { Way::of(place(end)) },
            length: length(end.x.abs() + end.y.abs()),
            name_size: size(d.name_size.0).size.y,
            number_size: size(d.number_size.0).size.y,
            ..own
        };
        self.put(unit, style, SymbolThing::Pin(pin));
    }
}

/// The way from a pin without a line to the middle of its symbol.
fn inward(d: &Drawing, at: Pt) -> Way {
    let all = d.pieces.iter().flat_map(|p| &p.corners).map(|c| c.at);
    let space = Rect::of(all);
    if space.is_empty() {
        return Way::Right;
    }
    let middle = pt(space.min.x.midpoint(space.max.x), space.min.y.midpoint(space.max.y));
    Way::of(place(middle - at))
}

pub fn new_pin(name: &str, number: String, kind: PinKind) -> to::Pin {
    to::Pin {
        name: name.to_owned(),
        number,
        kind,
        shape: PinShape::Line,
        at: Pt::default(),
        way: Way::Right,
        length: 0,
        hidden: false,
        name_size: 0,
        number_size: 0,
    }
}

/// The letters that parts of a family begin with.
pub fn prefix(family: &str) -> &'static str {
    match family.to_uppercase().as_str() {
        "RES" => "R",
        "CAP" => "C",
        "IND" => "L",
        "DIO" | "ZEN" => "D",
        "TRX" => "Q",
        "CON" | "EDG" => "J",
        "SWI" => "SW",
        "CRY" | "XTL" => "Y",
        "FUS" => "F",
        "RLY" | "REL" => "K",
        "TP" => "TP",
        _ => "U",
    }
}

/// The symbol of a type of part. `hidden` says what its parts do not show, if any are known.
pub fn part(kind: &Type, m: &mut Maker, reference: &str, hidden: Option<i32>) -> Symbol {
    let is_connector = kind.role == Role::Connector;
    let styles = kind.gates.iter().map(|g| g.variants.len()).max().unwrap_or(0).max(1);
    let mut units = 0;
    let mut unit_names = Vec::new();
    let mut shown: Option<(i32, &Drawing)> = None;
    for gate in &kind.gates {
        let own: Vec<&[GatePin]> = match is_connector {
            true => gate.pins.chunks(1).collect(),
            false => vec![&gate.pins],
        };
        for pins in own {
            units += 1;
            if is_connector {
                unit_names.push((units, pins[0].number.clone()));
            }
            for style in 0..styles {
                // Every body has to have every unit.
                let Some(v) = gate.variants.get(style).or(gate.variants.last()) else { continue };
                let style = if styles > 1 { style as u32 + 1 } else { 0 };
                let Some(d) = m.design.drawings.get(&v.drawing) else {
                    m.missing.push(v.drawing.clone());
                    continue;
                };
                shown.get_or_insert((d.hidden, d));
                m.body(units, style, d);
                for (i, p) in pins.iter().enumerate() {
                    let of_sign = v.kind.filter(|_| is_connector);
                    let own = new_pin(
                        &letters::pin(&p.name),
                        number(kind, &p.number),
                        pin_kind(of_sign.unwrap_or(p.kind)),
                    );
                    match d.pins.get(i) {
                        Some(t) => m.pin(units, style, d, t, own),
                        None => m.missing.push(format!("{} pin {}", v.drawing, p.number)),
                    }
                }
            }
        }
    }
    signals(kind, m);
    let flags = hidden.or(shown.map(|s| s.0)).unwrap_or_default();
    let mut out = Symbol {
        name: kind.name.clone(),
        units: units.max(1),
        unit_names,
        names_hidden: flags & hide::NAMES != 0,
        numbers_hidden: flags & hide::NUMBERS != 0,
        items: std::mem::take(&mut m.items),
        ..Symbol::default()
    };
    if styles > 1 {
        let longest = kind.gates.iter().max_by_key(|g| g.variants.len());
        out.styles = longest.iter().flat_map(|g| &g.variants).map(|v| v.drawing.clone()).collect();
        for i in 1..out.styles.len() {
            // Names of bodies have to differ.
            if out.styles[..i].contains(&out.styles[i]) {
                out.styles[i] = format!("{} {}", out.styles[i], i + 1);
            }
        }
    }
    let label = |key: &str| shown.and_then(|s| s.1.labels.iter().find(|l| l.name == key));
    let mut field = |name: &str, value: String, key: &str, bit: i32| {
        let look = label(key).map(|l| l.look.clone()).unwrap_or_default();
        let (vertical, style) = style(&look, Stand::default());
        let hidden = label(key).is_none() || flags & bit != 0;
        let at = place(look.at);
        out.fields.push(Field { name: name.to_owned(), value, at, vertical, style, hidden, show_name: false });
    };
    field("Reference", reference.to_owned(), "REF-DES", hide::REFERENCE);
    let known = kind.values.iter().find(|v| v.0.eq_ignore_ascii_case("value") && !v.1.is_empty());
    let value = known.map_or(&kind.name, |v| &v.1);
    field("Value", plain(value), "PART-TYPE", hide::TYPE);
    out
}

/// Pins that no drawing shows. They connect to their nets everywhere.
fn signals(kind: &Type, m: &mut Maker) {
    let of_pins = m.items.iter().filter_map(|i| match &i.thing {
        SymbolThing::Pin(p) => Some(p.at),
        _ => None,
    });
    let taken: Vec<Pt> = of_pins.collect();
    let space = Rect::of(taken.iter().copied());
    let middle = if space.is_empty() { Pt::default() } else { pt(space.min.x.midpoint(space.max.x), space.min.y.midpoint(space.max.y)) };
    let step = |v: Nm| v / (50 * MIL) * 50 * MIL;
    let mut at = pt(step(middle.x), step(middle.y));
    while taken.contains(&at) {
        at.y += 50 * MIL;
    }
    for (pin, net) in &kind.signals {
        let own = new_pin(&letters::net(net), number(kind, pin), PinKind::PowerIn);
        let size = TextStyle::default().size.y;
        let pin = to::Pin { at, hidden: true, name_size: size, number_size: size, ..own };
        m.put(0, 0, SymbolThing::Pin(pin));
    }
}

/// The sign of a supply.
pub fn supply(variant: &Variant, m: &mut Maker, net: &str) -> Symbol {
    match m.design.drawings.get(&variant.drawing) {
        Some(d) => {
            m.body(0, 0, d);
            // The line from the wire to the sign belongs to its pin.
            for t in &d.pins {
                let own = Terminal { stand: Stand { at: t.stand.at, ..t.stand }, ..t.clone() };
                let (end, _, rest) = pin_look(m.design.drawings.get(&own.drawing));
                let mut lines: Vec<Piece> = rest.into_iter().cloned().collect();
                if end != Pt::default() {
                    let corners = [Pt::default(), end].map(|at| Corner { at, arc: None });
                    lines.push(Piece {
                        kind: PieceKind::Open,
                        width: 10,
                        style: -1,
                        corners: corners.to_vec(),
                    });
                }
                let on_page = |p: Pt| place(own.stand.apply(p));
                for f in lines.iter().flat_map(|p| figures(p, &on_page, false)) {
                    m.put(0, 0, SymbolThing::Figure(f));
                }
            }
        }
        None => m.missing.push(variant.drawing.clone()),
    }
    let size = TextStyle::default().size.y;
    let pin = to::Pin {
        name_size: size,
        number_size: size,
        ..new_pin("", "1".to_owned(), PinKind::PowerIn)
    };
    m.put(0, 0, SymbolThing::Pin(pin));
    Symbol {
        name: variant.drawing.clone(),
        power: Power::Global,
        units: 1,
        names_hidden: true,
        numbers_hidden: true,
        items: std::mem::take(&mut m.items),
        fields: ["Reference", "Value"]
            .map(|name| Field {
                name: name.to_owned(),
                value: if name == "Value" { net.to_owned() } else { "#PWR".to_owned() },
                hidden: name == "Reference",
                ..Field::default()
            })
            .to_vec(),
        ..Symbol::default()
    }
}
