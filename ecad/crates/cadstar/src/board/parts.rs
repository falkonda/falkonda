//! Parts, and the footprints of the library.

use super::pads::{self, Side};
use super::{ABSENT, Converter, bars};
use crate::path::{Frame, Shape, nm};
use crate::text;
use crate::tree::Node;
use ecad_geom::Angle;
use ecad_import::board::*;
use ecad_import::polygon_pad;
use ecad_import::Sides;
use ecad_import::{Level, letters};
use std::collections::HashMap;

/// What the pins of a part are called, by their numbers in the file.
pub fn pin_names(part: Option<&Node>) -> HashMap<i64, String> {
    let mut out = HashMap::new();
    let Some(part) = part else { return out };
    // The part can have names of its own beside those of its definition.
    for (from, name) in [(part.get("PARTDEFINITION"), "PARTDEFINITIONPIN"), (Some(part), "PARTPIN")] {
        for p in from.into_iter().flat_map(|n| n.all(name)) {
            let get = |k: &str| p.get(k).map(|n| n.text(0).trim()).filter(|n| !n.is_empty());
            // Identifiers that are numbers only count the lines of the part.
            if let Some(own) = get("PINNAME").or_else(|| get("PINIDENTIFIER").filter(|n| !is_number(n))) {
                out.insert(p.int(0), own.to_owned());
            }
        }
    }
    out
}

fn is_number(s: &str) -> bool {
    s.bytes().all(|b| b.is_ascii_digit())
}

/// What a pad on its own calls itself.
fn own_name(p: &Node) -> String {
    let own = p.get("PADIDENTIFIER").map_or("", |n| n.text(0).trim());
    if own.is_empty() || is_number(own) { p.text(0).to_owned() } else { own.to_owned() }
}

/// The name of a footprint with that of its other form.
pub fn symbol_name(s: &Node) -> String {
    let (name, other) = (s.text(1).trim(), s.text(2).trim());
    if other.is_empty() { name.to_owned() } else { format!("{name} ({other})") }
}

/// Another kind of pad for a pin of one part.
struct Exception<'a> {
    code: Option<&'a str>,
    angle: Option<Angle>,
    side: Option<Side>,
}

/// Pads that lie on each other join their nets on purpose, as in the middle of a star.
fn join_stars(f: &mut Footprint) {
    for (i, a) in f.pads.iter().enumerate() {
        for b in &f.pads[i + 1..] {
            let is_near = a.position.distance(b.position) < f64::from(a.copper.front().size.x.min(b.copper.front().size.x)) / 2.0;
            if a.net != b.net && a.net != 0 && b.net != 0 && is_near && a.number != b.number {
                let pair = format!("{}, {}", a.number, b.number);
                if !f.net_ties.contains(&pair) {
                    f.net_ties.push(pair);
                }
            }
        }
    }
}

/// All that a footprint is made of, without what belongs to a part.
#[derive(Default)]
pub struct Wanted<'a> {
    pins: HashMap<i64, String>,
    nets: HashMap<i64, Net>,
    exceptions: HashMap<i64, Exception<'a>>,
}

impl<'a> Converter<'a> {
    pub fn parts(&mut self) {
        let library = self.root.get("LIBRARY");
        let symbols: HashMap<&str, &'a Node> = library.into_iter().flat_map(|l| l.all("SYMDEF")).map(|s| (s.text(0), s)).collect();
        let parts: HashMap<&str, &'a Node> = self.root.all("PARTS").flat_map(|p| p.all("PART")).map(|p| (p.text(0), p)).collect();
        let mut nets: HashMap<&str, HashMap<i64, Net>> = HashMap::new();
        for n in self.every("NET") {
            let net = self.net(n.text(0));
            for p in n.all("PIN") {
                nets.entry(p.text(1)).or_default().insert(p.int(2), net);
            }
        }
        let sides = Sides::of(&self.board);
        for c in self.every("COMP") {
            if self.is_of_variant(c) {
                continue;
            }
            let Some(symbol) = symbols.get(c.text(3)) else {
                self.report.item(Level::Lost, "Parts whose footprint is not in the file", c.text(1));
                continue;
            };
            let part = parts.get(c.text(2)).copied();
            let wanted = Wanted {
                pins: pin_names(part),
                nets: nets.remove(c.text(0)).unwrap_or_default(),
                exceptions: self.exceptions(c),
            };
            let mut f = self.footprint(symbol, &wanted);
            self.place(&mut f, c, part, &sides);
            self.board.footprints.push(f);
        }
    }

    /// Whether it only says how a part is in another variant than the main one.
    pub fn is_of_variant(&self, c: &Node) -> bool {
        let main = self.every("VHIERARCHY").find_map(|v| v.get("VMASTER")).map_or("V0", |v| v.text(0));
        c.get("VCOMPMASTER").is_some_and(|v| v.text(1) != main)
    }

    fn exceptions(&self, c: &'a Node) -> HashMap<i64, Exception<'a>> {
        let one = |p: &'a Node| Exception {
            code: p.get("PADCODEREF").map(|c| c.text(0)),
            angle: p.get("ORIENT").map(|_| crate::path::angle(p, self.version)),
            side: p.get("SIDE").map(|s| Side::of(s.text(0))),
        };
        c.all("PADEXCEPTION").map(|p| (p.int(0), one(p))).collect()
    }

    /// A footprint as it is in the library.
    pub fn footprint(&mut self, s: &'a Node, wanted: &Wanted) -> Footprint {
        let frame = Frame::at(s.get("PT"));
        let mut f = Footprint { name: symbol_name(s), ..Footprint::default() };
        for p in s.all("PAD") {
            let number = p.int(0);
            let own = wanted.exceptions.get(&number);
            let id = own.and_then(|e| e.code).unwrap_or(p.text(1));
            let side = own.and_then(|e| e.side).unwrap_or(Side::of(p.text(2)));
            let angle = own.and_then(|e| e.angle).unwrap_or(crate::path::angle(p, self.version));
            let Some(code) = self.pads.get(id) else {
                self.report.item(Level::Lost, "Pads of a kind that the file does not have", format!("{} {}", f.name, p.text(0)));
                continue;
            };
            let name = wanted.pins.get(&number).cloned().unwrap_or_else(|| own_name(p));
            let (made, trouble) = pads::pads(code, side, &self.layers, &name, frame.of(p), angle);
            if let Some(text) = trouble.filter(|t| self.told.insert(format!("{t} {id}"))) {
                self.report.item(Level::Changed, text, self.pad_names.get(id).copied().unwrap_or(id));
            }
            let net = wanted.nets.get(&number).copied().unwrap_or(0);
            f.pads.extend(made.into_iter().map(|p| Pad {
                net: if p.kind == PadKind::Mechanical { 0 } else { net },
                // Only for the spokes of areas that have some.
                thermal: code.clearance.zip(code.relief).map(|(gap, spoke)| Thermal { gap, spoke, angle: Angle(45.0) }),
                ..p
            }));
        }
        for d in s.all("FIGURE") {
            if let Some(shape) = Shape::of(d, frame) {
                let drawn = self.draw(&shape, self.width(d.text(1)), self.drawn_on(d.text(2)));
                f.drawings.extend(drawn);
            }
        }
        self.own_copper(&mut f, s, frame, wanted);
        for a in s.all("COMPAREA") {
            self.area(a, frame, &mut f.zones);
        }
        for t in s.all("TEXT") {
            f.texts.extend(self.text(t, 1, frame, None));
        }
        f.join_copper();
        // Pads with the same name are the same pin, even if only one of them is in the net.
        let joined: HashMap<String, Net> = f.pads.iter().filter(|p| p.net != 0).map(|p| (p.number.clone(), p.net)).collect();
        for p in f.pads.iter_mut().filter(|p| p.net == 0 && !p.number.is_empty()) {
            p.net = joined.get(&p.number).copied().unwrap_or(0);
        }
        join_stars(&mut f);
        f.mounting = Mounting::of(&f.pads);
        f
    }

    /// Copper of the footprint. What belongs to a pin becomes a pad of it.
    fn own_copper(&mut self, f: &mut Footprint, s: &'a Node, frame: Frame, wanted: &Wanted) {
        let front = self.layers.copper.first().copied().unwrap_or(Layer::F_CU);
        for c in s.all("COMPCOPPER") {
            let Some(shape) = Shape::of(c, frame) else { continue };
            // One of the layers that mean several is the side of the part.
            let copper = match c.text(1) {
                "LAY4" => LayerSet::of(&[front]),
                id => self.layers.copper(id),
            };
            let layers = if copper == LayerSet::EMPTY { self.drawn_on(c.text(1)) } else { copper };
            let width = self.width(c.text(0));
            let pin = c.get("ASSOCPIN");
            for layer in layers.iter() {
                let drawn = self.draw(&shape, width, LayerSet::of(&[layer]));
                let Some(pin) = pin.filter(|_| layer.is_copper()) else {
                    f.drawings.extend(drawn);
                    continue;
                };
                let number = pin.int(0);
                let name = wanted.pins.get(&number).cloned();
                let name = name.or_else(|| s.all("PAD").find(|p| p.int(0) == number).map(own_name)).unwrap_or_else(|| number.to_string());
                let net = wanted.nets.get(&number).copied().unwrap_or(0);
                let mut area = ecad_poly::PolySet::new();
                drawn.iter().for_each(|d| area.append(d.area()));
                area.simplify();
                f.pads.extend(area.polygons.iter().map(|p| polygon_pad(p, layer, &name, net)));
            }
        }
    }

    /// Puts a footprint where its part is, with the names and texts of that.
    fn place(&mut self, f: &mut Footprint, c: &'a Node, part: Option<&'a Node>, sides: &Sides) {
        let back = c.has("MIRROR");
        f.key = format!("part {}", c.text(0));
        f.position = Frame::default().of(c);
        f.angle = crate::path::angle(c, self.version);
        f.locked = c.has("FIX");
        f.group = self.group(c);
        if back {
            // Theirs are turned over from left to right, ours from top to bottom.
            f.flip(sides);
            f.angle = (f.angle + Angle(180.0)).normalized();
        }
        for t in &mut f.texts {
            t.angle = (t.angle + f.angle).normalized();
        }
        let part_name = part.map_or("", |p| p.text(1)).trim();
        let attributes = self.fields(c, part);
        let hidden = |name: &str, text: &str| Field { name: name.to_owned(), text: Text::hidden(letters::plain(text), back) };
        let value = attributes.iter().find(|a| a.0 == "Value").map_or(part_name, |a| &a.1).to_owned();
        f.fields = vec![hidden("Reference", c.text(1).trim()), hidden("Value", &value)];
        if !part_name.is_empty() && value != part_name {
            f.fields.push(hidden("Part", part_name));
        }
        for (name, text) in &attributes {
            if name == "Description" {
                f.description.clone_from(text);
            }
            if !f.fields.iter().any(|f| f.name.eq_ignore_ascii_case(name)) {
                f.fields.push(hidden(name, text));
            }
        }
        // Holes and logos that no part is behind.
        let is_there = part.is_some_and(|p| p.get("PARTDEFINITION").is_some_and(|d| d.has("GATEDEFINITION")) || p.has("PARTPIN"));
        let is_part = is_there || f.pads.iter().any(|p| p.net != 0);
        (f.board_only, f.not_in_bom, f.not_in_positions) = (!is_part, !is_part, !is_part);
        if c.get("VCOMPMASTER").is_some_and(|v| v.has("NOTFITTED")) || attributes.iter().any(|a| a.0 == "not_fitted" && !matches!(a.1.as_str(), "0" | "no" | "NO")) {
            f.not_fitted = true;
        }
        let at = f.clone();
        let put = |t: Text| Text { position: at.local(t.position), keep_upright: false, ..t };
        for l in c.all("TEXTLOC") {
            let (words, field) = match l.text(0) {
                "COMP_NAME" => (c.text(1).trim(), Some(0)),
                "COMP_NAME2" => ("${REFERENCE}", None),
                "PART_NAME" => ("${VALUE}", Some(1)),
                _ => continue,
            };
            let layer = self.layers.of(l.text(2));
            let is_print = matches!(layer, Layer::F_SILK | Layer::B_SILK);
            let letters = self.letters.get(l.text(1)).cloned().unwrap_or_default();
            let made = put(text::text("", l, &letters, Frame::default(), self.version, layer));
            match field {
                Some(0) => f.fields[0].text = Text { text: letters_of(words), ..made },
                // The name of the part is printed only if somebody asks for it, as is a second name.
                Some(i) if !is_print && part_name == value => f.fields[i].text = Text { text: letters::plain(&value), ..made },
                None if !is_print => f.texts.push(Text { text: words.to_owned(), ..made }),
                _ => {}
            }
        }
        for a in c.all("ATTR") {
            let name = self.attributes.get(a.text(0)).copied().unwrap_or_default();
            let Some(l) = a.get("ATTRLOC").filter(|_| name == "Value") else { continue };
            let layer = self.layers.of(l.text(1));
            let letters = self.letters.get(l.text(0)).cloned().unwrap_or_default();
            let made = put(text::text("", l, &letters, Frame::default(), self.version, layer));
            let is_print = matches!(layer, Layer::F_SILK | Layer::B_SILK);
            f.fields[1].text = Text { text: letters::plain(&value), visible: !is_print, ..made };
        }
    }

    /// The attributes of a part, first its own and then those of its kind.
    pub fn fields(&self, c: &Node, part: Option<&Node>) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = Vec::new();
        let definition = part.and_then(|p| p.get("PARTDEFINITION"));
        for a in [Some(c), part, definition].into_iter().flatten().flat_map(|n| n.all("ATTR")) {
            let name = field_name(self.attributes.get(a.text(0)).copied().unwrap_or_default());
            let text = text::plain(a.text(1)).trim().to_owned();
            if let Some(name) = name.filter(|_| !text.is_empty() && text != ABSENT)
                && !out.iter().any(|o| o.0.eq_ignore_ascii_case(&name))
            {
                out.push((name, text));
            }
        }
        out
    }
}

fn letters_of(name: &str) -> String {
    letters::plain(&bars(name))
}

/// What we call an attribute. `None` for those that only CADSTAR itself has a use for.
pub fn field_name(name: &str) -> Option<String> {
    let name = name.trim();
    match name {
        "" => None,
        "(PartDescription)" => Some("Description".to_owned()),
        "(PartNumber)" => Some("Part Number".to_owned()),
        "(PartDefinitionValue)" => Some("Value".to_owned()),
        _ if name.starts_with('(') => None,
        // Names of ours, for something else.
        _ if ["reference", "footprint"].contains(&name.to_lowercase().as_str()) => Some(format!("Own {name}")),
        _ => Some(name.to_owned()),
    }
}

/// A footprint for the library, which names its pads as the library does.
pub fn library_footprint<'a>(c: &mut Converter<'a>, s: &'a Node, pins: HashMap<i64, String>) -> Footprint {
    let mut f = c.footprint(s, &Wanted { pins, ..Wanted::default() });
    f.key = format!("footprint {}", s.text(0));
    let mut fields = vec![
        Field { name: "Reference".to_owned(), text: Text::hidden("REF**", false) },
        Field { name: "Value".to_owned(), text: Text::hidden(f.name.clone(), false) },
    ];
    for l in s.all("TEXTLOC") {
        let i = match l.text(0) {
            "COMP_NAME" => 0,
            "PART_NAME" => 1,
            _ => continue,
        };
        let layer = c.layers.of(l.text(2));
        let letters = c.letters.get(l.text(1)).cloned().unwrap_or_default();
        let words = fields[i].text.text.clone();
        let is_print = matches!(layer, Layer::F_SILK | Layer::B_SILK);
        let made = text::text("", l, &letters, Frame::at(s.get("PT")), c.version, layer);
        fields[i].text = Text { text: words, visible: i == 0 || !is_print, ..made };
    }
    if let Some(high) = s.get("SYMHEIGHT").map(|h| nm(h.int(0))).filter(|h| *h > 0) {
        fields.push(Field { name: "Height".to_owned(), text: Text::hidden(format!("{} mm", ecad_geom::format_mm(high)), false) });
    }
    f.fields = fields;
    f
}
