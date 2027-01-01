//! Boards and footprints.

mod areas;
mod flags;
mod font;
mod layers;
mod nets;
mod parts;
mod tree;

use ecad_say::{Measure, Said, say, word};
use crate::PROGRAM;
use areas::Around;
use ecad_geom::{Arc, Geometry, Nm, pt};
use ecad_import::board::*;
use ecad_import::rules::Minimum;
use ecad_import::{Import, Level, Library, Models, NetClass, Report, Severity, lone, outline};
use font::Font;
use parts::{Part, Pin};
use tree::Item;

/// What KiCad asks for where nobody says anything.
const USUAL: Nm = 200_000;
const HOLE: Nm = 250_000;

/// The lines of a file that say something.
fn start(data: &[u8]) -> String {
    let head = String::from_utf8_lossy(&data[..data.len().min(4096)]).into_owned();
    let all = head.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'));
    all.take(2).collect::<Vec<_>>().join(" ")
}

fn begins(text: &str, word: &str) -> bool {
    text.strip_prefix(word).is_some_and(|r| r.trim_start().starts_with(['[', '(']))
}

/// Whether a file begins like a board.
pub fn is_board(head: &[u8]) -> bool {
    let start = start(head);
    begins(&start, "FileVersion") || begins(&start, "PCB")
}

pub fn is_footprint(head: &[u8]) -> bool {
    begins(&start(head), "Element")
}

/// Whether all brackets of a file close.
pub fn is_whole(data: &[u8]) -> bool {
    tree::read(data).is_some()
}

/// The distance and widths that a board asks for.
#[derive(Clone, Copy, Default)]
struct Asked {
    apart: Option<Nm>,
    track: Option<Nm>,

    hole: Option<Nm>,
    ring: Option<Nm>,
}

pub fn import(name: &str, data: &[u8]) -> Option<Import> {
    let root = tree::read(data)?;
    let head = root.iter().find(|i| i.is("PCB"))?;
    let of = |name: &str| root.iter().find(|i| i.is(name));
    let mut report = Report::default();
    let own = layers::read(&root);
    let font = Font::read(&root);
    let mut board = Board {
        title: TitleBlock { title: head.text(0).trim().to_owned(), ..TitleBlock::default() },
        nets: vec![String::new()],
        layers: own.defs.clone(),
        thickness: 1_600_000,
        tented: (true, true),
        ..Board::default()
    };
    let copper: LayerSet = board.copper_layers().collect::<Vec<_>>().into_iter().collect();
    titles(&root, &mut board);
    // Parts
    let mut all: Vec<Part> = root.iter().filter(|i| i.is("Element")).map(parts::read).collect();
    parts::turn(&mut all);
    for (i, p) in all.iter().enumerate() {
        board.footprints.push(parts::part(p, format!("part-{i}"), &font, &copper, &mut report));
    }
    let vias: Vec<Pin> = root.iter().filter(|i| i.is("Via")).map(|v| parts::pin(v, pt(0, 0))).collect();
    let mut count = 0;
    for v in &vias {
        if v.is_bare() || v.flags.is_square || v.flags.is_octagon {
            // Our vias are round and have copper.
            count += 1;
            let mut f = lone(parts::hole(v, &copper), count);
            f.mounting = Mounting::of(&f.pads);
            board.footprints.push(f);
            continue;
        }
        board.vias.push(via(v));
    }
    // Copper and what is drawn
    let mut around = Around::default();
    around.flat(&all);
    let mut found = Drawn::default();
    for l in root.iter().filter(|i| i.is("Layer")) {
        let at = (l.number(0) as usize).saturating_sub(1);
        let Some(o) = own.all.get(at) else {
            let n = l.items.iter().filter(|i| !i.is("Attribute")).count();
            if n > 0 {
                report.item(Level::Lost, word!("Things on layers that are not known"), format!("{}: {n}", l.text(1)));
            }
            continue;
        };
        layer(l, o.layer, &font, &mut board, &mut around, &mut found);
    }
    if found.ovals > 0 {
        report.item(Level::Changed, word!("Arcs that are no part of a circle are made of straight pieces"), found.ovals.to_string());
    }
    // Areas
    let fingers = of("Thermal").map_or(0.5, |t| t.number(0)).clamp(0.05, 5.0);
    let least = of("PolyArea").map_or(0.0, |p| p.number(0)) * 25_400.0 * 25_400.0;
    let pins: Vec<&Pin> = all.iter().flat_map(|p| &p.pins).chain(&vias).collect();
    for l in root.iter().filter(|i| i.is("Layer")) {
        let at = (l.number(0) as usize).saturating_sub(1);
        let Some(o) = own.all.get(at) else { continue };
        let polygons: Vec<&Item> = l.all("Polygon").collect();
        if o.layer.is_copper() {
            let mut zones = areas::read(&polygons, o.layer, o.index, &pins, &around, fingers, least);
            let n = zones.len();
            zones.iter_mut().enumerate().for_each(|(i, z)| z.name = if n == 1 { o.name.clone() } else { format!("{} {}", o.name, i + 1).trim().to_owned() });
            board.zones.extend(zones);
        } else {
            board.drawings.extend(areas::drawn(&polygons, o.layer));
        }
    }
    edge(&mut board, (head.length(1), head.length(2)), &mut report);
    let classes = nets::read(&root, &mut board, &mut report);
    let asked = of("DRC").map_or(Asked::default(), |d| {
        let v = |i: usize| (d.words.len() > i).then(|| d.length(i)).filter(|v| *v > 0);
        // Old files have their lengths in mil here too.
        Asked { apart: v(0), track: v(2), hole: v(4), ring: v(5) }
    });
    board.name_parts(&mut report);
    Some(finish(name, board, report, asked, classes))
}

/// What the board says about itself.
fn titles(root: &[Item], board: &mut Board) {
    for a in root.iter().filter(|i| i.is("Attribute")) {
        let (name, value) = (a.text(0), a.text(1).trim().to_owned());
        if value.is_empty() {
            continue;
        }
        match name.to_ascii_lowercase().as_str() {
            "title" | "name" => board.title.title = value,
            "revision" | "rev" => board.title.revision = value,
            "date" => board.title.date = value,
            "company" => board.title.company = value,
            // How the program looked when it was saved.
            n if n.starts_with("pcb::") || n.contains("::") => {}
            _ if board.title.comments.len() < 9 => board.title.comments.push(format!("{name}: {value}")),
            _ => {}
        }
    }
}

fn via(v: &Pin) -> Via {
    // No number for the opening means that there is none.
    let covered = Some(v.mask <= 0);
    Via {
        position: v.at,
        hole: v.hole,
        size: v.size,
        sizes: Vec::new(),
        top: Layer::F_CU,
        bottom: Layer::B_CU,
        micro: false,
        net: 0,
        locked: v.flags.is_locked,
        tented: (covered, covered),
        filled: false,
        capped: false,
        unconnected: Unconnected::Keep,
        group: None,
        joined: Default::default(),
    }
}

#[derive(Default)]
struct Drawn {
    ovals: usize,
}

/// Lines, arcs and texts of a layer.
fn layer(l: &Item, on: Layer, font: &Font, board: &mut Board, around: &mut Around, found: &mut Drawn) {
    for i in &l.items {
        let n = i.words.len();
        let flags = flags::of(i, n.saturating_sub(1));
        let (ways, width, gap) = if i.is("Line") {
            if flags.is_rat {
                continue;
            }
            (vec![Geometry::Line(pt(i.length(0), i.length(1)), pt(i.length(2), i.length(3)))], i.length(4), if n >= 7 { i.length(5) / 2 } else { 254_000 })
        } else if i.is("Arc") {
            let k = if n >= 9 { 6 } else { 5 };
            (parts::arc(pt(i.length(0), i.length(1)), (i.length(2), i.length(3)), i.number(k), i.number(k + 1)), i.length(4), if n >= 9 { i.length(5) / 2 } else { 254_000 })
        } else if i.is("Text") {
            let t = font.of(i, on);
            if on.is_copper() && flags.clears {
                around.add(on, t.lines(), 254_000);
            }
            board.texts.push(t);
            continue;
        } else {
            continue;
        };
        found.ovals += usize::from(ways.len() > 1);
        for way in ways {
            if on.is_copper() && flags.clears {
                around.add(on, outline::stroke(&way, width), gap);
            }
            if !on.is_copper() || width <= 0 {
                board.drawings.push(Drawing { locked: flags.is_locked, ..Drawing::line(way, width, on) });
                continue;
            }
            let track = |start, mid, end| Track { start, mid, end, width, layer: on, net: 0, locked: flags.is_locked, mask_opening: None, group: None };
            match way {
                Geometry::Line(a, b) => board.tracks.push(track(a, None, b)),
                Geometry::Arc(Arc { start, mid, end }) => board.tracks.push(track(start, Some(mid), end)),
                way => board.drawings.push(Drawing::line(way, width, on)),
            }
        }
    }
}

/// The outline. Without one the board is as large as its drawing, which is what the program makes of it.
fn edge(board: &mut Board, (w, h): (Nm, Nm), report: &mut Report) {
    let was = board.drawings.iter().any(|d| d.layers.contains(Layer::EDGE));
    if was {
        let done = board.repair_edge();
        if !done.open {
            done.tell(report);
            return;
        }
        for d in board.drawings.iter_mut().filter(|d| d.layers.contains(Layer::EDGE)) {
            d.layers = LayerSet::of(&[Layer::CMTS]);
        }
    }
    if w > 0 && h > 0 {
        let corners = [pt(0, 0), pt(w, 0), pt(w, h), pt(0, h)];
        let sides = corners.iter().zip(corners.iter().cycle().skip(1));
        board.drawings.extend(sides.map(|(a, b)| Drawing::line(Geometry::Line(*a, *b), 100_000, Layer::EDGE)));
        if was {
            report.add(Level::Changed, word!("The lines on the outline layer enclose nothing, so the board is as large as its drawing. The lines are on the layer for comments"));
        } else {
            report.add(Level::Info, word!("The board has no layer for its outline, so it is as large as its drawing, as gEDA makes it"));
        }
    }
}

fn finish(name: &str, mut board: Board, report: Report, asked: Asked, classes: Vec<NetClass>) -> Import {
    let mut out = Import { name: name.to_owned(), source: PROGRAM.to_owned(), report, ..Import::default() };
    board.footprints.iter_mut().for_each(|f| f.library.clone_from(&out.name));
    board.name_variants();
    board.allow_mask_bridges();
    board.center_on_page();
    out.report.add(Level::Info, word!("gEDA has no rules for the distance of silkscreen, so those checks of KiCad are off"));
    for kind in ["silk_over_copper", "silk_overlap", "silk_edge_clearance"] {
        out.severities.push((kind.to_owned(), Severity::Ignore));
    }
    out.severities.push(("solder_mask_bridge".to_owned(), Severity::Warning));
    let m: &mut Minimum = &mut out.rules.minimum;
    m.allow_below(&board, [asked.ring.unwrap_or(100_000), asked.hole.unwrap_or(300_000), 500_000]);
    let (ring, hole) = (m.annular_ring, m.hole);
    let mut lowered = Vec::new();
    // Most people never touch these numbers, so a board often has less than its own file asks for.
    let mut take = |what: &'static str, asked: Option<Nm>, has: Option<Nm>| match (asked, has) {
        (Some(a), Some(h)) if h < a => {
            lowered.push(say!("{} {} mm instead of {} mm", Said::known(what), Measure(&ecad_geom::format_mm(h)), Measure(&ecad_geom::format_mm(a))));
            has
        }
        _ => asked.or(has),
    };
    let apart = take(word!("distance of copper"), asked.apart, board.closest_nets(asked.apart.unwrap_or(USUAL)));
    m.clearance = apart;
    m.track_width = take(word!("width of tracks"), asked.track, board.tracks.iter().map(|t| t.width).min().filter(|w| *w < asked.track.unwrap_or(200_000)));
    m.annular_ring = take(word!("copper around holes"), asked.ring, ring);
    m.hole = take(word!("holes"), asked.hole, hole);
    m.edge_clearance = board.closest_copper_to_edge(500_000);
    let (_, holes) = board.close_holes(250_000);
    m.hole_to_hole = Some(holes).filter(|h| *h < 245_000);
    if !lowered.is_empty() {
        out.report.item(Level::Changed, word!("The board has less than its own rules ask for. The rules allow now what is there"), Said::join(lowered, ", "));
    }
    if m.edge_clearance == Some(0) {
        out.report.add(Level::Info, word!("Copper reaches the edge of the board, in gEDA too, so the check of it only warns"));
        out.severities.push(("copper_edge_clearance".to_owned(), Severity::Warning));
    }
    if board.has_copper_at_holes(HOLE) {
        out.report.add(Level::Info, word!("Copper reaches holes without copper in them, in gEDA too, so the check of it only warns"));
        out.severities.push(("hole_clearance".to_owned(), Severity::Warning));
    }
    out.rules.classes.push(NetClass { name: "Default".to_owned(), clearance: apart, ..NetClass::default() });
    out.rules.classes.extend(classes.into_iter().map(|c| NetClass { clearance: c.clearance.map(|own| apart.map_or(own, |a| own.min(a))), ..c }));
    out.rules.take_sizes_of_vias(&board);
    out.board = Some(board);
    out
}

/// A footprint, which is one file.
pub fn library(name: &str, data: &[u8]) -> Option<Library> {
    let root = tree::read(data)?;
    let copper = LayerSet::of(&[Layer::F_CU, Layer::B_CU]);
    let mut out = Library { source: PROGRAM.to_owned(), ..Library::default() };
    let mut all = Vec::new();
    let own = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let own = own.strip_suffix(".fp").unwrap_or(own);
    let many = root.iter().filter(|i| i.is("Element")).count() > 1;
    for e in root.iter().filter(|i| i.is("Element")) {
        let mut p = parts::read(e);
        p.turn = 0.0;
        let about = std::mem::take(&mut p.about);
        let mut f = parts::part(&p, format!("part-{}", all.len()), &Font::default(), &copper, &mut out.report);
        f.name = if many && !about.is_empty() { about.clone() } else { own.to_owned() };
        f.description = about;
        f.position = pt(0, 0);
        all.push(f);
    }
    (!all.is_empty()).then_some(())?;
    let defs = [Layer::F_CU, Layer::B_CU].map(|layer| LayerDef { layer, name: None, kind: LayerKind::Signal }).to_vec();
    let board = Board { nets: vec![String::new()], layers: defs, footprints: all, thickness: 1_600_000, ..Board::default() };
    out.add_footprints(board, Models::default());
    Some(out)
}

/// What a board calls its parts and nets.
pub fn names(data: &[u8]) -> Option<ecad_import::pair::Names> {
    let board = import("", data)?.board?;
    // Nets that got a name here would fit no schematic.
    let nets = board.nets.iter().map(String::as_str).filter(|n| !n.is_empty() && !n.starts_with("Net-(") && !n.starts_with("unnamed_net"));
    Some(ecad_import::pair::Names::new(true, board.footprints.iter().map(|f| f.reference()).filter(|r| !r.starts_with("UNK")), nets))
}
