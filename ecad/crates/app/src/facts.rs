//! What the side panel says about something on the board.

use ecad_say::{Said, say};
use crate::document::{Document, Goal, Target, layer_in_words, layer_title, track_length};
use crate::cuts;
use crate::keep;
use crate::printed;
use crate::settings::Setting;
use ecad_board::{BarcodeKind, DimensionKind, Layer, LayerSet, NetId, PadKind, PadShape, Text, ViaKind};
use ecad_geom::Nm;
use ecad_scene::{DimensionDrawing, Source};
use std::borrow::Cow;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Unit {
    #[default]
    Millimetre,
    Mil,
    Inch,
}

impl Unit {
    pub const ALL: [Unit; 3] = [Unit::Millimetre, Unit::Mil, Unit::Inch];

    pub fn next(self) -> Unit {
        match self {
            Unit::Millimetre => Unit::Mil,
            Unit::Mil => Unit::Inch,
            Unit::Inch => Unit::Millimetre,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Unit::Millimetre => "mm",
            Unit::Mil => "mil",
            Unit::Inch => "in",
        }
    }

    /// Nanometres in one.
    pub fn size(self) -> f64 {
        match self {
            Unit::Millimetre => 1e6,
            Unit::Mil => 25_400.0,
            Unit::Inch => 25_400_000.0,
        }
    }

    /// A coordinate, always with the same number of digits.
    pub fn place(self, nm: f64) -> String {
        let digits = match self {
            Unit::Millimetre => 3,
            Unit::Mil => 1,
            Unit::Inch => 4,
        };
        format!("{:.digits$}", nm / self.size())
    }

    /// A length, without zeros at the end.
    pub fn length(self, nm: f64) -> String {
        let digits = match self {
            Unit::Millimetre => 4,
            Unit::Mil => 2,
            Unit::Inch => 5,
        };
        let s = format!("{:.digits$}", nm / self.size());
        let s = s.trim_end_matches('0').trim_end_matches('.');
        format!("{} {}", if s == "-0" { "0" } else { s }, self.name())
    }

    pub(crate) fn size_of(self, x: Nm, y: Nm) -> String {
        if x == y {
            return self.length(x as f64);
        }
        self.sides(x, y)
    }

    /// Both sides, also of a square: "36 mm" alone doesn't say that a board is one.
    pub(crate) fn sides(self, x: Nm, y: Nm) -> String {
        let x = self.length(x as f64);
        let x = x.trim_end_matches(self.name()).trim_end();
        format!("{x} × {}", self.length(y as f64))
    }
}

/// Something else to look at.
#[derive(Clone, PartialEq, Debug)]
pub struct Link {
    pub label: Said,
    pub note: Said,
    pub target: Goal,
}

#[derive(Clone, PartialEq, Default, Debug)]
pub struct Facts {
    pub kind: Said,
    pub title: Said,
    pub rows: Vec<(Said, Said)>,
    /// More rows, under names that people chose.
    pub fields: Vec<(Said, Said)>,
    pub links_title: Said,
    pub links: Vec<Link>,
}

impl Document {
    /// The same inside of a sentence.
    pub(crate) fn layer_in_words(&self, l: Layer) -> Said {
        let user = self.board.layers.iter().find(|d| d.layer == l);
        layer_in_words(l, user.and_then(|d| d.user_name.as_deref()))
    }

    /// What a layer is, as the list of layers says it.
    pub fn layer_name(&self, l: Layer) -> Said {
        let user = self.board.layers.iter().find(|d| d.layer == l);
        layer_title(l, user.and_then(|d| d.user_name.as_deref()))
    }

    /// The same, for the window.
    fn layer_said(&self, l: Layer) -> Said {
        self.layer_name(l)
    }

    fn layer_names(&self, set: LayerSet) -> Said {
        Said::join(set.iter().map(|l| self.layer_said(l)), ", ")
    }

    /// A net as people read it.
    pub(crate) fn net_said(&self, n: NetId) -> Said {
        net_words(self.net_name(n))
    }

    /// A few words for the status bar.
    pub fn brief(&self, t: Target) -> String {
        self.in_short(t).into()
    }

    /// The same, for the window.
    pub(crate) fn in_short(&self, t: Target) -> Said {
        let f = self.facts(t, Unit::Millimetre);
        let net = self.net_said(self.net_of(t));
        let has_net = matches!(t, Target::Item(_)) && net != f.title;
        Said::join([f.kind, f.title].into_iter().chain(has_net.then_some(net)), "  ")
    }

    pub fn facts(&self, t: Target, unit: Unit) -> Facts {
        if let Some(pages) = &self.pages {
            return self.page_facts(pages, t, unit);
        }
        match t {
            Target::Part(f) => self.part_facts(f, unit),
            Target::Net(n) => self.net_facts(n, unit),
            Target::Item(i) => {
                let item = *self.item(i);
                let mut facts = self.item_facts(i, item.source, unit);
                if item.net != NetId::NONE {
                    facts.links_title = say!("Net");
                    facts.links.insert(0, self.net_link(item.net));
                }
                facts
            }
        }
    }

    /// A text as it is drawn, on one line.
    fn words(&self, t: &Text) -> Said {
        let text = ecad_scene::shown(&t.text, &self.board, None, &t.layer.name());
        Said::name(text.split_whitespace().collect::<Vec<_>>().join(" "))
    }

    pub(crate) fn net_link(&self, n: NetId) -> Link {
        let target = Goal::Here(Target::Net(n));
        Link { label: self.net_said(n), note: say!("Show all of it"), target }
    }

    fn part_facts(&self, f: u32, unit: Unit) -> Facts {
        let fp = &self.board.footprints[f as usize];
        let kind = if fp.side == Layer::B_CU { say!("Part on the back") } else { say!("Part on the front") };
        let at = fp.transform.translate;
        if let Some(slot) = self.slot(f) {
            let long = (slot.ends[1].vec() - slot.ends[0].vec()).length() + f64::from(slot.width);
            return Facts {
                kind: say!("Slot"),
                title: Said::measure(format!("{} × {}", unit.length((long / 1e3).round() * 1e3), unit.length(slot.width.into()))),
                rows: vec![
                    (say!("Width"), Said::measure(unit.length(slot.width.into()))),
                    (Said::known(cuts::PLATED), Said::known(self.plated(&slot))),
                    (Said::same("X"), Said::measure(unit.length(at.x as f64))),
                    (Said::same("Y"), Said::measure(unit.length(at.y as f64))),
                    (say!("Rotation"), Said::measure(degrees(fp.transform.rotate.0))),
                ],
                ..Facts::default()
            };
        }
        if let Some(l) = self.model3d(f) {
            let [x, y, z] = l.size().map(|v| unit.length((v * 1e2).round() * 1e4));
            return Facts {
                kind: say!("3D model"),
                title: Said::name(fp.value().to_owned()),
                rows: vec![
                    (say!("Size"), Said::measure(format!("{x} × {y} × {z}"))),
                    (say!("Over the board"), Said::measure(unit.length(l.rise * 1e6))),
                    (say!("Rotation X"), Said::measure(degrees(l.turn[0]))),
                    (say!("Rotation Y"), Said::measure(degrees(l.turn[1]))),
                    (Said::same("X"), Said::measure(unit.length(at.x as f64))),
                    (Said::same("Y"), Said::measure(unit.length(at.y as f64))),
                    (say!("Rotation"), Said::measure(degrees(fp.transform.rotate.0))),
                ],
                ..Facts::default()
            };
        }
        let mut rows = vec![
            (say!("Value"), Said::name(fp.value().to_owned())),
            (say!("Footprint"), Said::name(fp.lib_id.clone())),
            (Said::same("X"), Said::measure(unit.length(at.x as f64))),
            (Said::same("Y"), Said::measure(unit.length(at.y as f64))),
            (say!("Rotation"), Said::measure(degrees(fp.transform.rotate.0))),
            (say!("Place"), keep::both(keep::field_of(fp), fp.field(ecad_arrange::distance::FIELD), unit)),
            (Said::known(printed::ROW), printed::words(fp)),
            (say!("Fitted"), if fp.has_attribute("dnp") { say!("no") } else { say!("yes") }),
        ];
        if fp.locked {
            rows.push((say!("Locked"), say!("yes")));
        }
        rows.retain(|r| !r.1.is_empty());
        let links = fp
            .pads
            .iter()
            .enumerate()
            .filter(|(_, p)| !p.number.is_empty())
            .filter_map(|(i, p)| {
                Some(Link {
                    label: Said::name(p.number.clone()),
                    note: seen_from(fp.reference(), self.net_name(p.net), self.pads_on(p.net)),
                    target: Goal::Here(Target::Item(self.pad_item(f, i as u32)?)),
                })
            })
            .collect();
        Facts {
            kind,
            title: Said::name(fp.reference().to_owned()),
            rows,
            links_title: say!("Pads"),
            links,
            ..Facts::default()
        }
    }

    /// What can only be on or off about a thing, and whether it is.
    fn ticks_of(&self, t: Target, unit: Unit) -> Vec<(Said, Said)> {
        let all = self.settings(t).into_iter().filter(|(_, s)| s.is_tick());
        all.map(|(name, s)| {
            let value = self.value_words(&s, &self.setting(t, &s, unit));
            (name, value)
        }).collect()
    }

    /// The pads on a net, with their parts.
    fn pads_on(&self, n: NetId) -> impl Iterator<Item = (String, String)> + '_ {
        self.net_items(n).iter().filter_map(|&i| match self.item(i).source {
            Source::Pad { footprint, pad } => {
                let fp = &self.board.footprints[footprint as usize];
                Some((fp.reference().to_owned(), fp.pads[pad as usize].number.clone()))
            }
            _ => None,
        })
    }

    fn net_facts(&self, n: NetId, unit: Unit) -> Facts {
        let mut links = Vec::new();
        let (mut tracks, mut vias, mut zones) = (0, 0, 0);
        for &i in self.net_items(n) {
            match self.item(i).source {
                Source::Pad { footprint, pad } => {
                    let fp = &self.board.footprints[footprint as usize];
                    links.push(Link {
                        label: Said::name(format!("{}  {}", fp.reference(), fp.pads[pad as usize].number)),
                        note: Said::name(fp.value().to_owned()),
                        target: Goal::Here(Target::Item(i)),
                    });
                }
                Source::Track(_) => tracks += 1,
                Source::Via(_) => vias += 1,
                Source::Zone(_) | Source::FootprintZone { .. } => zones += 1,
                _ => {}
            }
        }
        let mut rows = vec![(say!("Pads"), Said::measure(links.len().to_string()))];
        let open = self.loose.as_ref().map_or(0, |l| l.count_of(n));
        rows.extend((open > 0).then(|| (say!("Still to connect"), Said::measure(open.to_string()))));
        if tracks > 0 {
            rows.push((say!("Track length"), Said::measure(unit.length(self.net_length(n).round()))));
            rows.push((say!("Tracks"), Said::measure(tracks.to_string())));
        }
        rows.extend((vias > 0).then(|| (say!("Vias"), Said::measure(vias.to_string()))));
        rows.extend((zones > 0).then(|| (say!("Copper areas"), Said::measure(zones.to_string()))));
        Facts {
            kind: say!("Net"),
            title: self.net_said(n),
            rows,
            links_title: say!("Pads"),
            links,
            ..Facts::default()
        }
    }

    fn item_facts(&self, item: u32, source: Source, unit: Unit) -> Facts {
        let board = &self.board;
        let part = |f: u32| {
            let fp = &board.footprints[f as usize];
            (
                fp,
                vec![Link {
                    label: Said::name(fp.reference().to_owned()),
                    note: Said::name(fp.value().to_owned()),
                    target: Goal::Here(Target::Part(f)),
                }],
            )
        };
        let text_rows = |t: &Text| {
            vec![(say!("Layer"), self.layer_said(t.layer)), (say!("Size"), Said::measure(unit.size_of(t.size.x, t.size.y)))]
        };
        match source {
            Source::Track(i) => {
                let t = &board.tracks[i as usize];
                Facts {
                    kind: if t.mid.is_some() { say!("Track arc") } else { say!("Track") },
                    title: self.layer_said(t.layer),
                    rows: vec![
                        (say!("Width"), Said::measure(unit.length(t.width as f64))),
                        (say!("Length"), Said::measure(unit.length(track_length(t).round()))),
                    ],
                    fields: self.ticks_of(Target::Item(item), unit),
                    ..Facts::default()
                }
            }
            Source::Via(i) => {
                let v = &board.vias[i as usize];
                let kind = match v.kind {
                    ViaKind::Through => say!("Via"),
                    ViaKind::Blind => say!("Blind via"),
                    ViaKind::Buried => say!("Buried via"),
                    ViaKind::Micro => say!("Micro via"),
                };
                let span = say!("{} to {}", self.layer_said(v.top), self.layer_said(v.bottom));
                Facts {
                    kind,
                    title: span,
                    rows: vec![
                        (say!("Diameter"), Said::measure(unit.length(v.size_on(v.top) as f64))),
                        (say!("Hole"), Said::measure(unit.length(v.drill as f64))),
                        (Said::same("X"), Said::measure(unit.length(v.position.x as f64))),
                        (Said::same("Y"), Said::measure(unit.length(v.position.y as f64))),
                    ],
                    fields: self.ticks_of(Target::Item(item), unit),
                    ..Facts::default()
                }
            }
            Source::Pad { footprint, pad } => {
                let (fp, links) = part(footprint);
                let p = &fp.pads[pad as usize];
                let side = if fp.side == Layer::B_CU { Layer::B_CU } else { Layer::F_CU };
                let copper = p.stack.on(side);
                let shape = match copper.shape {
                    PadShape::Circle => say!("circle"),
                    PadShape::Oval => say!("oval"),
                    PadShape::Rect => say!("rectangle"),
                    PadShape::RoundRect { .. } => say!("rounded rectangle"),
                    PadShape::ChamferedRect { .. } => say!("rectangle with cut corners"),
                    PadShape::Trapezoid { .. } => say!("trapezoid"),
                    PadShape::Custom { .. } => say!("custom"),
                };
                let size = Said::measure(unit.size_of(copper.size.x, copper.size.y));
                let mut rows = vec![(say!("Size"), size), (say!("Shape"), shape)];
                if let Some(d) = p.drill {
                    let size = if d.slot {
                        unit.size_of(d.size.x, d.size.y)
                    } else {
                        unit.length(d.size.x as f64)
                    };
                    rows.push((say!("Hole"), Said::measure(size)));
                }
                Facts {
                    kind: match p.kind {
                        PadKind::Mechanical => say!("Hole"),
                        _ => say!("Pad"),
                    },
                    title: Said::name(format!("{} {}", fp.reference(), p.number).trim().to_owned()),
                    rows,
                    fields: self.ticks_of(Target::Item(item), unit),
                    links_title: say!("Part"),
                    links,
                    ..Facts::default()
                }
            }
            Source::Zone(i) if board.zones[i as usize].keepout.is_some() => {
                let z = &board.zones[i as usize];
                let (kind, title) = ecad_flex::heading(&z.name).map(|(kind, title)| (Said::known(kind), Said::name(title))).unwrap_or_else(|| {
                    let kind = say!("Keep-out area");
                    (kind.clone(), if z.name.is_empty() { kind } else { Said::name(z.name.clone()) })
                });
                Facts {
                    kind,
                    title,
                    fields: self.ticks_of(Target::Item(item), unit),
                    ..Facts::default()
                }
            }
            Source::Zone(i) => {
                let z = &board.zones[i as usize];
                let ticks = self.ticks_of(Target::Item(item), unit);
                let layers = (say!("Layers"), self.layer_names(z.layers));
                let net = match z.net {
                    NetId::NONE => Said::known(crate::settings::NO_NET),
                    net => self.net_said(net),
                };
                Facts {
                    kind: say!("Copper area"),
                    title: if z.name.is_empty() {
                        last_name(&net)
                    } else {
                        Said::name(z.name.clone())
                    },
                    rows: [
                        (say!("Net"), net),
                        (say!("Priority"), Said::measure(z.priority.to_string())),
                        (say!("Clearance"), Said::measure(unit.length(z.clearance as f64))),
                        (say!("Thinnest part"), Said::measure(unit.length(z.min_thickness as f64))),
                    ]
                    .into_iter()
                    .chain(ticks.is_empty().then_some(layers))
                    .collect(),
                    fields: ticks,
                    ..Facts::default()
                }
            }
            Source::Shape(i) => {
                let s = &board.shapes[i as usize];
                Facts {
                    kind: say!("Drawing"),
                    title: self.layer_names(s.layers),
                    rows: vec![(say!("Line width"), unit.length(s.width as f64).into())],
                    ..Facts::default()
                }
            }
            Source::Text(i) => {
                let t = &board.texts[i as usize];
                Facts {
                    kind: say!("Text"),
                    title: self.words(t),
                    rows: text_rows(t),
                    ..Facts::default()
                }
            }
            Source::TextBox(i) => {
                let t = &board.text_boxes[i as usize].text;
                Facts {
                    kind: say!("Text box"),
                    title: self.words(t),
                    rows: text_rows(t),
                    ..Facts::default()
                }
            }
            Source::Table(i) => {
                let t = &board.tables[i as usize];
                let rows = t.cells.len() / t.columns.max(1);
                Facts {
                    kind: say!("Table"),
                    title: Said::measure(format!("{} × {rows}", t.columns)),
                    rows: vec![(say!("Layer"), self.layer_said(t.layer))],
                    ..Facts::default()
                }
            }
            Source::Node(_) | Source::Pin { .. } | Source::Frame(_) => Facts::default(),
            Source::Target(i) => {
                let t = &board.targets[i as usize];
                Facts {
                    kind: say!("Alignment target"),
                    title: self.layer_said(t.layer),
                    rows: vec![(say!("Size"), unit.length(t.size as f64).into())],
                    ..Facts::default()
                }
            }
            Source::Barcode(i) => {
                let b = &board.barcodes[i as usize];
                let kind = match b.kind {
                    BarcodeKind::Code39 => say!("Code 39"),
                    BarcodeKind::Code128 => say!("Code 128"),
                    BarcodeKind::Qr(_) => Said::same("QR"),
                    BarcodeKind::MicroQr(_) => say!("Micro QR"),
                    BarcodeKind::DataMatrix => say!("Data Matrix"),
                };
                let size =
                    format!("{} × {}", unit.length(b.size.x as f64), unit.length(b.size.y as f64));
                Facts {
                    kind: say!("Barcode"),
                    title: self.words(&b.text),
                    rows: vec![
                        (say!("Kind"), kind),
                        (say!("Size"), Said::measure(size)),
                        (say!("Layer"), self.layer_said(b.layer)),
                    ],
                    ..Facts::default()
                }
            }
            Source::Dimension(i) => {
                let d = &board.dimensions[i as usize];
                let is_note = matches!(d.kind, DimensionKind::Leader { .. });
                let mut rows = vec![(say!("Layer"), self.layer_said(d.text.layer))];
                if d.kind != DimensionKind::Center {
                    rows.push((say!("Letters"), Said::measure(unit.size_of(d.text.size.x, d.text.size.y))));
                }
                if !is_note && d.kind != DimensionKind::Center {
                    let now = |s: Setting| Said::known(self.setting(Target::Item(item), &s, unit));
                    rows.push((say!("Units"), now(Setting::Units)));
                    rows.push((say!("Digits"), now(Setting::Digits)));
                    rows.push((say!("Before it"), now(Setting::Before)));
                    rows.push((say!("After it"), now(Setting::After)));
                }
                Facts {
                    kind: if is_note { say!("Note") } else { say!("Size") },
                    title: match d.kind {
                        DimensionKind::Center => say!("Middle"),
                        _ => Said::name(DimensionDrawing::new(d, str::to_owned).text.text),
                    },
                    rows,
                    ..Facts::default()
                }
            }
            Source::FootprintShape { footprint, .. }
            | Source::FootprintText { footprint, .. }
            | Source::FootprintZone { footprint, .. }
            | Source::FootprintTextBox { footprint, .. }
            | Source::FootprintTable { footprint, .. }
            | Source::FootprintDimension { footprint, .. }
            | Source::FootprintBarcode { footprint, .. } => {
                let (fp, links) = part(footprint);
                Facts {
                    kind: say!("Part of"),
                    title: Said::name(fp.reference().to_owned()),
                    links_title: say!("Part"),
                    links,
                    ..Facts::default()
                }
            }
        }
    }
}

/// A net as people read it. Files give nets that nobody named a name made of one of their pins, such
/// as `Net-(D1-A)`, which reads as "D1 pin A" here, and pins without a wire a long one of their own. The
/// "/" that stands before a name of the first sheet is on no label, so it is left out.
pub(crate) fn connected(net: &str) -> Cow<'_, str> {
    match net_words(net) {
        said if said == net => net.into(),
        said => String::from(said).into(),
    }
}

/// The same, for the window.
pub(crate) fn net_words(net: &str) -> Said {
    if net.starts_with("unconnected-(") {
        return say!("not connected");
    }
    let own = net.rsplit_once("Net-(").and_then(|(_, n)| n.strip_suffix(')'));
    let Some((part, pin)) = own.and_then(|n| n.split_once('-')) else {
        let own = net.strip_prefix('/').unwrap_or(net);
        return Said::name(ecad_schematic::unescape(own));
    };
    let pin = ecad_schematic::unescape(pin);
    let (name, pad) = match pin.rsplit_once("-Pad") {
        Some((name, pad)) => (name, Some(pad)),
        None => (pin.as_str(), None),
    };
    let bare = name.strip_prefix("Pin_").or(name.strip_prefix("Pad"));
    let name = bare.filter(|n| !n.is_empty()).unwrap_or(name);
    match pad {
        Some(pad) => say!("{part} pin {name} ({pad})"),
        None => say!("{part} pin {name}"),
    }
}

/// What a pin of the part `own` is joined to. A net that has its name from this very part says nothing
/// there, so the other end is named instead. `all` are the pins on the net, with their parts.
pub(crate) fn seen_from(own: &str, net: &str, all: impl Iterator<Item = (String, String)>) -> Said {
    let is_own = net.rsplit_once("Net-(").is_some_and(|(_, n)| {
        n.strip_prefix(own).is_some_and(|rest| rest.starts_with('-'))
    });
    if !is_own {
        return net_words(net);
    }
    let mut others: Vec<_> = all.filter(|p| p.0 != own && !p.0.starts_with('#')).collect();
    others.sort_by(|a, b| ecad_schematic::natural_order(&a.0, &b.0));
    match &others[..] {
        [] => net_words(net),
        [(part, pin)] => say!("{part} pin {pin}"),
        [(part, pin), more @ ..] => say!("{part} pin {pin} and {} more", more.len()),
    }
}

/// A net on a sheet below, without the names of the sheets.
fn last_name(net: &Said) -> Said {
    match net.english().rsplit_once('/') {
        Some((_, own)) => Said::name(own.to_owned()),
        None => net.clone(),
    }
}

pub(crate) fn degrees(a: f64) -> String {
    let s = format!("{:.2}", a.rem_euclid(360.0));
    format!("{}°", s.trim_end_matches('0').trim_end_matches('.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nets_that_nobody_named_read_as_their_pin() {
        let shown = [
            ("Net-(D1-A)", "D1 pin A"),
            ("Net-(J1-Pin_1)", "J1 pin 1"),
            ("/power/Net-(R3-Pad2)", "R3 pin 2"),
            ("Net-(U1-VDD-Pad3)", "U1 pin VDD (3)"),
            ("Net-(U2-RX{slash}TX)", "U2 pin RX/TX"),
            ("unconnected-(U1-NC-Pad4)", "not connected"),
            ("/USB_D+", "USB_D+"),
            ("/power/VREF", "power/VREF"),
            ("", ""),
        ];
        for (name, words) in shown {
            assert_eq!(connected(name), words);
        }
    }

    #[test]
    fn a_net_named_after_the_part_itself_tells_the_other_end() {
        let pins = |all: &[(&str, &str)]| {
            all.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect::<Vec<_>>().into_iter()
        };
        let two = [("R8", "1"), ("D10", "K"), ("D9", "K")];
        assert_eq!(seen_from("R8", "Net-(R8-Pad1)", pins(&two)), "D9 pin K and 1 more");
        assert_eq!(seen_from("R8", "Net-(R8-Pad1)", pins(&two[..2])), "D10 pin K");
        assert_eq!(seen_from("D9", "Net-(R8-Pad1)", pins(&two)), "R8 pin 1");
        assert_eq!(seen_from("R8", "GND", pins(&two)), "GND");
        assert_eq!(seen_from("R8", "Net-(R8-Pad1)", pins(&two[..1])), "R8 pin 1");
    }

    #[test]
    fn lengths_are_short_and_exact() {
        assert_eq!(Unit::Millimetre.length(250_000.0), "0.25 mm");
        assert_eq!(Unit::Millimetre.length(12_000_000.0), "12 mm");
        assert_eq!(Unit::Mil.length(254_000.0), "10 mil");
        assert_eq!(Unit::Inch.length(2_540_000.0), "0.1 in");
        assert_eq!(Unit::Millimetre.length(-1.0), "0 mm");
        assert_eq!(Unit::Millimetre.size_of(1_000_000, 500_000), "1 × 0.5 mm");
        assert_eq!(Unit::Millimetre.size_of(1_000_000, 1_000_000), "1 mm");
        assert_eq!(Unit::Millimetre.sides(36_000_000, 36_000_000), "36 × 36 mm");
        assert_eq!(degrees(-90.0), "270°");
    }
}
