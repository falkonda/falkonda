//! Makes one of our boards out of the text file of one.

mod copper;
mod drawings;
mod layers;
mod pads;
pub mod parts;
mod rules;

use crate::names;
use crate::text::{self, Letters};
use crate::tree::Node;
use ecad_geom::{Pt, pt};
use ecad_import::board::*;
use ecad_import::{Level, Report, Rules};
use ecad_poly::PolySet;
use layers::{Layers, number};
use pads::Style;
use std::collections::{BTreeMap, HashMap};

pub struct Converted {
    pub board: Board,
    pub rules: Rules,
    pub report: Report,
}

pub struct Converter<'a> {
    root: &'a Node,
    header: Option<&'a Node>,
    pub layers: Layers,
    board: Board,
    pub report: Report,
    pads: HashMap<&'a str, Style>,
    vias: HashMap<&'a str, Style>,
    pub letters: HashMap<String, Letters>,
    /// The least distance between things of two nets.
    near: ecad_geom::Nm,
    /// What is drawn on planes.
    gaps: Vec<(PolySet, Layer)>,
    /// Our nets by theirs.
    nets: HashMap<String, Net>,
    /// Words that are not known, with how often they are there.
    unknown: BTreeMap<String, usize>,
}

pub fn convert(root: &Node) -> Converted {
    let mut c = Converter::new(root);
    c.nets();
    c.parts();
    c.drawings();
    c.ties();
    c.copper();
    c.dimensions();
    let had_nets = c.board.nets.len() > 1;
    let found = c.board.find_nets();
    if found > 0 {
        let text = if had_nets { "Copper without a net that joins pads without one. These are nets now, with a name like Net-(R1-Pad1)" } else { "The file has no nets. What copper joins is one net now, with a name like Net-(R1-Pad1)" };
        c.report.item(Level::Changed, text, format!("{found} nets"));
    }

    let rules
 = c.rules();
    c.untold();
    Converted { board: c.board, rules, report: c.report }
}

impl<'a> Converter<'a> {
    /// The board without anything on it, for a library.
    pub fn finish(mut self) -> (Board, Report) {
        self.untold();
        (self.board, self.report)
    }

    pub fn new(root: &'a Node) -> Converter<'a> {
        let mut report = Report::default();
        let layers = Layers::read(root, &mut report);
        let header = root.all("pcbdesign").find_map(|d| d.get("pcbdesignheader"));
        let length = |name: &str| header.and_then(|h| h.length(name));
        let styles = |name: &'static str| root.all("library").flat_map(move |l| l.all(name)).map(|s| (s.text(0), Style::read(s))).collect();
        let origin = header.and_then(|h| h.at(&["griddfns", "relorigin", "pt"])).or(header.and_then(|h| h.at(&["griddfns", "absorigin", "pt"])));
        let board = Board {
            nets: vec![String::new()],
            precision: 100,
            thickness: 1_600_000,
            layers: layers.defs.clone(),
            mask_margin: length("solderswell").unwrap_or(0),
            // Theirs says how much smaller it is.
            paste_margin: -length("pasteswell").unwrap_or(0),
            tented: (true, true),
            origin: origin.map(Node::point).filter(|p| *p != pt(0, 0)),
            title: title(root, header),
            ..Board::default()
        };
        Converter {
            root,
            header,
            layers,
            board,
            report,
            pads: styles("padstyledef"),
            vias: styles("viastyledef"),
            letters: text::letters(root),
            near: Converter::nearest(root),
            gaps: Vec::new(),
            nets: HashMap::new(),
            unknown: BTreeMap::new(),
        }
    }

    fn design(&self) -> impl Iterator<Item = &'a Node> + use<'a> {
        self.root.all("pcbdesign").flat_map(|d| &d.nodes)
    }

    /// Everything with a name that is on no layer of its own.
    fn drawn_all(&self, name: &str) -> Vec<&'a Node> {
        self.design().filter(|n| n.name == "multilayer").flat_map(|m| &m.nodes).filter(|n| n.name == name).collect()
    }

    /// Everything with a name that is on a layer.
    fn drawn_on(&self, name: &str) -> Vec<(&'a Node, Layer)> {
        let layers = self.design().filter(|n| n.name == "layercontents");
        let on = |l: &'a Node| {
            // Found once: the search goes through everything on the layer.
            let layer = self.layers.of(number(l));
            l.nodes.iter().filter(|n| n.name == name).map(move |n| (n, layer))
        };
        layers.flat_map(on).collect()
    }

    fn nets(&mut self) {
        for n in self.root.all("netlist").flat_map(|l| l.all("net")) {
            self.net(n.text(0));
        }
    }

    fn net(&mut self, name: &str) -> Net {
        if name.trim().is_empty() {
            return 0;
        }
        if let Some(net) = self.nets.get(name) {
            return *net;
        }
        let net = self.board.net(&names::net(name));
        self.nets.insert(name.to_owned(), net);
        net
    }

    fn unknown(&mut self, n: &Node) {
        *self.unknown.entry(n.name.clone()).or_default() += 1;
    }

    /// What is in the file and not in our board.
    fn untold(&mut self) {
        const DONE: [&str; 19] = [
            "layernumref", "line", "arc", "triplepointarc", "pcbpoly", "poly", "boardoutlineobj", "text", "attr", "copperpour95", "planeobj",
            "polykeepout", "linekeepout", "polycutout", "dimension", "pattern", "pad", "via", "fromto",
        ];
        // Points for machines and marks that say nothing about the board.
        const MARKS: [&str; 5] = ["refpoint", "infopoint", "gluepoint", "pickpoint", "testpoint"];
        for n in self.design().filter(|n| matches!(n.name.as_str(), "multilayer" | "layercontents")).flat_map(|m| &m.nodes) {
            if !DONE.contains(&n.name.as_str()) {
                *self.unknown.entry(n.name.clone()).or_default() += 1;
            }
        }
        for (name, count) in std::mem::take(&mut self.unknown) {
            let (level, text) = match name.as_str() {
                parts::OTHER_KEEPOUTS => (Level::Info, "Areas that keep printed letters away, which our boards do not have"),
                n if MARKS.contains(&n) => (Level::Info, "Points for machines and errors, which our boards do not have"),
                "table" | "metafile" | "detail" | "diagram" => (Level::Lost, "Tables and pictures"),
                "room" => (Level::Lost, "Rooms, which say where parts are to be placed"),
                _ => (Level::Lost, "Things in the file that are not known"),
            };
            self.report.item(level, text, format!("{name} ({count})"));
        }
    }
}

pub fn title(root: &Node, header: Option<&Node>) -> TitleBlock {
    let info = header.and_then(|h| h.get("designinfo"));
    let field = |name: &str, old: &str| {
        let sets = info.into_iter().flat_map(|i| i.all("fieldset")).flat_map(|s| s.all("fielddef"));
        let own = sets.filter(|f| f.text(0).eq_ignore_ascii_case(name)).map(|f| f.text(1).trim()).find(|v| !v.is_empty());
        own.or(info.map(|i| i.word(old).trim())).unwrap_or_default().to_owned()
    };
    let stamp = root.at(&["asciiheader", "timestamp"]);
    let date = field("Date", "designdate");
    let known = ["Title", "Date", "Time", "Revision", "Company Name"];
    let others = info.into_iter().flat_map(|i| i.all("fieldset")).flat_map(|s| s.all("fielddef"));
    TitleBlock {
        title: field("Title", "designtitle"),
        date: match stamp {
            Some(t) if date.is_empty() && t.int(0) > 1980 => format!("{:04}-{:02}-{:02}", t.int(0), t.int(1), t.int(2)),
            _ => date,
        },
        revision: field("Revision", "designrevision"),
        company: field("Company Name", "designcompany"),
        comments: others.filter(|f| !known.contains(&f.text(0)) && !f.text(1).trim().is_empty()).map(|f| format!("{}: {}", f.text(0), f.text(1).trim())).take(9).collect(),
    }
}

/// The place of something as one reads it in the report.
pub fn said(p: Pt) -> String {
    format!("{}, {} mm", ecad_geom::format_mm(p.x), ecad_geom::format_mm(-p.y))
}
