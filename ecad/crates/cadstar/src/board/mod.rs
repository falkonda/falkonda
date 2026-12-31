//! Makes one of our boards out of an archive.

mod copper;
mod drawings;
mod layers;
mod pads;
pub mod parts;
mod rules;

use crate::path::{Frame, nm};
use crate::text::{self, Letters};
use crate::tree::Node;
use ecad_geom::{Nm, Pt, pt};
use ecad_import::board::*;
use ecad_import::{Level, Report, Rules};
use layers::Layers;
use pads::Code;
use std::collections::{HashMap, HashSet};

/// Where the texts of a new part go that the archive says nothing about.
pub const ABSENT: &str = "(CTF_OLD_NAME_INVALID)";

pub struct Converted {
    pub board: Board,
    pub rules: Rules,
    pub report: Report,
}

pub struct Converter<'a> {
    root: &'a Node,
    pub version: i64,
    pub layers: Layers,
    board: Board,
    pub report: Report,
    pub pads: HashMap<&'a str, Code>,
    /// Names of kinds of pads, for the report.
    pad_names: HashMap<&'a str, &'a str>,
    vias: HashMap<&'a str, Code>,
    /// Widths of lines by their kinds, of drawings and of copper.
    pub lines: HashMap<&'a str, Nm>,
    pub letters: HashMap<String, Letters>,
    /// What each kind of attribute is called.
    pub attributes: HashMap<&'a str, &'a str>,
    /// Our nets by theirs.
    nets: HashMap<&'a str, Net>,
    groups: HashMap<&'a str, usize>,
    /// What the report has already.
    told: HashSet<String>,
}

/// The version of the format.
pub fn version(root: &Node) -> i64 {
    root.at(&["HEADER", "FORMAT"]).map_or(0, |f| f.int(2))
}

/// The names of all attributes by their ids.
pub fn attribute_names(root: &Node) -> HashMap<&str, &str> {
    let codes = root.at(&["ASSIGNMENTS", "CODEDEFS"]);
    codes.into_iter().flat_map(|c| c.all("ATTRNAME")).map(|a| (a.text(0), a.text(1))).collect()
}

pub fn convert(root: &Node) -> Converted {
    let mut c = Converter::new(root);
    c.nets();
    c.parts();
    c.outline();
    c.routes();
    c.copper();
    c.areas();
    c.drawings();
    c.dimensions();
    c.untold();
    let rules = c.rules();
    Converted { board: c.board, rules, report: c.report }
}

/// The name of a net. Those without one are called by their number, as CADSTAR shows them.
pub fn net_name(n: &Node) -> String {
    match n.get("SIGNAME").map(|s| s.text(0).trim()) {
        Some(name) if !name.is_empty() => ecad_import::letters::net(&bars(name)),
        _ => format!("${}", n.get("SIGNUM").map_or("", |s| s.text(0))),
    }
}

/// A bar over letters is a quote on each side of them.
pub fn bars(name: &str) -> String {
    let count = name.matches('\'').count();
    if count < 2 {
        return name.to_owned();
    }
    let mut out = String::new();
    let mut open = false;
    let mut left = count;
    for c in name.chars() {
        if c != '\'' {
            out.push(c);
            continue;
        }
        left -= 1;
        if open {
            out.push('}');
        } else if left > 0 {
            out.push_str("~{");
        } else {
            out.push(c);
            continue;
        }
        open = !open;
    }
    out
}

impl<'a> Converter<'a> {
    pub fn new(root: &'a Node) -> Converter<'a> {
        static NONE: Node = Node { name: String::new(), atoms: Vec::new(), nodes: Vec::new() };
        let mut report = Report::default();
        let layers = Layers::read(root, &mut report);
        let version = version(root);
        let codes = root.at(&["ASSIGNMENTS", "CODEDEFS"]).unwrap_or(&NONE);
        let widths = codes.all("LINECODE").chain(codes.all("COPPERCODE"));
        let origin = root.at(&["ASSIGNMENTS", "TECHNOLOGY", "DESIGNORIGIN"]);
        let title = root.at(&["HEADER", "JOBTITLE"]).map_or("", |t| t.text(0));
        let stamp = root.at(&["HEADER", "TIMESTAMP"]);
        let board = Board {
            nets: vec![String::new()],
            precision: 100,
            thickness: if layers.thickness > 0 { layers.thickness } else { 1_600_000 },
            layers: layers.defs.clone(),
            stackup: layers.stackup.clone(),
            origin: origin.map(|o| Frame::default().of(o)),
            title: TitleBlock {
                title: title.trim().to_owned(),
                date: stamp.map_or(String::new(), |t| format!("{:04}-{:02}-{:02}", t.int(0), t.int(1), t.int(2))),
                ..TitleBlock::default()
            },
            ..Board::default()
        };
        Converter {
            root,
            version,
            layers,
            board,
            report,
            pads: codes.all("PADCODE").map(|p| (p.text(0), Code::read(p, version))).collect(),
            pad_names: codes.all("PADCODE").map(|p| (p.text(0), p.text(1))).collect(),
            vias: codes.all("VIACODE").map(|p| (p.text(0), Code::read(p, version))).collect(),
            lines: widths.map(|l| (l.text(0), nm(l.int(2)).max(0))).collect(),
            letters: text::letters(codes),
            attributes: attribute_names(root),
            nets: HashMap::new(),
            groups: HashMap::new(),
            told: HashSet::new(),
        }
    }

    fn layout(&self) -> impl Iterator<Item = &'a Node> + use<'a> {
        self.root.all("LAYOUT").flat_map(|l| &l.nodes)
    }

    fn every(&self, name: &'a str) -> impl Iterator<Item = &'a Node> + use<'a> {
        self.layout().filter(move |n| n.name == name)
    }

    pub fn width(&self, code: &str) -> Nm {
        self.lines.get(code).copied().unwrap_or(0)
    }

    fn nets(&mut self) {
        for g in self.every("GROUP") {
            self.groups.insert(g.text(0), self.board.groups.len());
            self.board.groups.push(g.text(1).to_owned());
        }
        for n in self.every("NET") {
            let net = self.board.net(&net_name(n));
            self.nets.insert(n.text(0), net);
        }
    }

    fn net(&self, id: &str) -> Net {
        self.nets.get(id).copied().unwrap_or(0)
    }

    fn group(&self, n: &Node) -> Option<usize> {
        self.groups.get(n.get("GROUPREF")?.text(0)).copied()
    }

    fn outline(&mut self) {
        for b in self.every("BOARD") {
            let Some(shape) = crate::path::Shape::of(b, Frame::default()) else { continue };
            let width = self.width(b.text(1)).clamp(10_000, 200_000);
            for g in shape.paths().flat_map(|p| p.lines()) {
                self.board.drawings.push(Drawing::line(g, width, Layer::EDGE));
            }
        }
    }

    fn routes(&mut self) {
        for n in self.every("NET") {
            let net = self.net(n.text(0));
            for v in n.all("VIA") {
                self.via(v, net);
            }
            for c in n.all("CONN") {
                let locked = c.at(&["ROUTE", "FIX"]).is_some();
                let group = self.group(c);
                for r in c.all("ROUTE") {
                    self.route(r, net, locked, group, c.text(2));
                }
            }
        }
        // Two connections can share a part of their way.
        let mut seen = std::collections::HashSet::new();
        let key = |p: Pt| (p.x, p.y);
        self.board.tracks.retain(|t| {
            let ends = (key(t.start).min(key(t.end)), key(t.start).max(key(t.end)));
            seen.insert((ends, t.mid.map(key), t.width, t.layer, t.net))
        });
    }

    fn route(&mut self, r: &Node, net: Net, locked: bool, group: Option<usize>, code: &str) {
        let layer = self.layers.of(r.text(0));
        if !layer.is_copper() {
            let text = "Tracks on a layer that is not copper";
            self.report.item(Level::Lost, text, self.board.nets[net].clone());
            return;
        }
        // The usual width of its net, for versions that do not say it.
        let codes = self.root.at(&["ASSIGNMENTS", "CODEDEFS"]);
        let usual = codes.and_then(|c| c.all("ROUTECODE").find(|w| w.text(0) == code)).map_or(0, |w| nm(w.int(2)));
        let mut width = usual;
        let mut points = Vec::new();
        for part in &r.nodes {
            match part.name.as_str() {
                "ROUTEWIDTH" => width = nm(part.int(0)),
                "PT" | "CWARC" | "ACWARC" | "CWSEMI" | "ACWSEMI" => points.push((width, part)),
                _ => {}
            }
        }
        for w in points.windows(2) {
            let last = |n: &Node| n.all("PT").last().cloned();
            let start = if w[0].1.name == "PT" { Some(w[0].1.clone()) } else { last(w[0].1) };
            let Some(start) = start else { continue };
            // One part by itself is a way with two ends.
            let two = Node { nodes: vec![start, w[1].1.clone()], ..Node::default() };
            let path = crate::path::Path::read(&two, Frame::default());
            for (mid, end) in &path.parts {
                self.board.tracks.push(Track {
                    start: path.start,
                    mid: *mid,
                    end: *end,
                    width: w[1].0.max(1_000),
                    layer,
                    net,
                    locked,
                    mask_opening: None,
                    group,
                });
            }
        }
    }

    fn via(&mut self, v: &Node, net: Net) {
        let position = Frame::default().of(v);
        let Some(code) = self.vias.get(v.text(1)) else {
            let text = "Vias of a kind that the file does not have";
            self.report.item(Level::Lost, text, self.board.nets[net].clone());
            return;
        };
        let (top, bottom) = self.span(v.text(2));
        let size = |l: &str| code.on(l).map_or(0, |f| f.copper.size.x);
        let copper = self.layers.copper_ids();
        let here: Vec<(Layer, Nm)> = copper.iter().map(|(l, id)| (*l, size(id))).collect();
        let largest = here.iter().map(|h| h.1).max().unwrap_or(0);
        let usual = here.iter().find(|h| h.0 == top).map_or(largest, |h| h.1);
        let size = if usual > 0 { usual } else { largest };
        let hole = code.hole.map_or(0, |h| h.0.y);
        // Copper of no size is one that is only there where something joins it.
        let is_bare = here.iter().any(|h| h.1 == 0);
        let covered = |i: usize| self.layers.mask[i].as_deref().is_some_and(|id| code.on(id).is_none());
        self.board.vias.push(Via {
            position,
            hole: hole.max(1_000),
            size: size.max(hole + 2_000),
            sizes: here.iter().filter(|h| h.1 > 0 && h.1 != size).copied().collect(),
            top,
            bottom,
            micro: false,
            net,
            locked: v.has("FIX"),
            tented: (Some(covered(0)), Some(covered(1))),
            filled: false,
            capped: false,
            unconnected: if is_bare { Unconnected::KeepEnds } else { Unconnected::Keep },
            group: self.group(v),
        });
    }

    /// The layers that a via joins, which it gives as physical ones.
    fn span(&self, pair: &str) -> (Layer, Layer) {
        let codes = self.root.at(&["ASSIGNMENTS", "CODEDEFS"]);
        let pair = codes.and_then(|c| c.all("LAYERPAIR").find(|p| p.text(0) == pair));
        let defs = self.root.at(&["ASSIGNMENTS", "LAYERDEFS"]);
        let find = |n: i64| {
            let is_it = |l: &&Node| l.get("ELEC").or(l.get("POWER")).is_some_and(|e| e.int(0) == n);
            Some(self.layers.of(defs?.all("LAYER").find(is_it)?.text(0)))
        };
        let ends = pair.and_then(|p| Some((find(p.int(2))?, find(p.int(3))?)));
        let deep = |l: Layer| self.layers.copper.iter().position(|c| *c == l);
        match ends {
            Some((a, b)) if a != b => if deep(a) < deep(b) { (a, b) } else { (b, a) },
            _ => (Layer::F_CU, Layer::B_CU),
        }
    }

    /// What is in the file and not in our board.
    fn untold(&mut self) {
        const KNOWN: [&str; 21] = [
            "NETSYNCH", "GROUP", "BOARD", "AREA", "COMP", "NET", "COPPER", "TEMPLATE", "FIGURE", "TEXT", "DOCSYMBOL",
            "DIMENSIONS", "ERRORMARK", "TRUNK", "VHIERARCHY", "DRILLTABLE", "REUSEBLOCK", "NOTESYNCH", "TESTLAND", "VIA", "PIN",
        ];
        let mut others: Vec<&str> = self.layout().map(|n| n.name.as_str()).filter(|n| !KNOWN.contains(n)).collect();
        others.sort_unstable();
        others.dedup();
        for name in others {
            self.report.item(Level::Lost, "Things in the file that are not known", name);
        }
        for _ in self.every("DRILLTABLE") {
            self.report.add(Level::Lost, "The table of drills, which KiCad makes anew (Place, Add Drill Table)");
        }
        for v in self.every("VHIERARCHY") {
            for v in v.all("VARIANT") {
                let id = v.text(0);
                let mut out: Vec<&str> = Vec::new();
                for c in self.every("COMP") {
                    if c.get("VCOMPMASTER").is_some_and(|m| m.text(1) == id && m.has("NOTFITTED")) {
                        out.push(c.text(1));
                    }
                }
                out.sort_unstable();
                let text = "Variants of the assembly, with the parts that they leave out. The board has all parts as the main one has them";
                self.report.item(Level::Lost, text, format!("{} ({})", v.text(2).trim(), out.join(", ")));
            }
        }
    }
}

/// The place of something as one reads it in the report.
pub fn said(p: Pt) -> String {
    let p = pt(p.x, -p.y);
    format!("{}, {} mm", ecad_geom::format_mm(p.x), ecad_geom::format_mm(p.y))
}
