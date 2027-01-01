//! Parts, and the footprints of the library.

use ecad_say::word;
use super::layers::number;
use super::{Converter, pads};
use crate::names::{bars, original, plain};
use crate::shape;
use crate::text;
use crate::tree::Node;
use ecad_geom::{Angle, Geometry, Pt};
use ecad_import::board::*;
use ecad_import::{Level, Sides};
use std::collections::HashMap;

/// Attributes that have a place of their own in our parts.
const NAMES: [(&str, usize); 3] = [("RefDes", 0), ("Value", 1), ("Type", 2)];

/// Attributes that say nothing outside of P-CAD.
fn is_noise(name: &str) -> bool {
    name.trim().is_empty() || name.starts_with("$$") || name.eq_ignore_ascii_case("CompCopy")
}

/// The drawing of a pattern that is shown.
pub fn graphics<'a>(pattern: &'a Node, wanted: &str) -> Option<&'a Node> {
    let all: Vec<&Node> = pattern.all("patterngraphicsdef").collect();
    let name = if wanted.is_empty() { pattern.word("patterngraphicsnameref") } else { wanted };
    let named = all.iter().find(|g| g.word("patterngraphicsnamedef") == name);
    // The older ones have it without a name.
    named.or(all.first()).copied().or_else(|| (pattern.has("multilayer") || pattern.has("layercontents")).then_some(pattern))
}

/// What the pins of a pattern are called, by the numbers of its pads.
pub fn pins(component: Option<&Node>, pattern: &str) -> HashMap<i64, String> {
    let all: Vec<&Node> = component.into_iter().flat_map(|c| c.all("attachedpattern")).collect();
    let own = all.iter().find(|a| a.word("patternname").eq_ignore_ascii_case(pattern)).or(all.first());
    let mut out = HashMap::new();
    let mut last = 0;
    for n in own.into_iter().flat_map(|a| a.all("padpinmap")).flat_map(|m| &m.nodes) {
        match n.name.as_str() {
            "padnum" => last = n.int(0),
            "comppinref" => drop(out.insert(last, n.text(0).to_owned())),
            _ => {}
        }
    }
    out
}

/// A part in the list of the board.
struct Listed<'a> {
    node: &'a Node,
    component: Option<&'a Node>,
}

impl<'a> Converter<'a> {
    pub fn parts(&mut self) {
        let library = |name: &'static str| self.root.all("library").flat_map(move |l| l.all(name));
        let patterns: HashMap<&str, &'a Node> = library("patterndefextended").chain(library("patterndef")).map(|p| (p.text(0), p)).collect();
        let components: HashMap<&str, &'a Node> = library("compdef").map(|p| (p.text(0), p)).collect();
        let lists = || self.root.all("netlist");
        let listed: HashMap<&str, Listed> = lists()
            .flat_map(|l| l.all("compinst"))
            .map(|c| (c.text(0), Listed { node: c, component: components.get(c.word("compref")).copied() }))
            .collect();
        let mut nets: HashMap<&str, HashMap<&str, Net>> = HashMap::new();
        for n in lists().flat_map(|l| l.all("net")) {
            let net = self.net(n.text(0));
            for p in n.all("node") {
                nets.entry(p.text(0)).or_default().insert(p.text(1), net);
            }
        }
        let sides = Sides::of(&self.board);
        let empty = HashMap::new();
        for (i, p) in self.drawn_all("pattern").into_iter().enumerate() {
            let name = p.word("refdesref").trim();
            let wanted = p.get("patterngraphicsref").map_or("", |g| g.word("patterngraphicsnameref"));
            let wanted = if wanted.is_empty() { p.word("patterngraphicsnameref") } else { wanted };
            let found = patterns.get(p.word("patternref")).copied();
            let Some((pattern, drawn)) = found.and_then(|f| Some((f, graphics(f, wanted)?))) else {
                self.report.item(Level::Lost, word!("Parts whose footprint is not in the file"), name);
                continue;
            };
            let part = listed.get(name);
            let component = part.and_then(|p| p.component);
            let pins = pins(component, original(pattern));
            let mut f = self.footprint(pattern, drawn, &pins, nets.get(name).unwrap_or(&empty));
            f.key = format!("part {i}");
            self.place(&mut f, p, part, &sides);
            self.vias_in(&mut f);
            self.board.footprints.push(f);
        }
        let mut count = 0;
        for p in self.drawn_all("pad") {
            let net = self.net(p.word("netnameref"));
            let Some(style) = self.pads.get(p.word("padstyleref")) else {
                self.report.item(Level::Lost, STYLES, p.word("padstyleref"));
                continue;
            };
            let name = p.word("padnum")
.to_owned();
            for pad in pads::pads(style, &self.layers, &name, p.place(), shape::angle(p)) {
                count += 1;
                let number = if pad.number.is_empty() { String::new() } else { "1".to_owned() };
                let mut f = ecad_import::lone(Pad { net: if pad.kind == PadKind::Mechanical { 0 } else { net }, number, ..pad }, count);
                f.locked = p.is("isfixed");
                if p.is("isflipped") {
                    f.flip(&sides);
                    f.angle = Angle(180.0);
                }
                f.mounting = Mounting::of(&f.pads);
                self.board.footprints.push(f);
            }
        }
    }

    /// A footprint as it is in the library. Its texts are turned as in there.
    pub fn footprint(&mut self, pattern: &'a Node, drawn: &'a Node, pins: &HashMap<i64, String>, nets: &HashMap<&str, Net>) -> Footprint {
        let mut f = Footprint { name: original(pattern).to_owned(), ..Footprint::default() };
        // On no layer until the file says where they are.
        let nowhere = |name: &str| Field { name: name.to_owned(), text: Text { layer: Layer::CMTS, ..Text::hidden("", false) } };
        f.fields = vec![nowhere("Reference"), nowhere("Value"), nowhere("Type")];
        for p in drawn.all("multilayer").flat_map(|m| &m.nodes) {
            match p.name.as_str() {
                "pad" => {
                    let Some(style) = self.pads.get(p.word("padstyleref")) else {
                        self.report.item(Level::Lost, STYLES, format!("{}: {}", f.name, p.word("padstyleref")));
                        continue;
                    };
                    let id = p.get("padnum").map_or(0, |n| n.int(0));
                    let own = p.word("defaultpindes").trim();
                    let name = pins.get(&id).cloned().unwrap_or_else(|| if own.is_empty() { id.to_string() } else { own.to_owned() });
                    let net = nets.get(name.as_str()).copied().unwrap_or(0);
                    let made = pads::pads(style, &self.layers, &name, p.place(), shape::angle(p));
                    f.pads.extend(made.into_iter().map(|p| Pad { net: if p.kind == PadKind::Mechanical { 0 } else { net }, ..p }));
                }
                "via" => {
                    if let Some(style) = self.vias.get(p.word("viastyleref")) {
                        f.pads.extend(pads::pads(style, &self.layers, VIA, p.place(), shape::angle(p)).into_iter().take(1));
                    }
                }
                "pickpoint" | "gluepoint" | "testpoint" | "patterngraphicsnamedef" => {}
                "polykeepout" => f.zones.extend(self.keepout(p, self.layers.all_copper())),
                _ => self.unknown(p),
            }
        }
        for l in drawn.all("layercontents") {
            let layer = self.layers.of(number(l));
            for d in l.nodes.iter().skip(1) {
                match d.name.as_str() {
                    "line" | "arc" | "triplepointarc" => {
                        f.drawings.extend(shape::stroke(d).map(|g| Drawing::line(g, shape::width(d), layer)));
                    }
                    "pcbpoly" | "poly" => f.drawings.extend(shape::area(d).map(|c| Drawing::filled(Geometry::Polygon(c), layer))),
                    "polykeepout" if !layer.is_copper() => *self.unknown.entry(OTHER_KEEPOUTS.to_owned()).or_default() += 1,
                    "polykeepout" => f.zones.extend(self.keepout(d, LayerSet::of(&[layer]))),
                    "polycutout" if layer == Layer::EDGE => {
                        let ring = d.get("pcbpoly").or(d.get("poly")).and_then(shape::area);
                        f.drawings.extend(ring.map(|c| Drawing::line(Geometry::Polygon(c), 50_000, layer)));
                    }
                    "text" => {
                        let words = plain(d.text(0));
                        if !words.trim().is_empty() {
                            f.texts.push(text::text(&words, d, d.place(), &self.style(d), layer));
                        }
                    }
                    "attr" => self.attribute(&mut f, d, layer, d.place()),
                    _ => self.unknown(d),
                }
            }
        }
        // A via in a pad is a part of it.
        let areas: Vec<_> = f.pads.iter().filter(|p| p.number != VIA && p.kind == PadKind::Smd).map(|p| p.area_on(p.layers.iter().next().unwrap_or(Layer::F_CU))).collect();
        let hit = |p: Pt| {
            let within = areas.iter().position(|a| a.rings().any(|r| ecad_poly::ring_contains(r, p)));
            within.and_then(|i| f.pads.iter().filter(|p| p.number != VIA && p.kind == PadKind::Smd).nth(i)).map(|p| (p.number.clone(), p.net))
        };
        let owners: Vec<Option<(String, Net)>> = f.pads.iter().map(|p| if p.number == VIA { hit(p.position) } else { None }).collect();
        for (p, owner) in f.pads.iter_mut().zip(owners) {
            if p.number == VIA {
                (p.number, p.net) = owner.unwrap_or_default();
            }
        }
        f.join_copper();
        f.mounting = Mounting::of(&f.pads);
        f
    }

    /// An attribute that is shown, or that only says where one is.
    fn attribute(&self, f: &mut Footprint, a: &Node, layer: Layer, at: Pt) {
        let (name, value) = (a.text(0), a.text(1));
        let made = |words: &str| Text { visible: a.is("isvisible"), ..text::text(words, a, at, &self.style(a), layer) };
        if let Some((_, i)) = NAMES.iter().find(|n| n.0.eq_ignore_ascii_case(name)) {
            let words = f.fields[*i].text.text.clone();
            f.fields[*i].text = made(&words);
        } else if !is_noise(name) && !value.trim().is_empty() {
            match f.fields.iter_mut().find(|f| f.name.eq_ignore_ascii_case(name)) {
                Some(old) => old.text = made(&plain(value)),
                None => f.fields.push(Field { name: name.to_owned(), text: made(&plain(value)) }),
            }
        }
    }

    /// Puts a footprint where its part is, with the names and texts of that.
    fn place(&mut self, f: &mut Footprint, p: &'a Node, part: Option<&Listed>, sides: &Sides) {
        let back = p.is("isflipped");
        f.position = p.place();
        f.locked = p.is("isfixed");
        f.angle = shape::angle(p);
        if back {
            // Theirs are turned over from left to right, ours from top to bottom.
            f.flip(sides);
            f.angle = (f.angle + Angle(180.0)).normalized();
        }

        let angle = f.angle;
        f.texts.iter_mut().chain(f.fields.iter_mut().map(|f| &mut f.text)).for_each(|t| t.angle = (t.angle + angle).normalized());
        // The part says anew where the texts of its attributes are, by where they are seen from it.
        for a in p.all("patterngraphicsref").flat_map(|g| g.all("attr")).chain(p.all("attr")) {
            let known = NAMES.iter().find(|n| n.0.eq_ignore_ascii_case(a.text(0))).map(|n| f.fields[n.1].text.layer);
            let layer = known.or_else(|| f.fields.iter().find(|f| f.name.eq_ignore_ascii_case(a.text(0))).map(|f| f.text.layer));
            let silk = if back { Layer::B_SILK } else { Layer::F_SILK };
            let layer = layer.filter(|l| *l != Layer::CMTS).unwrap_or(silk);
            let at = f.local(f.position + a.place());
            self.attribute(f, a, layer, at);
        }
        let given = |a: &str| part.and_then(|p| p.node.attribute(a)).or_else(|| p.all("patterngraphicsref").find_map(|g| g.attribute(a))).unwrap_or_default().trim();
        let component = part.and_then(|p| p.component);
        let name = p.word("refdesref").trim();
        let kind = component.map(original).unwrap_or_else(|| given("Type")).trim().to_owned();
        let value = part.map_or("", |p| p.node.word("compvalue")).trim();
        let value = [value, given("Value"), kind.as_str()].into_iter().find(|v| !v.is_empty()).unwrap_or(&f.name).to_owned();
        f.fields[0].text.text = plain(name);
        f.fields[1].text.text = plain(&value);
        f.fields[2].text.text = plain(&kind);
        if kind.is_empty() || (kind == value && !(f.fields[2].text.visible && !f.fields[1].text.visible)) {
            f.fields.remove(2);
        } else if kind == value {
            // The kind is shown and the value is not, though both are the same.
            f.fields.swap(1, 2);
            f.fields.remove(2);
            "Value".clone_into(&mut f.fields[1].name);
        } else {
            "Part".clone_into(&mut f.fields[2].name);
        }
        let own = part.into_iter().flat_map(|p| p.node.attributes().chain(p.component.into_iter().flat_map(Node::attributes)));
        for (name, text) in own {
            let is_known = NAMES.iter().any(|n| n.0.eq_ignore_ascii_case(name)) || is_noise(name);
            if is_known || text.trim().is_empty() {
                continue;
            }
            if name.eq_ignore_ascii_case("Description") {
                text.clone_into(&mut f.description);
            }
            if !f.fields.iter().any(|f| f.name.eq_ignore_ascii_case(name)) {
                f.fields.push(Field { name: name.to_owned(), text: Text::hidden(plain(text), back) });
            }
        }
        for t in f.fields.iter_mut().map(|f| &mut f.text).filter(|t| t.layer == Layer::CMTS && !t.visible) {
            (t.layer, t.mirror) = (if back { Layer::B_FAB } else { Layer::F_FAB }, back);
        }
        let is_part = part.is_some() && !f.pads.is_empty();

        (f.board_only, f.not_in_bom, f.not_in_positions) = (!is_part, !is_part, !is_part);
        for p in &mut f.pads {
            p.number = bars(&p.number);
        }
        super::copper::join_stars(f);
    }

    /// Vias of a footprint that lie in none of its pads belong to the board.
    fn vias_in(&mut self, f: &mut Footprint) {
        let lost = f.pads.iter().filter(|p| p.kind == PadKind::ThroughHole && p.number.is_empty() && p.net == 0).count();
        if lost > 0 {
            let text = word!("Vias of footprints that no pad has under it. They are pads without a net");
            self.report.item(Level::Changed, text, f.reference());
        }
    }

    pub fn style(&self, n: &Node) -> text::Letters {
        self.letters.get(n.word("textstyleref")).cloned().unwrap_or_default()
    }
}

/// Said of keepouts that are only for the printed letters.
pub const OTHER_KEEPOUTS: &str = "keepout on a layer without copper";

/// What vias are called until their pads are known.
const VIA: &str = "\u{1}via";

const STYLES: &str = word!("Pads of a style that the file does not have");

