//! Writes the board for another router.

use crate::{um, via_name, word};
use ecad_board::{Board, Layer, NetId, PadKind, PadShape};
use ecad_geom::{Nm, Pt, Rect};
use ecad_poly::{Corners, Fit, PolySet, Ring};
use ecad_rules::{Item, NetClass, Rules, Size};
use ecad_shape::item::Outlines;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;

/// How far a polygon may be from the curve that it stands for.
const ERROR: Nm = 5_000;

pub struct Design {
    pub text: String,
    /// What the format can't say, or what was left out.
    pub says: Vec<String>,
}

struct Writer<'a> {
    board: &'a Board,
    rules: &'a Rules,
    layers: Vec<Layer>,
    /// The distance that holds for all.
    clearance: Nm,
    /// The names of padstacks by what they look like.
    stacks: BTreeMap<String, String>,
    vias: BTreeMap<String, String>,
    out: String,
}

/// The board as `.dsn`. `name` is that of its file.
pub fn design(board: &Board, rules: &Rules, name: &str) -> Result<Design, String> {
    let layers: Vec<Layer> = board.layers.iter().filter(|l| l.layer.is_copper()).map(|l| l.layer).collect();
    let clearance = rules.net_class(NetId::NONE).get(Size::Clearance).unwrap_or(200_000).max(rules.settings.setup.clearance);
    let mut w = Writer { board, rules, layers, clearance, stacks: BTreeMap::new(), vias: BTreeMap::new(), out: String::new() };
    let mut says = Vec::new();

    let mut body = String::new();
    w.structure(&mut says)?;
    body.push_str(&std::mem::take(&mut w.out));
    let pins = w.parts();
    body.push_str(&std::mem::take(&mut w.out));
    w.network(&pins);
    w.wiring();
    let rest = std::mem::take(&mut w.out);
    w.padstacks();

    let mut text = format!("(pcb \"{}\"\n  (parser\n    (string_quote \")\n    (space_in_quoted_tokens on)\n    (host_cad \"Falkonda\")\n    (host_version \"{}\")\n  )\n  (resolution um 10)\n  (unit um)\n", word(name), env!("CARGO_PKG_VERSION"));
    // The vias of all classes are known only now, and belong into the structure.
    let vias: String = w.vias.keys().map(|v| format!(" \"{v}\"")).collect();
    text.push_str(&body.replacen("(via)", &format!("(via{vias})"), 1));
    text.push_str(&w.out);
    text.push_str("  )\n");
    text.push_str(&rest);
    text.push_str(")\n");
    if rules.has_custom(ecad_rules::Kind::Clearance) || rules.has_custom(ecad_rules::Kind::TrackWidth) {
        says.push("Your own rules for distances and widths (.kicad_dru) don't fit into this format: check the board afterwards".to_owned());
    }
    Ok(Design { text, says })
}

impl Writer<'_> {
    fn points(ring: &[Pt], from: Pt) -> String {
        ring.iter().map(|p| format!(" {} {}", um(p.x - from.x), um(from.y - p.y))).collect()
    }

    fn structure(&mut self, says: &mut Vec<String>) -> Result<(), String> {
        let setup = &self.rules.settings.setup;
        self.out.push_str("  (structure\n");
        for (i, layer) in self.layers.clone().into_iter().enumerate() {
            let def = self.board.layers.iter().find(|l| l.layer == layer);
            // Nobody lays tracks on a layer that is called one for supplies. On the outside there are pads to reach.
            let kind = if def.is_some_and(|d| d.kind == "power") && !layer.is_outer_copper() { "power" } else { "signal" };
            let _ = writeln!(self.out, "    (layer {} (type {kind}) (property (index {i})))", layer.name());
        }

        // The edge. What it needs more than the usual distance makes the board smaller.
        let area = ecad_shape::closed::board_area(self.board, ERROR).area;
        let mut inside = area.clone();
        let more = (setup.edge_clearance - self.clearance).max(0);
        inside.inflate(-more, Corners::RoundAll, ERROR);
        let size = |r: &Ring| Rect::of(r.iter().copied()).size();
        let largest = |s: &PolySet| s.polygons.iter().max_by_key(|p| { let (w, h) = size(&p.outline); w * h }).cloned();
        let Some(whole) = largest(&area) else {
            return Err("the board has no closed outline, which the other program needs".to_owned());
        };
        if area.polygons.len() > 1 {
            says.push(format!("There are {} boards in this file, and only the largest goes along", area.polygons.len()));
        }
        let whole = if inside.polygons.len() == area.polygons.len() { largest(&inside).unwrap_or(whole) } else { whole };
        let closed = |r: &Ring| r.iter().chain(r.first()).copied().collect::<Ring>();
        let _ = writeln!(self.out, "    (boundary (path pcb 0{}))", Self::points(&closed(&whole.outline), Pt::default()));
        for hole in &whole.holes {
            let _ = writeln!(self.out, "    (keepout \"\" (polygon signal 0{}))", Self::points(&closed(hole), Pt::default()));
        }

        let board = self.board;
        // Holes without copper.
        let more = (setup.hole_clearance - self.clearance).max(0);
        for pad in board.footprints.iter().flat_map(|f| &f.pads).filter(|p| p.kind == PadKind::Mechanical) {
            let Some(d) = pad.drill else { continue };
            let _ = writeln!(self.out, "    (keepout \"\" (circle signal {} {} {}))", um(d.size.x.max(d.size.y) + 2 * more), um(pad.position.x), um(-pad.position.y));
        }
        // Copper of drawings and texts, and what stands in a part without being a pad.
        let outlines = Outlines::without_rules(board, ERROR);
        let mut joined = 0;
        for &layer in &self.layers {
            for item in outlines.on(layer) {
                if !matches!(item, Item::Shape(..) | Item::Text(..) | Item::TextBox(..) | Item::Table(..) | Item::Dimension(..) | Item::Barcode(..)) {
                    continue;
                }
                let drawn = outlines.polygons(item, layer, 0, Fit::Outside).polygons;
                // Copper that joins pads, or belongs to a net, would stand in the way of that net.
                let bounds = Rect::of(drawn.iter().flat_map(|p| p.outline.iter().copied()));
                let has_net = matches!(item, Item::Shape(_, s) if s.net != NetId::NONE);
                if has_net || matches!(item, Item::Shape(Some(f), _) if f.pads.iter().any(|p| p.layers.contains(layer) && bounds.contains(p.position))) {
                    joined += 1;
                    continue;
                }
                for p in drawn {
                    let _ = writeln!(self.out, "    (keepout \"\" (polygon {} 0{}))", layer.name(), Self::points(&closed(&p.outline), Pt::default()));
                }
            }
        }
        if joined > 0 {
            says.push(format!("{joined} drawings of copper that join pads or belong to a net are left out: check the board afterwards"));
        }
        let zones = board.zones.iter().chain(board.footprints.iter().flat_map(|f| &f.zones));
        for z in zones {
            let Some(outline) = z.outline.first() else { continue };
            let outline = closed(&outline.flat(f64::from(ERROR)));
            let windows: String = z.outline[1..].iter().map(|h| format!(" (window (polygon signal 0{}))", Self::points(&closed(&h.flat(f64::from(ERROR))), Pt::default()))).collect();
            let kind = match &z.keepout {
                Some(k) => match (k.tracks, k.vias) {
                    (true, true) => "keepout \"\"".to_owned(),
                    (true, false) => "wire_keepout \"\"".to_owned(),
                    (false, true) => "via_keepout \"\"".to_owned(),
                    (false, false) => continue,
                },
                None if z.teardrop.is_some() || z.net == NetId::NONE => continue,
                None => format!("plane \"{}\"", word(&board.nets[z.net.0 as usize])),
            };
            for layer in self.layers.iter().filter(|l| z.layers.contains(**l)) {
                let _ = writeln!(self.out, "    ({kind} (polygon {} 0{}){windows})", layer.name(), Self::points(&outline, Pt::default()));
            }
        }

        // The sizes that the board offers.
        for &(width, drill) in &self.rules.settings.via_sizes.clone() {
            self.via([0, self.layers.len() - 1], width, drill);
        }
        let usual = self.rules.net_class(NetId::NONE);
        let _ = writeln!(self.out, "    (via)\n    (rule (width {}) (clearance {}))\n  )", um(self.width(&usual)), um(self.clearance));
        Ok(())
    }

    fn width(&self, class: &NetClass) -> Nm {
        class.get(Size::TrackWidth).unwrap_or(200_000).max(self.rules.settings.setup.track_width)
    }

    /// Gives the name of a via, which is known from then on.
    fn via(&mut self, layers: [usize; 2], width: Nm, drill: Nm) -> String {
        let name = via_name(layers, width, drill);
        if width > 0 && drill > 0 && !self.vias.contains_key(&name) {
            let shapes = self.layers[layers[0]..=layers[1]].iter().map(|l| format!(" (shape (circle {} {}))", l.name(), um(width))).collect();
            self.vias.insert(name.clone(), shapes);
        }
        name
    }

    /// All parts, as they lie. Gives the pins of each net.
    fn parts(&mut self) -> HashMap<NetId, Vec<String>> {
        let board = self.board;
        let outlines = Outlines::without_rules(board, ERROR);
        let mut names = HashSet::new();
        let mut pins: HashMap<NetId, Vec<String>> = HashMap::new();
        let (mut placed, mut images) = (String::new(), String::new());
        let is_plain = |t: &str| !t.is_empty() && t.chars().all(|c| c.is_ascii_alphanumeric());
        for (i, f) in board.footprints.iter().enumerate() {
            let at = f.transform.translate;
            let mut all = String::new();
            let own = f.reference();
            let name = if is_plain(own) && !names.contains(own) { own.to_owned() } else { format!("part_{i}") };
            let mut numbers = HashSet::new();
            for (k, pad) in f.pads.iter().enumerate() {
                let mut shapes = String::new();
                for &layer in self.layers.iter().filter(|l| outlines.has_copper(Item::Pad(f, pad), **l)) {
                    let copper = pad.stack.on(layer);
                    if matches!(copper.shape, PadShape::Circle) && copper.offset == Pt::default() {
                        let _ = write!(shapes, " (shape (circle {} {}))", layer.name(), um(copper.size.x));
                        continue;
                    }
                    for p in outlines.polygons(Item::Pad(f, pad), layer, 0, Fit::Outside).polygons {
                        let ring: Ring = p.outline.iter().chain(p.outline.first()).copied().collect();
                        let _ = write!(shapes, " (shape (polygon {} 0{}))", layer.name(), Self::points(&ring, pad.position));
                    }
                }
                if shapes.is_empty() {
                    continue;
                }
                let next = self.stacks.len() + 1;
                let stack = self.stacks.entry(shapes).or_insert_with(|| format!("Pad_{next}")).clone();
                let number = if is_plain(&pad.number) && numbers.insert(pad.number.as_str()) { pad.number.clone() } else { format!("pad_{k}") };
                let _ = write!(all, "      (pin {stack} {number} {} {})\n", um(pad.position.x - at.x), um(at.y - pad.position.y));
                if pad.net != NetId::NONE {
                    pins.entry(pad.net).or_default().push(format!("{name}-{number}"));
                }
            }
            if all.is_empty() {
                continue;
            }
            // The other program would mirror what is on the back. All of it is written as seen from above, so each one counts as in front.
            let _ = writeln!(placed, "    (component image_{i} (place {name} {} {} front 0))", um(at.x), um(-at.y));
            let _ = writeln!(images, "    (image image_{i}\n{all}    )");
            names.insert(name);
        }
        let _ = write!(self.out, "  (placement\n{placed}  )\n  (library\n{images}");
        pins
    }

    fn padstacks(&mut self) {
        self.out.clear();
        for (shapes, name) in self.stacks.iter().map(|(s, n)| (s, n.clone())).chain(self.vias.iter().map(|(n, s)| (s, format!("\"{n}\"")))) {
            let _ = writeln!(self.out, "    (padstack {name}{shapes} (attach off))");
        }
    }

    fn network(&mut self, pins: &HashMap<NetId, Vec<String>>) {
        let board = self.board;
        self.out.push_str("  (network\n");
        let mut classes: BTreeMap<String, (NetId, Vec<String>)> = BTreeMap::new();
        for (i, net) in board.nets.iter().enumerate() {
            let id = NetId(i as u32);
            if id == NetId::NONE || net.is_empty() {
                continue;
            }
            let net = word(net);
            let all: String = pins.get(&id).into_iter().flatten().map(|p| format!(" {p}")).collect();
            let _ = writeln!(self.out, "    (net \"{net}\"{})", if all.is_empty() { String::new() } else { format!(" (pins{all})") });
            classes.entry(self.rules.net_class(id).name.clone()).or_insert((id, Vec::new())).1.push(net);
        }
        for (name, (one, nets)) in classes {
            let class = self.rules.net_class(one);
            let setup = &self.rules.settings.setup;
            let drill = class.get(Size::ViaDrill).unwrap_or(300_000).max(setup.hole_size);
            let width = class.get(Size::ViaDiameter).unwrap_or(600_000).max(setup.via_diameter).max(drill + 2 * setup.annular_width);
            let clearance = class.get(Size::Clearance).unwrap_or(self.clearance).max(setup.clearance);
            let (via, track) = (self.via([0, self.layers.len() - 1], width, drill), self.width(&class));
            let nets: String = nets.iter().map(|n| format!(" \"{n}\"")).collect();
            let _ = writeln!(self.out, "    (class \"{}\"{nets}\n      (circuit (use_via \"{via}\"))\n      (rule (width {}) (clearance {}))\n    )", word(&name), um(track), um(clearance));
        }
        self.out.push_str("  )\n");
    }

    /// What is there already. Locked tracks stay, the others may be laid anew.
    fn wiring(&mut self) {
        let board = self.board;
        self.out.push_str("  (wiring\n");
        let net = |id: NetId| if id == NetId::NONE { String::new() } else { format!(" (net \"{}\")", word(&board.nets[id.0 as usize])) };
        let kind = |locked: bool| if locked { "fix" } else { "route" };
        for t in &board.tracks {
            let line = match t.arc() {
                Some(arc) => ecad_shape::ArcLine::drawn(arc, t.width).points(ERROR),
                None => vec![t.start, t.end],
            };
            let _ = writeln!(self.out, "    (wire (path {} {}{}){} (type {}))", t.layer.name(), um(t.width), Self::points(&line, Pt::default()), net(t.net), kind(t.locked));
        }
        for v in &board.vias {
            let place = |l: Layer| self.layers.iter().position(|o| *o == l);
            let Some(ends) = place(v.top).zip(place(v.bottom)) else { continue };
            let name = self.via([ends.0.min(ends.1), ends.0.max(ends.1)], v.size_on(v.top), v.drill);
            let _ = writeln!(self.out, "    (via \"{name}\" {} {}{} (type {}))", um(v.position.x), um(-v.position.y), net(v.net), kind(v.locked));
        }
        self.out.push_str("  )\n");
    }
}
