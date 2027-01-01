//! What the page knows of a design.

use ecad_board::{Board, NetId};
use ecad_geom::{Pt, Rect};
use ecad_paper::shapes::Shapes;
use ecad_render::look::Look;
use ecad_scene::{Scene, Source, Surface};
use ecad_schematic::{Classes, Design, Item, Nets};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};

/// Room around a board, in nanometres.
const ROOM: i32 = 2_000_000;

#[derive(Serialize, Clone, Debug, Default)]
pub struct Show {
    pub name: String,
    pub title: String,
    pub revision: String,
    pub date: String,
    pub views: Vec<View>,
    pub parts: Vec<Part>,
    /// The first has no name: what lies on no net.
    pub nets: Vec<String>,
}

/// A sheet of the schematic, or the board.
#[derive(Serialize, Clone, Debug)]
pub struct View {
    pub name: String,
    pub is_board: bool,
    /// How far down it is below the first sheet.
    pub depth: usize,
    /// Width and height, in micrometres. All places are from the upper left corner of it.
    pub size: [i64; 2],
    /// What is seen at first: left, top, right and bottom. The hidden layers can reach much further.
    pub in_sight: [i64; 4],
    /// Behind everything, on a dark and on a light page.
    pub ground: [String; 2],
    /// From the bottom up.
    pub layers: Vec<Layer>,
    /// A part of [`Show::parts`], and left, top, right and bottom of what is drawn of it.
    pub parts: Vec<(usize, [i64; 4])>,
    /// Boxes that lead to another view.
    pub ways: Vec<([i64; 4], usize)>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Layer {
    pub name: String,
    /// On a dark and on a light page.
    pub color: [String; 2],
    pub is_shown: bool,
    /// By the number of their net.
    pub shapes: Vec<Shape>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Shape {
    pub net: usize,
    /// Lines with round ends, by their width.
    pub lines: Vec<(f64, String)>,
    /// Filled.
    pub areas: String,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub name: String,
    pub value: String,
    pub package: String,
    /// Other fields, with their names.
    pub fields: Vec<(String, String)>,
    /// Pin, its name and its net.
    pub pins: Vec<(String, String, usize)>,
    pub is_out: bool,
}

/// All names of nets, those of the board and of the schematic together.
#[derive(Default)]
struct Names {
    all: Vec<String>,
    known: HashMap<String, usize>,
}

impl Names {
    fn of(&mut self, name: &str) -> usize {
        let name = ecad_fab::unescape(name);
        if name.is_empty() {
            return 0;
        }
        if let Some(i) = self.known.get(&name) {
            return *i;
        }
        self.all.push(name.clone());
        self.known.insert(name, self.all.len());
        self.all.len()
    }
}

/// Fields that the page has a place of its own for, or nobody wants to read.
fn is_own(name: &str) -> bool {
    let known = ["Reference", "Value", "Footprint", "KiLib_Generator", "Placement", "Rows apart"];
    known.contains(&name) || ["KLC_", "Sim.", "ki_"].iter().any(|s| name.starts_with(s))
}

impl Show {
    /// Of a design, a board, or both halves of one project. `date` is the day on which it is made.
    pub fn new(design: Option<&Design>, board: Option<&Board>, name: &str, date: &str) -> Show {
        let mut out = Show { name: name.to_owned(), date: date.to_owned(), ..Show::default() };
        let mut names = Names::default();
        // Both halves have the same parts by their names. Of several units each name is there once.
        let mut known: HashMap<String, usize> = HashMap::new();
        if let Some(design) = design {
            out.add_sheets(design, &mut names, &mut known);
        }
        if let Some(board) = board {
            out.add_board(board, &mut names, &mut known);
        }
        out.nets = [String::new()].into_iter().chain(names.all).collect();
        out
    }

    fn part(&mut self, name: &str, known: &mut HashMap<String, usize>) -> (usize, bool) {
        // Those without a number are not the same as each other.
        let is_named = !name.is_empty() && name != "REF**" && !name.ends_with('?');
        if let Some(i) = known.get(name).filter(|_| is_named) {
            return (*i, false);
        }
        self.parts.push(Part { name: name.to_owned(), ..Part::default() });
        known.insert(name.to_owned(), self.parts.len() - 1);
        (self.parts.len() - 1, true)
    }

    fn add_sheets(&mut self, design: &Design, names: &mut Names, known: &mut HashMap<String, usize>) {
        let nets = Nets::new(design);
        let classes = Classes::new(design, &nets);
        // What belongs to which net on each sheet, by where the scene says it comes from.
        let mut on: Vec<HashMap<(usize, u32), usize>> = vec![HashMap::new(); design.sheets.len()];
        let mut pins: Vec<BTreeMap<usize, usize>> = vec![BTreeMap::new(); design.parts.len()];
        for net in &nets.all {
            let number = names.of(&net.name);
            for (sheet, item) in &net.items {
                let page = design.page(*sheet);
                let node = match *item {
                    Item::Pin { part, pin } => {
                        pins[part as usize].insert(pin as usize, number);
                        on[*sheet].insert((usize::MAX - design.parts[part as usize].symbol, pin), number);
                        continue;
                    }
                    Item::SheetPin { sheet, pin } => page.sheets.get(sheet as usize).and_then(|s| s.pins.get(pin as usize)).map(|p| p.node),
                    Item::Label(i) => page.labels.get(i as usize).map(|l| l.node),
                    Item::Line(i) => page.lines.get(i as usize).map(|l| l.node),
                    Item::BusEntry(i) => page.bus_entries.get(i as usize).map(|l| l.node),
                    Item::Junction(i) => page.junctions.get(i as usize).map(|l| l.node),
                    _ => None,
                };
                if let Some(node) = node {
                    on[*sheet].insert((node.index(), 0), number);
                }
            }
        }
        for (i, own) in design.parts.iter().enumerate().filter(|(_, p)| !p.reference.starts_with('#')) {
            let (at, is_new) = self.part(&own.reference, known);
            let symbol = design.symbol(own);
            let part = &mut self.parts[at];
            if is_new {
                part.value = ecad_fab::unescape(&own.value);
                part.package = symbol.field("Footprint").unwrap_or("").to_owned();
                part.is_out = symbol.dnp;
                let more = symbol.fields.iter().filter(|f| !is_own(&f.name) && !["", "~"].contains(&f.value.trim()));
                part.fields = more.map(|f| (f.name.clone(), ecad_fab::unescape(&f.value))).collect();
            }
            for p in design.pins(own) {
                let net = pins[i].get(&p.index).copied().unwrap_or(0);
                part.pins.push((p.pin.number.clone(), ecad_fab::unescape(p.name), net));
            }
        }
        for part in &mut self.parts {
            part.pins.sort_by(|a, b| ecad_fab::by_number(&a.0, &b.0));
            part.pins.dedup();
        }
        for (i, sheet) in design.sheets.iter().enumerate() {
            let page = design.page(i);
            let scene = ecad_scene::build_page(design, &classes, i);
            let size = page.paper.size;
            let area = Rect { min: Pt::default(), max: Pt { x: ecad_geom::round(size.x * 1e6), y: ecad_geom::round(size.y * 1e6) } };
            let net = |s: Source| match s {
                Source::Node(node) => on[i].get(&(node.index(), 0)).copied().unwrap_or(0),
                Source::Pin { symbol, pin } => on[i].get(&(usize::MAX - symbol as usize, pin)).copied().unwrap_or(0),
                _ => 0,
            };
            let paints: Vec<Surface> = ecad_render::look::inks(&scene).into_iter().map(|p| p.surface).collect();
            let layers = layers(&scene, &paints, area.min, net, |_| (String::new(), true));
            // The body of a symbol and its pins, without the texts beside it.
            let by_node: HashMap<usize, usize> = page.symbols.iter().enumerate().map(|(n, s)| (s.node.index(), n)).collect();
            let owner = |s: Source| match s {
                Source::Node(node) => by_node.get(&node.index()).copied(),
                Source::Pin { symbol, .. } => Some(symbol as usize),
                _ => None,
            };
            let boxes = boxes(&scene, area.min, |_| true, owner);
            let of_sheet = design.parts.iter().filter(|p| p.sheet == i);
            let parts = of_sheet.filter_map(|p| Some((*known.get(&p.reference)?, *boxes.get(&p.symbol)?))).collect();
            let ways = design.sheets.iter().enumerate().filter_map(|(n, s)| {
                let (_, symbol) = s.parent.filter(|(parent, _)| *parent == i)?;
                let b = page.sheets.get(symbol)?;
                let r = Rect::of([b.at, b.at + b.size]);
                Some(([r.min.x, r.min.y, r.max.x, r.max.y].map(|v| i64::from(v) / 1000), n))
            });
            let name = if sheet.parent.is_none() || sheet.own_name.is_empty() { "Schematic" } else { &sheet.own_name };
            self.views.push(View {
                name: name.to_owned(),
                is_board: false,
                depth: sheet.depth,
                size: [i64::from(area.max.x) / 1000, i64::from(area.max.y) / 1000],
                in_sight: [0, 0, i64::from(area.max.x) / 1000, i64::from(area.max.y) / 1000],
                ground: [Look::dark(), Look::light()].map(|l| hex(l.page)),
                layers,
                parts,
                ways: ways.collect(),
            });
        }
    }

    fn add_board(&mut self, board: &Board, names: &mut Names, known: &mut HashMap<String, usize>) {
        let about = [("title", &mut self.title), ("rev", &mut self.revision)];
        let block = board.doc.find(board.doc.root(), "title_block");
        for (word, into) in about {
            let said = block.and_then(|b| board.doc.find(b, word)).and_then(|n| board.doc.arg(n, 0));
            if let Some(said) = said {
                *into = board.doc.text(said).into_owned();
            }
        }
        let scene = ecad_scene::build(board);
        let mut area = scene.bounds;
        area.min = area.min - Pt { x: ROOM, y: ROOM };
        area.max = area.max + Pt { x: ROOM, y: ROOM };
        // The usual ones as one sees them from the front, and on top the others, hidden at first.
        let mut order: Vec<Surface> = ecad_render::look::layers(&scene, false).into_iter().map(|p| p.surface).collect();
        let usual = order.len();
        let has = |s: &Surface| scene.sheet(*s).is_some_and(|s| !s.bars.is_empty() || !s.indices.is_empty());
        let more = scene.sheets.iter().map(|s| s.surface).filter(|s| !order.contains(s)).collect::<Vec<_>>();
        order.extend(more);
        let numbers: Vec<usize> = board.nets.iter().map(|n| names.of(n)).collect();
        let named = |s: Surface| {
            let at = order.iter().position(|o| *o == s).unwrap_or(usual);
            let name = match s {
                Surface::Layer(l) => {
                    let own = board.layers.iter().find(|b| b.layer == l).and_then(|b| b.user_name.clone());
                    own.unwrap_or_else(|| l.name())
                }
                Surface::PlatedHoles => "Holes".to_owned(),
                _ => "Holes without copper".to_owned(),
            };
            (name, at < usual)
        };
        let shown: Vec<Surface> = order.iter().copied().filter(has).collect();
        let layers = net_layers(&scene, &shown, area.min, |n: NetId| numbers.get(n.0 as usize).copied().unwrap_or(0), named);
        let owner = |s: Source| match s {
            Source::Pad { footprint, .. } | Source::FootprintShape { footprint, .. } => Some(footprint as usize),
            _ => None,
        };
        let is_usual = |s: Surface| order[..usual].contains(&s);
        let in_sight = boxes(&scene, area.min, is_usual, |_| Some(0)).get(&0).copied();
        let boxes = boxes(&scene, area.min, is_usual, owner);
        let mut parts = Vec::new();
        for (i, f) in board.footprints.iter().enumerate() {
            let name = ecad_fab::name_of(board, f);
            let (at, is_new) = self.part(&name, known);
            let part = &mut self.parts[at];
            if is_new {
                part.value = ecad_fab::unescape(f.value());
                part.is_out = f.has_attribute("dnp");
                let texts = f.texts.iter().filter_map(|t| Some((t.field.clone()?, ecad_fab::unescape(&t.text))));
                part.fields = texts.filter(|(n, v)| !is_own(n) && !["", "~"].contains(&v.trim())).collect();
            }
            part.package = f.lib_id.clone();
            if part.pins.is_empty() {
                let pads = f.pads.iter().filter(|p| !p.number.is_empty());
                part.pins = pads.map(|p| (p.number.clone(), String::new(), numbers.get(p.net.0 as usize).copied().unwrap_or(0))).collect();
                part.pins.sort_by(|a, b| ecad_fab::by_number(&a.0, &b.0));
                part.pins.dedup();
            }
            if let Some(b) = boxes.get(&i) {
                parts.push((at, *b));
            }
        }
        let (w, h) = area.size();
        self.views.push(View {
            name: "Board".to_owned(),
            is_board: true,
            depth: 0,
            size: [w / 1000, h / 1000],
            in_sight: in_sight.unwrap_or([0, 0, w / 1000, h / 1000]),
            ground: [Look::dark(), Look::light()].map(|l| hex(l.board)),
            layers,
            parts,
            ways: Vec::new(),
        });
    }
}

fn hex(c: [f32; 4]) -> String {
    let [r, g, b, a] = c.map(|v| (v * 255.0).round() as u8);
    if a == 255 { format!("#{r:02x}{g:02x}{b:02x}") } else { format!("#{r:02x}{g:02x}{b:02x}{a:02x}") }
}

fn layers(scene: &Scene, order: &[Surface], min: Pt, net: impl Fn(Source) -> usize, named: impl Fn(Surface) -> (String, bool)) -> Vec<Layer> {
    let of = |item: u32| scene.items.get(item as usize).map_or(0, |i| net(i.source));
    each(scene, order, min, of, named)
}

fn net_layers(scene: &Scene, order: &[Surface], min: Pt, net: impl Fn(NetId) -> usize, named: impl Fn(Surface) -> (String, bool)) -> Vec<Layer> {
    let of = |item: u32| scene.items.get(item as usize).map_or(0, |i| net(i.net));
    each(scene, order, min, of, named)
}

fn each(scene: &Scene, order: &[Surface], min: Pt, net: impl Fn(u32) -> usize, named: impl Fn(Surface) -> (String, bool)) -> Vec<Layer> {
    let looks = [Look::dark(), Look::light()];
    let of = |s: &Surface| {
        let color = looks.each_ref().map(|l| l.color(*s));
        // Some are there only for people who want them, and have no colour.
        if color.iter().all(|c| c[3] <= 0.0) {
            return None;
        }
        let by_net = Shapes::by(scene.sheet(*s)?, [min.x, min.y], &net);
        let shapes: Vec<Shape> = by_net.into_iter().map(|(net, s)| shape(net, &s)).collect();
        let (name, is_shown) = named(*s);
        (!shapes.is_empty()).then(|| Layer { name, color: color.map(hex), is_shown, shapes })
    };
    order.iter().filter_map(of).collect()
}

fn shape(net: usize, s: &Shapes) -> Shape {
    let lines = s.lines.iter().map(|(width, lines)| {
        let mut way = String::new();
        lines.iter().for_each(|l| ecad_paper::shapes::path(&mut way, l, false));
        (*width as f64 / 10.0, way)
    });
    let lines = lines.collect();
    let mut areas = String::new();
    s.areas.iter().for_each(|a| ecad_paper::shapes::path(&mut areas, a, true));
    Shape { net, lines, areas }
}

/// Left, top, right and bottom of all that belongs to one owner, in micrometres.
fn boxes(scene: &Scene, min: Pt, of_sheet: impl Fn(Surface) -> bool, owner: impl Fn(Source) -> Option<usize>) -> HashMap<usize, [i64; 4]> {
    let mut out: HashMap<usize, [i64; 4]> = HashMap::new();
    let of: Vec<Option<usize>> = scene.items.iter().map(|i| owner(i.source)).collect();
    let mut add = |item: u32, at: [f64; 2], reach: [f64; 2]| {
        let Some(owner) = of.get(item as usize).copied().flatten() else { return };
        let um = |v: f64, from: i32| ((v - f64::from(from)) / 1000.0) as i64;
        let [a, b, c, d] = [um(at[0] - reach[0], min.x), um(at[1] - reach[1], min.y), um(at[0] + reach[0], min.x), um(at[1] + reach[1], min.y)];
        let all = out.entry(owner).or_insert([a, b, c, d]);
        *all = [all[0].min(a), all[1].min(b), all[2].max(c), all[3].max(d)];
    };
    for s in scene.sheets.iter().filter(|s| of_sheet(s.surface)) {
        for b in &s.bars {
            let half = f64::from(b.across);
            add(b.item, b.center.map(f64::from), b.along.map(|v| f64::from(v).abs() + half));
        }
        for v in &s.vertices {
            add(v.item, v.at.map(f64::from), [0.0; 2]);
        }
    }
    out
}
