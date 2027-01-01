//! What can be changed about a thing by typing or choosing, and how that changes the file.

use crate::document::{Document, LayerRow, Target};
use crate::facts::Unit;
use crate::cuts;
use crate::keep;
use crate::measure;
use crate::pages::{Owner, Pages, What};
use crate::drops;
use crate::printed;
use ecad_say::{Said, say, word};
use ecad_arrange::{FIELD, names};
use ecad_board::{DimensionKind, EditError, Footprint, Keepout, Layer, NetId, Text, Units, Zone};
use ecad_draft::Slot;
use ecad_edit::values::{format_angle, quoted, set_value};
use ecad_geom::{Angle, Nm, Pt, format_mm, pt};
use ecad_scene::{Source, Surface};
use ecad_schematic::{DrawingKind, LabelKind, Power, Shape, TextStyle, Vary, unescape};
use ecad_sexpr::markup::escape_net_name;
use ecad_sexpr::{Doc, NodeId};
use std::collections::HashSet;

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Setting {
    Reference,
    Value,
    /// Another field of a symbol, by its name.
    Field(String),
    /// The words of a text or label.
    Words,
    SheetName,
    /// The number of a sheet. Others make room.
    Page,
    X,
    Y,
    Angle,
    /// How far a 3D model without a part stands over the board, and how it is turned around x and y.
    Rise,
    TurnX,
    TurnY,
    Width,
    /// Of letters.
    Size,
    Diameter,
    Hole,
    Net,
    Priority,
    Clearance,
    Thinnest,
    Layer,
    /// Of a label with an arrow.
    Shape,
    Fitted,
    InPartsList,
    OnBoard,
    /// Whether tracks get wider at a pad or via.
    Teardrop,
    /// Whether a track ends square.
    SquareEnds,
    /// Where a person wants a part.
    Place,
    /// Whether the name of a part is on the board.
    Printed,
    /// Of an area.
    AreaName,
    /// Whether an area is on this layer.
    OnLayer(Layer),
    /// Whether a keep-out area forbids this. The word of the file.
    Forbids(&'static str),
    /// What a size on the board is written in.
    Units,
    Digits,
    /// Words before and after the number of a size.
    Before,
    After,
}

/// How a setting is changed.
#[derive(Clone, PartialEq, Debug)]
pub enum Control {
    Type,
    /// Text that can have several lines.
    TypeLines,
    Toggle,
    Choose(Vec<String>),
}

const SHAPES: [(Shape, &str, &str); 5] = [
    (Shape::Input, word!("input"), "input"),
    (Shape::Output, word!("output"), "output"),
    (Shape::Bidirectional, word!("both ways"), "bidirectional"),
    (Shape::TriState, word!("three states"), "tri_state"),
    (Shape::Passive, word!("passive"), "passive"),
];

/// What a keep-out area can forbid: how people call it, and the file.
pub(crate) const FORBIDS: [(&str, &str); 5] = [
    (word!("No tracks"), "tracks"),
    (word!("No vias"), "vias"),
    (word!("No copper areas"), "copperpour"),
    (word!("No pads"), "pads"),
    (word!("No parts"), "footprints"),
];

/// Units of a size, with their number in the file.
pub(crate) const UNITS: [(Units, &str, &str); 3] =
    [(Units::Mm, "mm", "2"), (Units::Mils, "mil", "1"), (Units::Inch, "inch", "0")];

fn forbids(k: &Keepout, what: &str) -> bool {
    match what {
        "tracks" => k.tracks,
        "vias" => k.vias,
        "copperpour" => k.copper,
        "pads" => k.pads,
        _ => k.footprints,
    }
}

/// How people call a shape.
pub(crate) fn shape_name(s: Shape) -> &'static str {
    SHAPES.iter().find(|n| n.0 == s).map_or("", |n| n.1)
}

impl Setting {
    /// What a change of it is called, also for undo.
    pub(crate) fn says(&self) -> Said {
        match self {
            Setting::Reference => say!("Change the name"),
            Setting::Value => say!("Change the value"),
            Setting::Field(name) => say!("Change the field {name}"),
            Setting::Words => say!("Change the text"),
            Setting::SheetName => say!("Change the name of the sheet"),
            Setting::Page => say!("Change the page number"),
            Setting::X | Setting::Y => say!("Change the position"),
            Setting::Angle | Setting::TurnX | Setting::TurnY => say!("Change the rotation"),
            Setting::Rise => say!("Change the height"),
            Setting::Width => say!("Change the width"),
            Setting::Size => say!("Change the size"),
            Setting::Diameter => say!("Change the diameter"),
            Setting::Hole => say!("Change the hole"),
            Setting::Net => say!("Change the net"),
            Setting::Priority => say!("Change the priority"),
            Setting::Clearance => say!("Change the clearance"),
            Setting::Thinnest => say!("Change the thinnest part"),
            Setting::Layer => say!("Change the layer"),
            Setting::Shape => say!("Change the shape"),
            Setting::Fitted | Setting::InPartsList | Setting::OnBoard => say!("Change what it is used for"),
            Setting::Place => say!("Change the place"),
            Setting::Teardrop => say!("Change the teardrops"),
            Setting::SquareEnds => say!("Change the ends of the track"),
            Setting::Printed => say!("Change the printed name"),
            Setting::AreaName => say!("Change the name of the area"),
            Setting::OnLayer(_) => say!("Change the layers"),
            Setting::Forbids(_) => say!("Change the keep-out"),
            Setting::Units => say!("Change the units"),
            Setting::Digits => say!("Change the digits"),
            Setting::Before | Setting::After => say!("Change the text"),
        }
    }

    /// Whether it changes where something is or how large, which locked things do not allow.
    fn shifts(&self) -> bool {
        use Setting::*;
        matches!(self, X | Y | Angle | Width | Size | Diameter | Hole | Layer)
    }
}

/// Where the row of a setting is in the side panel. The title is a row without a name.
type Rows = Vec<(Said, Setting)>;

const TITLE: &str = "";
pub(crate) const NO_NET: &str = word!("no net");

fn rows<const N: usize>(all: [(&str, Setting); N]) -> Rows {
    all.into_iter().map(|(name, s)| (Said::known(name.to_owned()), s)).collect()
}

impl Setting {
    /// Whether it can only be on or off.
    pub(crate) fn is_tick(&self) -> bool {
        use Setting::*;
        matches!(self, Fitted | InPartsList | OnBoard | Teardrop | SquareEnds | OnLayer(_) | Forbids(_))
    }
}

impl Document {
    /// What can be changed about one thing, by the names of the rows in the side panel.
    pub fn settings(&self, t: Target) -> Rows {
        use Setting::*;
        if let Some(pages) = &self.pages {
            return self.page_settings(pages, t);
        }
        match t {
            Target::Net(_) => Vec::new(),
            Target::Part(f) if self.slot(f).is_some() => {
                rows([(word!("Width"), Width), (cuts::PLATED, Net), ("X", X), ("Y", Y), (word!("Rotation"), Angle)])
            }
            Target::Part(f) if self.model3d(f).is_some() => rows([
                (word!("Over the board"), Rise),
                (word!("Rotation X"), TurnX),
                (word!("Rotation Y"), TurnY),
                ("X", X),
                ("Y", Y),
                (word!("Rotation"), Angle),
            ]),
            Target::Part(_) => rows([
                (TITLE, Reference),
                (word!("Value"), Value),
                (word!("Footprint"), Field("Footprint".to_owned())),
                ("X", X),
                ("Y", Y),
                (word!("Rotation"), Angle),
                (word!("Place"), Place),
                (printed::ROW, Printed),
                (word!("Fitted"), Fitted),
            ]),
            Target::Item(i) => match self.item(i).source {
                Source::Track(_) => {
                    let mut all = rows([(TITLE, Layer), (word!("Width"), Width)]);
                    let ends = self.has_square_ends(self.node(t));
                    all.extend(ends.map(|_| (Said::known(cuts::ENDS), SquareEnds)));
                    all
                }
                source @ Source::Via(_) => {
                    let mut all = rows([(word!("Diameter"), Diameter), (word!("Hole"), Hole), ("X", X), ("Y", Y)]);
                    all.extend(self.has_drops(source).then(|| (Said::known(drops::ROW), Teardrop)));
                    all
                }
                source @ Source::Pad { .. } if self.has_drops(source) => rows([(drops::ROW, Teardrop)]),
                Source::Shape(_) => rows([(TITLE, Layer), (word!("Line width"), Width)]),
                Source::Text(_) | Source::TextBox(_) => {
                    rows([(TITLE, Words), (word!("Layer"), Layer), (word!("Size"), Size)])
                }
                Source::Barcode(_) => rows([(TITLE, Words), (word!("Layer"), Layer)]),
                Source::Zone(i) => {
                    let z = &self.board.zones[i as usize];
                    let mut all = match z.keepout {
                        Some(_) => {
                            let mut all = rows([(TITLE, AreaName)]);
                            all.extend(FORBIDS.map(|(name, word)| (Said::known(name), Forbids(word))));
                            all
                        }
                        None => rows([
                            (word!("Net"), Net),
                            (word!("Priority"), Priority),
                            (word!("Clearance"), Clearance),
                            (word!("Thinnest part"), Thinnest),
                        ]),
                    };
                    all.extend(self.area_layers(z).map(|l| (self.layer_tick(l), OnLayer(l))));
                    all
                }
                Source::Dimension(i) => match self.board.dimensions[i as usize].kind {
                    DimensionKind::Leader { .. } => {
                        rows([(TITLE, Words), (word!("Layer"), Layer), (word!("Letters"), Size)])
                    }
                    DimensionKind::Center => rows([(word!("Layer"), Layer)]),
                    _ => rows([
                        (word!("Layer"), Layer),
                        (word!("Letters"), Size),
                        (word!("Units"), Units),
                        (word!("Digits"), Digits),
                        (word!("Before it"), Before),
                        (word!("After it"), After),
                    ]),
                },
                _ => Vec::new(),
            },
        }
    }

    /// The layers that an area may be on. Those on layers without copper stay there.
    pub(crate) fn area_layers(&self, z: &Zone) -> impl Iterator<Item = Layer> + '_ {
        let is_copper = z.layers.iter().all(Layer::is_copper) && z.teardrop.is_none();
        let all = self.board.layers.iter().map(|d| d.layer);
        all.filter(move |l| is_copper && l.is_copper())
    }

    pub(crate) fn layer_tick(&self, l: Layer) -> Said {
        say!("On {}", self.layer_name(l))
    }

    fn page_settings(&self, pages: &Pages, t: Target) -> Rows {
        use Setting::*;
        let page = pages.page();
        match self.meant(pages, t) {
            Meant::Whole(Owner::Symbol(i)) => {
                let s = &page.symbols[i as usize];
                if page.lib(s).is_some_and(|l| l.power != Power::No) {
                    return rows([(TITLE, Value), (word!("Value"), Value)]);
                }
                let mut all = rows([
                    (TITLE, Reference),
                    (word!("Value"), Value),
                    ("X", X),
                    ("Y", Y),
                    (word!("Place"), Place),
                    (printed::ROW, Printed),
                    (word!("Fitted"), Fitted),
                    (word!("In the parts list"), InPartsList),
                    (word!("On the board"), OnBoard),
                ]);
                let has_row = |name: &str| ["Reference", "Value", FIELD, names::FIELD].contains(&name);
                let own = s.fields.iter().filter(|f| !has_row(&f.name));
                all.extend(own.map(|f| (Said::name(f.name.clone()), Field(f.name.clone()))));
                all
            }
            Meant::Whole(Owner::Sheet(_)) => rows([(TITLE, SheetName), (word!("Page"), Page)]),
            Meant::Whole(Owner::Label(i)) => match page.labels[i as usize].kind {
                LabelKind::Local => rows([(TITLE, Words)]),
                _ => rows([(TITLE, Words), (word!("Shape"), Shape)]),
            },
            Meant::Whole(Owner::Directive(i)) => {
                let all = &page.directives[i as usize].fields;
                all.iter().map(|f| (Said::name(f.name.clone()), Field(f.name.clone()))).collect()
            }
            Meant::Field(o, name) => match (o, &*name) {
                (Owner::Symbol(_), "Reference") => rows([(TITLE, Reference)]),
                (Owner::Symbol(_), "Value") => rows([(TITLE, Value)]),
                (Owner::Sheet(_), "Sheetname" | "Sheet name") => rows([(TITLE, SheetName)]),
                (Owner::Sheet(_), "Sheetfile" | "Sheet file") => Vec::new(),
                _ => vec![(Said::default(), Field(name))],
            },
            Meant::SheetPin(..) => rows([(TITLE, Words), (word!("Shape"), Shape)]),
            Meant::Note(_) => rows([(TITLE, Words), (word!("Size"), Size)]),
            Meant::Other => Vec::new(),
        }
    }

    /// A value that can be chosen, for the eye. Inside it stays as it is in English.
    pub(crate) fn value_words(&self, s: &Setting, text: &str) -> Said {
        match s {
            Setting::Layer => self.layers.iter().map(LayerRow::title).find(|t| *t == *text).unwrap_or_else(|| Said::name(text.to_owned())),
            _ => Said::known(text.to_owned()),
        }
    }

    /// The nets of a board, those with the most pads first.
    fn nets_by_size(&self) -> Vec<String> {
        let mut count = vec![0; self.board.nets.len()];
        for pad in self.board.footprints.iter().flat_map(|f| &f.pads) {
            if let Some(n) = count.get_mut(pad.net.0 as usize) {
                *n += 1;
            }
        }
        let mut nets: Vec<usize> = (1..count.len()).collect();
        nets.sort_by_key(|&i| std::cmp::Reverse(count[i]));
        let names = nets.into_iter().map(|i| self.net_name(NetId(i as u32)).to_owned());
        let names = names.filter(|n| !n.is_empty());
        names.chain([NO_NET.to_owned()]).collect()
    }

    pub fn control(&self, s: &Setting) -> Control {
        match s {
            s if s.is_tick() => Control::Toggle,
            Setting::Shape => Control::Choose(SHAPES.iter().map(|n| n.1.to_owned()).collect()),
            Setting::Layer => {
                let on_copper = |t: &Target| match *t {
                    Target::Item(i) => matches!(self.item(i).source, Source::Track(_)),
                    _ => false,
                };
                let copper = self.selection.iter().any(on_copper);
                let all = self.layers.iter().filter(|r| r.layer().is_some());
                let all = all.filter(|r| !copper || r.is_copper());
                Control::Choose(all.map(|r| r.title().english().to_owned()).collect())
            }
            Setting::Net => Control::Choose(self.nets_by_size()),
            Setting::Units => Control::Choose(UNITS.map(|u| u.1.to_owned()).to_vec()),
            Setting::Digits => Control::Choose((0..=5).map(|d| d.to_string()).collect()),
            Setting::Place => Control::Choose(keep::choices(!self.is_schematic())),
            Setting::Printed => Control::Choose(printed::CHOICES.map(str::to_owned).to_vec()),
            Setting::Words => {
                let is_long = |t: &Target| match (&self.pages, *t) {
                    (Some(p), t) => matches!(self.meant(p, t), Meant::Note(_)),
                    (None, Target::Item(i)) => {
                        matches!(self.item(i).source, Source::Text(_) | Source::TextBox(_))
                    }
                    _ => false,
                };
                match self.selection.iter().all(is_long) {
                    true => Control::TypeLines,
                    false => Control::Type,
                }
            }
            _ => Control::Type,
        }
    }

    /// What a setting is now, as one would type it.
    pub fn setting(&self, t: Target, s: &Setting, unit: Unit) -> String {
        match &self.pages {
            Some(pages) => self.page_setting(pages, t, s, unit),
            None => self.board_setting(t, s, unit),
        }
        .unwrap_or_default()
    }

    fn board_setting(&self, t: Target, s: &Setting, unit: Unit) -> Option<String> {
        let b = &self.board;
        let length = |v: Nm| Some(unit.length(v as f64));
        let place = |p: Pt| length(if *s == Setting::X { p.x } else { p.y });
        let i = match t {
            Target::Net(_) => return None,
            Target::Part(f) => {
                let f = &b.footprints[f as usize];
                return match s {
                    Setting::Reference => Some(f.reference().to_owned()),
                    Setting::Value => Some(f.value().to_owned()),
                    Setting::Field(_) => Some(f.lib_id.clone()),
                    Setting::X | Setting::Y => place(f.transform.translate),
                    Setting::Angle => Some(format_angle(f.transform.rotate)),
                    Setting::Rise => length((ecad_space::Loose::of(b, f)?.rise * 1e6).round() as Nm),
                    Setting::TurnX => Some(format_angle(Angle(ecad_space::Loose::of(b, f)?.turn[0]))),
                    Setting::TurnY => Some(format_angle(Angle(ecad_space::Loose::of(b, f)?.turn[1]))),
                    Setting::Width => length(Slot::of(b, f)?.width),
                    Setting::Net => Some(self.plated(&Slot::of(b, f)?)),
                    Setting::Place => Some(keep::field_of(f).to_owned()),
                    Setting::Printed => Some(printed::choice_of(f.field(names::FIELD)).to_owned()),
                    Setting::Fitted => {
                        Some(if f.has_attribute("dnp") { "no" } else { "yes" }.to_owned())
                    }
                    _ => None,
                };
            }
            Target::Item(i) => i,
        };
        let source = self.item(i).source;
        if *s == Setting::Teardrop {
            let is_on = ecad_teardrop::switch::is_on(&b.doc, self.node(t));
            return Some(if is_on { "yes" } else { "no" }.to_owned());
        }
        if *s == Setting::SquareEnds {
            return Some(if self.has_square_ends(self.node(t))? { "yes" } else { "no" }.to_owned());
        }
        let words = |t: &Text| match s {
            Setting::Words => Some(t.text.clone()),
            Setting::Size => Some(unit.size_of(t.size.x, t.size.y)),
            _ => Some(self.layer_name(t.layer).english().to_owned()),
        };
        match source {
            Source::Track(i) => {
                let t = &b.tracks[i as usize];
                if *s == Setting::Width { length(t.width) } else { Some(self.layer_name(t.layer).english().to_owned()) }
            }
            Source::Via(i) => {
                let v = &b.vias[i as usize];
                match s {
                    Setting::Diameter => length(v.size_on(v.top)),
                    Setting::Hole => length(v.drill),
                    _ => place(v.position),
                }
            }
            Source::Shape(i) => {
                let shape = &b.shapes[i as usize];
                match s {
                    Setting::Width => length(shape.width),
                    _ => shape.layers.iter().next().map(|l| self.layer_name(l).english().to_owned()),
                }
            }
            Source::Text(i) => words(&b.texts[i as usize]),
            Source::TextBox(i) => words(&b.text_boxes[i as usize].text),
            Source::Barcode(i) => {
                let c = &b.barcodes[i as usize];
                match s {
                    Setting::Words => Some(c.text.text.clone()),
                    _ => Some(self.layer_name(c.layer).english().to_owned()),
                }
            }
            Source::Dimension(i) => {
                let d = &b.dimensions[i as usize];
                match s {
                    Setting::Words => Some(d.format.instead.clone().unwrap_or_default()),
                    Setting::Size | Setting::Layer => words(&d.text),
                    Setting::Units => {
                        UNITS.iter().find(|u| u.0 == d.format.units).map(|u| u.1.to_owned())
                    }
                    Setting::Digits => Some(d.format.precision.to_string()),
                    Setting::Before => Some(d.format.prefix.clone()),
                    Setting::After => Some(d.format.suffix.clone()),
                    _ => None,
                }
            }
            Source::Zone(i) => {
                let z = &b.zones[i as usize];
                let yes = |on: bool| Some(if on { "yes" } else { "no" }.to_owned());
                match s {
                    Setting::AreaName => Some(z.name.clone()),
                    Setting::OnLayer(l) => yes(z.layers.contains(*l)),
                    Setting::Forbids(what) => yes(forbids(&z.keepout?, what)),
                    Setting::Net if z.net == NetId::NONE => Some(NO_NET.to_owned()),
                    Setting::Net => Some(self.net_name(z.net).to_owned()),
                    Setting::Priority => Some(z.priority.to_string()),
                    Setting::Clearance => length(z.clearance),
                    _ => length(z.min_thickness),
                }
            }
            _ => None,
        }
    }

    fn page_setting(&self, pages: &Pages, t: Target, s: &Setting, unit: Unit) -> Option<String> {
        let page = pages.page();
        let yes = |on: bool| Some(if on { "yes" } else { "no" }.to_owned());
        let field = |o: Owner, name: &str| {
            let found = pages.parts_of(o).1.iter().find(|f| f.name == name)?;
            Some(unescape(&found.value))
        };
        let own = |o: Owner| match (o, s) {
            (Owner::Symbol(i), Setting::Reference) => Some(pages.part(i).reference.clone()),
            (Owner::Symbol(i), _) => {
                let symbol = pages.symbol(i);
                match s {
                    Setting::Value => field(o, "Value"),
                    Setting::Field(name) => field(o, name),
                    Setting::Place => field(o, FIELD),
                    Setting::Printed => Some(printed::choice_of(symbol.field(names::FIELD)).to_owned()),
                    Setting::X => Some(unit.length(symbol.at.x as f64)),
                    Setting::Y => Some(unit.length(symbol.at.y as f64)),
                    Setting::Fitted => yes(!symbol.dnp),
                    Setting::InPartsList => yes(symbol.in_bom),
                    Setting::OnBoard => yes(symbol.on_board),
                    _ => None,
                }
            }
            (Owner::Sheet(_), Setting::Page) => Some(pages.design.sheets[pages.below(o)?].number.clone()),
            (Owner::Sheet(i), Setting::SheetName) => Some(page.sheets[i as usize].name.clone()),
            (Owner::Label(i), Setting::Shape) => {
                Some(shape_name(page.labels[i as usize].shape).to_owned())
            }
            (Owner::Label(i), Setting::Words) => Some(unescape(&page.labels[i as usize].text)),
            (_, Setting::Field(name)) => field(o, name),
            _ => None,
        };
        match self.meant(pages, t) {
            Meant::Whole(o) | Meant::Field(o, _) => own(o),
            Meant::SheetPin(sheet, pin) => {
                let p = &page.sheets[sheet as usize].pins[pin as usize];
                match s {
                    Setting::Shape => Some(shape_name(p.shape).to_owned()),
                    _ => Some(unescape(&p.name)),
                }
            }
            Meant::Note(i) => {
                let (words, style) = note(&page.drawings[i as usize].kind)?;
                match s {
                    Setting::Size => Some(unit.size_of(style.size.x, style.size.y)),
                    _ => Some(unescape(words)),
                }
            }
            Meant::Other => None,
        }
    }

    /// What a selected thing on a page is, as far as its settings go.
    fn meant(&self, pages: &Pages, t: Target) -> Meant {
        let source = match t {
            Target::Part(p) => return Meant::Whole(pages.owner(p)),
            Target::Item(i) => self.item(i).source,
            Target::Net(_) => return Meant::Other,
        };
        let Source::Node(n) = source else { return Meant::Other };
        match pages.what(n) {
            Some(What::Field(o, i)) => {
                Meant::Field(o, pages.parts_of(o).1[i as usize].name.clone())
            }
            Some(What::SheetPin(s, p)) => Meant::SheetPin(s, p),
            Some(What::Drawing(i)) if note(&pages.page().drawings[i as usize].kind).is_some() => {
                Meant::Note(i)
            }
            _ => Meant::Other,
        }
    }

    /// What it is without the variant that is shown, if that is something else.
    pub(crate) fn usual(&self, t: Target, s: &Setting) -> Option<String> {
        if self.variant().is_empty() {
            return None;
        }
        let yes = |on: bool| Some(if on { "yes" } else { "no" }.to_owned());
        let usual = match (&self.pages, t) {
            (None, Target::Part(f)) => {
                let f = &self.board.footprints[f as usize];
                f.difference(self.board.variant())?;
                match s {
                    Setting::Value => self.usual_text(f, "Value"),
                    Setting::Fitted => yes(!self.is_left_out(f.node)),
                    _ => None,
                }
            }
            (Some(pages), t) => {
                let i = symbol_of(self.meant(pages, t))?;
                pages.design.difference(pages.part(i), pages.design.variant())?;
                let symbol = &pages.page().symbols[i as usize];
                match s {
                    Setting::Value => symbol.field("Value").map(unescape),
                    Setting::Field(name) => symbol.field(name).map(unescape),
                    Setting::Fitted => yes(!symbol.dnp),
                    Setting::InPartsList => yes(symbol.in_bom),
                    Setting::OnBoard => yes(symbol.on_board),
                    _ => None,
                }
            }
            _ => None,
        };
        usual.filter(|u| *u != self.setting(t, s, Unit::default()))
    }

    /// The text of a field of a footprint without any variant.
    pub(crate) fn usual_text(&self, f: &Footprint, name: &str) -> Option<String> {
        let doc = &self.board.doc;
        let field = f.texts.iter().find(|t| t.field.as_deref() == Some(name))?;
        let is_list = |a: &NodeId| doc.kind(*a) == ecad_sexpr::Kind::List;
        let words = doc.args(field.node).take_while(|a| !is_list(a)).last()?;
        Some(doc.text(words).into_owned())
    }

    /// Whether a footprint is not fitted, without any variant.
    fn is_left_out(&self, footprint: NodeId) -> bool {
        let doc = &self.board.doc;
        doc.find(footprint, "attr").is_some_and(|a| doc.args(a).any(|w| doc.raw(w) == "dnp"))
    }

    /// Changes a setting only for the variant that is shown. `None` if there is none, or if this
    /// is the same in all of them.
    fn set_in_variant(
        &mut self,
        targets: &[Target],
        s: &Setting,
        new: &New,
        label: &str,
    ) -> Option<Result<(), Said>> {
        let variant = self.variant().to_owned();
        if variant.is_empty() {
            return None;
        }
        let kind = match s {
            Setting::Fitted => Some(ecad_schematic::Setting::Fitted),
            Setting::InPartsList => Some(ecad_schematic::Setting::InPartsList),
            Setting::OnBoard => Some(ecad_schematic::Setting::OnBoard),
            _ => None,
        };
        let name = match s {
            Setting::Value => "Value",
            Setting::Field(name) => name,
            _ if kind.is_some() => "",
            _ => return None,
        };
        // What is as usual is no difference.
        let to = |usual: Option<String>| match kind {
            Some(kind) => Vary::Setting(kind, Some(new.on)),
            None if usual.as_deref() == Some(&new.text) => Vary::Field(name, None),
            None => Vary::Field(name, Some(&new.text)),
        };
        let label = format!("{label} in {variant}");
        let done = match &self.pages {
            Some(pages) => {
                let mut todo: Vec<(String, Vary)> = Vec::new();
                for &t in targets {
                    let i = symbol_of(self.meant(pages, t))?;
                    let symbol = &pages.page().symbols[i as usize];
                    if pages.page().lib(symbol).is_some_and(|l| l.power != Power::No) {
                        return None;
                    }
                    let reference = &pages.part(i).reference;
                    if reference.ends_with('?') {
                        return Some(Err(say!("Parts need a number first. Shift N numbers all of them")));
                    }
                    todo.push((reference.clone(), to(symbol.field(name).map(unescape))));
                }
                let design = &pages.design;
                let parts = design.parts.iter();
                let parts = parts.filter(|p| todo.iter().any(|t| t.0 == p.reference));
                let changed: Vec<usize> = parts.map(|p| design.sheets[p.sheet].page).collect();
                self.change_many(&label, &changed, |all| {
                    todo.iter().try_for_each(|(r, to)| all.vary(r, &variant, *to))
                })
            }
            None => {
                let mut todo = Vec::new();
                for &t in targets {
                    let Target::Part(f) = t else { return None };
                    let f = &self.board.footprints[f as usize];
                    todo.push((f.node, to(self.usual_text(f, name))));
                }
                self.change(&label, |e| {
                    todo.iter().try_for_each(|(f, to)| e.vary(*f, &variant, *to)).map(|()| None)
                })
            }
        };
        Some(done.map_err(|e| say!("This did not work: {e}")))
    }

    /// Changes a setting of all these things in one step. Says in words why it cannot.
    pub fn set(
        &mut self,
        targets: &[Target],
        s: &Setting,
        text: &str,
        unit: Unit,
    ) -> Result<(), Said> {
        let new = New::read(self, s, text, unit)?;
        if let Setting::OnLayer(l) = *s
            && !new.on
            && targets.iter().any(|t| self.is_only_on(*t, l))
        {
            return Err(say!("It has to be on one layer at least. Del deletes it"));
        }
        if s.shifts() && targets.iter().any(|t| self.is_locked(*t)) {
            return Err(say!("This is locked. Press L to unlock it"));
        }
        let label = s.says();
        let label = label.english();
        if let Some(done) = self.set_in_variant(targets, s, &new, label) {
            return done;
        }
        let field = Setting::Field(FIELD.to_owned());
        let s = if *s == Setting::Place { &field } else { s };
        let done = match self.is_schematic() {
            true => self.set_on_page(targets, s, &new, label),
            false => self.set_on_board(targets, s, &new, label),
        };
        done.map_err(|e| say!("This did not work: {e}"))
    }

    fn is_only_on(&self, t: Target, l: Layer) -> bool {
        let Target::Item(i) = t else { return false };
        let Source::Zone(z) = self.item(i).source else { return false };
        self.board.zones[z as usize].layers.iter().eq([l])
    }

    fn set_on_board(
        &mut self,
        targets: &[Target],
        s: &Setting,
        new: &New,
        label: &str,
    ) -> Result<(), EditError> {
        if let Setting::OnLayer(l) = *s {
            return self.put_on_layer(targets, l, new.on, label);
        }
        if *s == Setting::SquareEnds {
            return self.set_ends(targets, new.on, label);
        }
        if matches!(s, Setting::Rise | Setting::TurnX | Setting::TurnY) {
            let value = if *s == Setting::Rise { f64::from(new.length) / 1e6 } else { new.angle };
            return self.set_loose(targets, s, value, label);
        }
        let is_slot = |t: &Target| matches!(*t, Target::Part(f) if self.slot(f).is_some());
        if matches!(s, Setting::Width | Setting::Net) && targets.iter().any(is_slot) {
            let is_width = *s == Setting::Width;
            return self.set_slot(targets, is_width.then_some(new.length), (!is_width).then_some(&new.text), label);
        }
        let mut todo = Vec::new();
        for &t in targets {
            let (mut node, mut at) = (self.node(t), pt(0, 0));
            // The words of a size are a text inside of it.
            if let Target::Item(i) = t
                && let Source::Dimension(d) = self.item(i).source
            {
                let text = self.board.dimensions[d as usize].text.node;
                match s {
                    Setting::Size => node = text,
                    Setting::Layer if text != node => todo.push((text, at, 0.0)),
                    _ => {}
                }
            }
            match (t, s) {
                (Target::Part(f), _) => {
                    let f = &self.board.footprints[f as usize];
                    at = f.transform.translate;
                    let name = match s {
                        Setting::Reference => "Reference",
                        Setting::Value => "Value",
                        _ => "",
                    };
                    let field = f.texts.iter().find(|t| t.field.as_deref() == Some(name));
                    if let Some(field) = field {
                        node = field.node;
                    }
                }
                (Target::Item(_), Setting::X | Setting::Y) => at = self.anchor(t, at),
                _ => {}
            }
            let turned = match t {
                Target::Part(f) => self.board.footprints[f as usize].transform.rotate.0,
                _ => 0.0,
            };
            todo.push((node, at, turned));
        }
        let teardrops = (*s == Setting::Teardrop).then(|| ecad_rules::Settings::of(&self.board).teardrops);
        self.change(label, |e| {
            for (node, at, turned) in todo {
                let mm = format_mm(new.length);
                let put = |name: &'static str| {
                    move |doc: &mut Doc| set_value(doc, node, name, &format_mm(new.length))
                };
                match s {
                    Setting::Words | Setting::Units | Setting::Digits | Setting::Before | Setting::After
                        if e.board().doc.head(node) == Some("dimension") =>
                    {
                        let (name, value) = match s {
                            Setting::Words => ("override_value", quoted(&new.text)),
                            Setting::Units => ("units", new.text.clone()),
                            Setting::Digits => ("precision", new.text.clone()),
                            Setting::Before => ("prefix", quoted(&new.text)),
                            _ => ("suffix", quoted(&new.text)),
                        };
                        e.change(node, |doc| match doc.find(node, "format") {
                            Some(format) => set_value(doc, format, name, &value),
                            None => set_value(doc, node, "format", &format!("({name} {value})")),
                        })??;
                    }
                    Setting::AreaName => {
                        e.change(node, |doc| set_value(doc, node, "name", &quoted(&new.text)))??;
                    }
                    Setting::Forbids(what) => e.change(node, |doc| {
                        let word = if new.on { "not_allowed" } else { "allowed" };
                        let within = doc.find(node, "keepout").unwrap_or(node);
                        set_value(doc, within, what, word)
                    })??,
                    Setting::Reference | Setting::Value | Setting::Words => {
                        e.set_text(node, &new.text)?;
                    }
                    Setting::X => e.translate(&[node], pt(new.length - at.x, 0))?,
                    Setting::Y => e.translate(&[node], pt(0, new.length - at.y))?,
                    Setting::Angle => e.rotate(&[node], at, Angle(new.angle - turned))?,
                    Setting::Width => e.set_width(node, new.length)?,
                    Setting::Layer => new.layer.map_or(Ok(()), |l| e.set_layer(node, l))?,
                    Setting::Net => e.set_net(node, &new.text)?,
                    Setting::Fitted => e.change(node, |doc| fit(doc, node, new.on))??,
                    Setting::Teardrop => {
                        if let Some(all) = &teardrops {
                            ecad_teardrop::switch::one(e, node, new.on, all)?;
                        }
                    }
                    Setting::Diameter => e.change(node, put("size"))??,
                    Setting::Hole => e.change(node, put("drill"))??,
                    Setting::Thinnest => e.change(node, put("min_thickness"))??,
                    Setting::Priority => {
                        e.change(node, |doc| set_value(doc, node, "priority", &new.text))??;
                    }
                    Setting::Clearance => e.change(node, |doc| {
                        if doc.find(node, "connect_pads").is_none() {
                            set_value(doc, node, "connect_pads", "")?;
                        }
                        let within = doc.find(node, "connect_pads").unwrap_or(node);
                        set_value(doc, within, "clearance", &mm)
                    })??,
                    Setting::Size => {
                        e.change(node, |doc| resize_letters(doc, node, new.size))??;
                    }
                    _ => {}
                }
            }
            Ok(None)
        })
    }

    fn put_on_layer(&mut self, targets: &[Target], l: Layer, on: bool, label: &str) -> Result<(), EditError> {
        let mut todo = Vec::new();
        for &t in targets {
            let Target::Item(i) = t else { continue };
            let Source::Zone(z) = self.item(i).source else { continue };
            let z = &self.board.zones[z as usize];
            let layers = self.area_layers(z).filter(|x| if *x == l { on } else { z.layers.contains(*x) });
            todo.push((z.node, layers.collect::<Vec<Layer>>()));
        }
        self.change(label, |e| {
            todo.iter().try_for_each(|(node, layers)| e.set_layers(*node, layers)).map(|()| None)
        })
    }

    fn set_on_page(
        &mut self,
        targets: &[Target],
        s: &Setting,
        new: &New,
        label: &str,
    ) -> Result<(), EditError> {
        let Some(pages) = &self.pages else { return Ok(()) };
        if *s == Setting::Page {
            let one = targets.iter().find_map(|&t| match self.meant(pages, t) {
                Meant::Whole(o) | Meant::Field(o, _) => pages.below(o),
                _ => None,
            });
            let Some(sheet) = one else { return Ok(()) };
            let order = pages.design.sheets_with(sheet, new.text.parse().unwrap_or(2).max(2));
            return self.order_sheets(&order, label).map(|_| ());
        }
        let page = pages.page();
        let path = pages.path().to_owned();
        let mut todo: Vec<(NodeId, Pt, bool)> = Vec::new();
        for &t in targets {
            let meant = self.meant(pages, t);
            let (Meant::Whole(o) | Meant::Field(o, _)) = meant else {
                todo.push((self.node(t), pt(0, 0), false));
                continue;
            };
            let node = pages.parts_of(o).0;
            let Owner::Symbol(i) = o else {
                todo.push((node, pt(0, 0), false));
                continue;
            };
            let at = page.symbols[i as usize].at;
            let power = page.lib(&page.symbols[i as usize]).is_some_and(|l| l.power != Power::No);
            todo.push((node, at, power));
            // The units of a part have all but their place and name in common.
            if !s.shifts() && *s != Setting::Reference && !power {
                let name = &pages.part(i).reference;
                let range = pages.design.sheets[pages.sheet].parts.clone();
                let units = pages.design.parts[range].iter().filter(|p| p.reference == *name);
                let units = units.filter(|_| !name.ends_with('?'));
                todo.extend(units.map(|p| (pages.design.symbol(p).node, at, false)));
            }
        }
        let mut seen = HashSet::new();
        todo.retain(|(node, ..)| seen.insert(*node));

        self.change_page(label, |e| {
            for (node, at, power) in todo {
                let flag = |name: &'static str, on: bool| {
                    let word = if on { "yes" } else { "no" };
                    move |doc: &mut Doc| set_value(doc, node, name, word)
                };
                match s {
                    Setting::Reference => e.set_reference(node, &path, &new.text)?,
                    Setting::Value if power => {
                        e.set_field(node, "Value", &escape_net_name(&new.text))?;
                    }
                    Setting::Value => e.set_field(node, "Value", &new.text)?,
                    Setting::Field(name) => {
                        let removable = |f: &ecad_schematic::Field| f.name == *name;
                        let known = e.page().symbols.iter().find(|s| s.node == node);
                        let known = known.and_then(|s| s.fields.iter().find(|f| removable(f)));
                        match known.map(|f| f.node) {
                            Some(f) if new.text.is_empty() && e.delete(&[f]).is_ok() => {}
                            _ => e.set_field(node, name, &new.text)?,
                        }
                    }
                    Setting::Words
                        if matches!(e.page().doc.head(node), Some("text" | "text_box")) =>
                    {
                        e.set_text(node, &new.text)?;
                    }
                    Setting::Words => e.set_text(node, &escape_net_name(&crate::drawing::named(&new.text)))?,
                    Setting::SheetName => {
                        let old = e.page().sheets.iter().find(|s| s.node == node);
                        let name = old.and_then(|s| {
                            s.fields.iter().find(|f| f.name == "Sheet name").map(|f| &*f.name)
                        });
                        let name = name.unwrap_or("Sheetname").to_owned();
                        e.set_field(node, &name, &new.text)?;
                    }
                    Setting::X => e.drag(&[node], pt(new.length - at.x, 0))?,
                    Setting::Y => e.drag(&[node], pt(0, new.length - at.y))?,
                    Setting::Fitted => e.change(node, flag("dnp", !new.on))??,
                    Setting::InPartsList => e.change(node, flag("in_bom", new.on))??,
                    Setting::OnBoard => e.change(node, flag("on_board", new.on))??,
                    Setting::Size => {
                        e.change(node, |doc| resize_letters(doc, node, new.size))??;
                    }
                    Setting::Shape => e.change(node, |doc| {
                        if doc.head(node) != Some("pin") {
                            return set_value(doc, node, "shape", &new.text);
                        }
                        if let Some(word) = doc.arg(node, 1) {
                            doc.set_atom(word, &new.text);
                        }
                        Ok(())
                    })??,
                    _ => {}
                }
            }
            if matches!(s, Setting::X | Setting::Y) {
                e.tidy()?;
            }
            Ok(None)
        })
    }

    /// Whether something else already has this name.
    pub fn is_taken(&self, t: Target, name: &str) -> bool {
        if name.ends_with('?') {
            return false;
        }
        let Some(pages) = &self.pages else {
            let others = (0..).zip(&self.board.footprints).filter(|(i, _)| t != Target::Part(*i));
            return others.map(|(_, f)| f).any(|f| f.reference() == name);
        };
        let (Meant::Whole(Owner::Symbol(i)) | Meant::Field(Owner::Symbol(i), _)) =
            self.meant(pages, t)
        else {
            return false;
        };
        let me = pages.part(i);
        pages.design.parts.iter().any(|p| {
            !std::ptr::eq(p, me)
                && p.reference == name
                && (p.unit == me.unit || p.value != me.value)
        })
    }
}

/// What a target on a page stands for.
enum Meant {
    Whole(Owner),
    Field(Owner, String),
    SheetPin(u32, u32),
    /// A drawing with words.
    Note(u32),
    Other,
}

/// The symbol that it is, or belongs to.
fn symbol_of(m: Meant) -> Option<u32> {
    match m {
        Meant::Whole(Owner::Symbol(i)) | Meant::Field(Owner::Symbol(i), _) => Some(i),
        _ => None,
    }
}

/// Says of a footprint whether its part is put on the board.
fn fit(doc: &mut Doc, footprint: NodeId, on: bool) -> Result<(), EditError> {
    let attributes = match doc.find(footprint, "attr") {
        Some(a) => a,
        None => {
            set_value(doc, footprint, "attr", "")?;
            doc.find(footprint, "attr").unwrap_or(footprint)
        }
    };
    doc.remove_where(attributes, |doc, w| doc.raw(w) == "dnp");
    if !on {
        let word = doc.new_atom("dnp");
        doc.append(attributes, word);
    } else if doc.args(attributes).next().is_none() {
        doc.remove(footprint, attributes);
    }
    Ok(())
}

fn note(kind: &DrawingKind) -> Option<(&str, &TextStyle)> {
    match kind {
        DrawingKind::Note(n) => Some((&n.text, &n.style)),
        DrawingKind::Box(b) => Some((&b.text, &b.style)),
        _ => None,
    }
}

/// Height and width of letters, and their line width in the same measure.
fn resize_letters(doc: &mut Doc, node: NodeId, size: Pt) -> Result<(), EditError> {
    if doc.find(node, "effects").is_none() {
        set_value(doc, node, "effects", "(font)")?;
    }
    let effects = doc.find(node, "effects").unwrap_or(node);
    if doc.find(effects, "font").is_none() {
        set_value(doc, effects, "font", "")?;
    }
    let font = doc.find(effects, "font").unwrap_or(effects);
    let number = |doc: &Doc, name: &str| -> Option<f64> {
        doc.raw(doc.arg(doc.find(font, name)?, 0)?).parse().ok()
    };
    if let (Some(old), Some(pen)) = (number(doc, "size"), number(doc, "thickness"))
        && old > 0.0
    {
        let pen = pen * size.y as f64 / old;
        set_value(doc, font, "thickness", &format_mm(pen.round() as Nm))?;
    }
    set_value(doc, font, "size", &format!("{} {}", format_mm(size.y), format_mm(size.x)))
}

/// What was typed, read as what the setting needs.
#[derive(Default)]
struct New {
    text: String,
    length: Nm,
    size: Pt,
    angle: f64,
    layer: Option<Layer>,
    on: bool,
}

impl New {
    fn read(doc: &Document, s: &Setting, text: &str, unit: Unit) -> Result<New, Said> {
        let mut new = New::default();
        let least = match s {
            Setting::X | Setting::Y | Setting::Rise => Nm::MIN,
            Setting::Width if !doc.selection.iter().any(|t| is_track(doc, *t) || matches!(t, Target::Part(_))) => 0,
            Setting::Clearance => 0,
            _ => 1,
        };
        let length = |text: &str| match measure::length(text, unit) {
            Some(v) if v >= least => Ok(v),
            Some(_) => Err(say!("This has to be larger than zero")),
            None => Err(say!("“{}” is not a length", text.trim())),
        };
        match s {
            Setting::Reference | Setting::SheetName => {
                new.text = text.trim().to_owned();
                if new.text.is_empty() {
                    return Err(say!("This needs a name"));
                }
            }
            // The place of the spaces in these is meant.
            Setting::Before | Setting::After => new.text = text.to_owned(),
            Setting::Units => {
                let known = UNITS.iter().find(|u| u.1 == text.trim());
                new.text = known.ok_or(say!("There is no such unit"))?.2.to_owned();
            }
            Setting::Digits => {
                let number: Option<u32> = text.trim().parse().ok().filter(|n| *n < 6);
                new.text = number.ok_or(say!("This is a number from 0 to 5"))?.to_string();
            }
            Setting::Value | Setting::Field(_) | Setting::Place | Setting::Printed | Setting::AreaName => {
                new.text = text.trim().to_owned()
            }
            Setting::Words => {
                new.text = text.trim_end().to_owned();
                if new.text.trim().is_empty() {
                    return Err(say!("This needs some text. Press Del to delete it"));
                }
            }
            Setting::X | Setting::Y | Setting::Rise | Setting::Width | Setting::Clearance | Setting::Thinnest => {
                new.length = length(text)?;
            }
            Setting::Diameter | Setting::Hole => {
                new.length = length(text)?;
                for &t in &doc.selection {
                    let Target::Item(i) = t else { continue };
                    let Source::Via(i) = doc.item(i).source else { continue };
                    let v = &doc.board.vias[i as usize];
                    let (hole, all) = match s {
                        Setting::Hole => (new.length, v.size_on(v.top)),
                        _ => (v.drill, new.length),
                    };
                    if hole >= all {
                        return Err(say!("The hole has to be smaller than the via"));
                    }
                }
            }
            Setting::Size => {
                let mut parts = text.splitn(2, ['×', 'x']).map(length);
                let x = parts.next().unwrap_or(Ok(0))?;
                new.size = pt(x, parts.next().unwrap_or(Ok(x))?);
            }
            Setting::Angle | Setting::TurnX | Setting::TurnY => {
                let wrong = || say!("“{}” is not an angle", text.trim());
                new.angle = measure::angle(text).ok_or_else(wrong)?;
            }
            Setting::Page => {
                let number: Option<u32> = text.trim().parse().ok().filter(|n| *n > 1);
                new.text = number.ok_or(say!("The number of the page is 2 or more, as the top sheet is page 1"))?.to_string();
            }
            Setting::Priority => {
                let number: Option<u32> = text.trim().parse().ok();
                new.text = number.ok_or(say!("The priority is a whole number"))?.to_string();
            }
            Setting::Layer => {
                let row = doc.layers.iter().find(|r| r.title() == text);
                let row = row.or_else(|| doc.layers.iter().find(|r| r.name == text));
                match row.map(|r| r.surface) {
                    Some(Surface::Layer(l)) => new.layer = Some(l),
                    _ => return Err(say!("There is no layer {text}")),
                }
            }
            Setting::Net if text == NO_NET => {}
            Setting::Net => {
                let net = doc.net_named(text).ok_or_else(|| say!("There is no net {text}"))?;
                new.text = doc.board.nets[net.0 as usize].clone();
            }
            Setting::Shape => {
                let known = SHAPES.iter().find(|n| n.1 == text);
                new.text = known.ok_or(say!("There is no such shape"))?.2.to_owned();
            }
            Setting::Fitted
            | Setting::InPartsList
            | Setting::OnBoard
            | Setting::Teardrop
            | Setting::SquareEnds
            | Setting::OnLayer(_)
            | Setting::Forbids(_) => new.on = text == "yes",
        }
        Ok(new)
    }
}

fn is_track(doc: &Document, t: Target) -> bool {
    matches!(t, Target::Item(i) if matches!(doc.item(i).source, Source::Track(_)))
}
