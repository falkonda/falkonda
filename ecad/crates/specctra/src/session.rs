//! Reads the tracks that another router laid.

use crate::{via_of, word};
use ecad_autoroute::{Copper, NewTrack, NewVia, loose_copper};
use ecad_board::{Board, Edit, EditError, Layer, NetId, ViaKind};
use ecad_geom::{Nm, Pt, round};
use ecad_rules::{Rules, Size};
use ecad_sexpr::{Doc, NodeId};
use std::collections::HashMap;

/// Other routers count in tenths of a micrometre. Ends this close to a pad, a via or a locked track are meant to be on it.
const NEAR: f64 = 1_000.0;

pub struct Session {
    pub copper: Copper,
    pub says: Vec<String>,
}

/// The tracks and vias of a `.ses` for this board, which has these rules.
pub fn session(board: &Board, rules: &Rules, text: &str) -> Result<Session, String> {
    let doc = Doc::parse(text).map_err(|e| format!("it can't be read: {e}"))?;
    let root = doc.root();
    if doc.head(root) != Some("session") {
        return Err("it is no session of a router (.ses)".to_owned());
    }
    let routes = doc.find(root, "routes").ok_or("there are no tracks in it")?;
    let numbers = |id: NodeId| -> Vec<f64> { doc.args(id).filter_map(|a| doc.text(a).parse().ok()).collect() };
    let text_of = |id: NodeId| doc.text(id).trim_matches('"').to_owned();
    // `(resolution um 10)` has ten steps in a micrometre.
    let scale = doc.find(routes, "resolution").or_else(|| doc.find(root, "resolution")).ok_or("it doesn't say in which unit it counts")?;
    let unit = doc.arg(scale, 0).map(text_of).unwrap_or_default();
    let of_unit = match unit.as_str() {
        "um" => 1e3,
        "mm" => 1e6,
        "cm" => 1e7,
        "mil" => 25_400.0,
        "inch" => 25_400_000.0,
        other => return Err(format!("it counts in {other}, which is no unit")),
    };
    let steps = numbers(scale).first().copied().filter(|s| *s > 0.0).ok_or("it doesn't say in which unit it counts")?;
    let step = of_unit / steps;
    let at = |x: f64, y: f64| Pt { x: round(x * step), y: round(-y * step) };

    let copper: Vec<&ecad_board::LayerDef> = board.layers.iter().filter(|l| l.layer.is_copper()).collect();
    let layers: HashMap<String, Layer> = copper.iter().flat_map(|l| [Some(l.layer.name().to_string()), l.user_name.clone()].into_iter().flatten().map(|n| (n, l.layer))).collect();
    let nets: HashMap<String, NetId> = board.nets.iter().enumerate().map(|(i, n)| (word(n), NetId(i as u32))).collect();
    let fixed: Vec<Pt> = board.footprints.iter().flat_map(|f| f.pads.iter().map(|p| p.position)).chain(board.vias.iter().filter(|v| v.locked).map(|v| v.position)).chain(board.tracks.iter().filter(|t| t.locked).flat_map(|t| [t.start, t.end])).collect();
    let mut places: HashMap<[i32; 2], Vec<Pt>> = HashMap::new();
    let cell = |p: Pt| [p.x.div_euclid(10_000), p.y.div_euclid(10_000)];
    for p in fixed {
        places.entry(cell(p)).or_default().push(p);
    }
    let exact = |p: Pt| -> Pt {
        let [x, y] = cell(p);
        let near = (-1..=1).flat_map(|i| (-1..=1).map(move |j| [x + i, y + j])).filter_map(|c| places.get(&c)).flatten();
        near.copied().filter(|q| distance(*q, p) <= NEAR).min_by(|a, b| distance(*a, p).total_cmp(&distance(*b, p))).unwrap_or(p)
    };

    let mut out = Copper::default();
    let (mut lost, mut unread) = (Vec::new(), 0);
    let network = doc.find(routes, "network_out").ok_or("there are no tracks in it")?;
    for net in doc.find_all(network, "net") {
        let called = doc.arg(net, 0).map(text_of).unwrap_or_default();
        let Some(&id) = nets.get(&called) else {
            lost.push(called);
            continue;
        };
        for wire in doc.find_all(net, "wire") {
            let Some(path) = doc.find(wire, "path") else {
                unread += 1;
                continue;
            };
            let name = doc.arg(path, 0).map(text_of).unwrap_or_default();
            let &layer = layers.get(&name).ok_or_else(|| format!("this board has no layer {name}: the file belongs to another one"))?;
            let all: Vec<f64> = doc.args(path).skip(1).filter_map(|a| doc.text(a).parse().ok()).collect();
            let Some((width, points)) = all.split_first() else { continue };
            let points: Vec<Pt> = points.as_chunks::<2>().0.iter().map(|&[x, y]| exact(at(x, y))).collect();
            let width = round(width * step);
            if width <= 0 || points.iter().any(|p| is_far(*p)) {
                return Err("a track in it has no width, or lies metres away".to_owned());
            }
            for p in points.windows(2).filter(|p| p[0] != p[1]) {
                out.tracks.push(NewTrack { a: p[0], b: p[1], width, layer, net: id });
            }
        }
        for via in doc.find_all(net, "via") {
            let kind = doc.arg(via, 0).map(text_of).unwrap_or_default();
            // KiCad's names are like ours. A second number behind it stands for a copy.
            let ([from, to], width, drill) = via_of(kind.split("_um").next().map(|k| format!("{k}_um")).unwrap_or_default().as_str()).ok_or_else(|| format!("nobody knows how large a via called {kind} is"))?;
            let all = numbers(via);
            let [.., x, y] = all[..] else { return Err("a via in it has no place".to_owned()) };
            let place = exact(at(x, y));
            if is_far(place) {
                return Err("a via in it lies metres away".to_owned());
            }
            let ends = copper.get(from).zip(copper.get(to)).ok_or("this board has fewer layers than the file")?;
            let is_through = from == 0 && to + 1 == copper.len();
            let kind = if from > 0 && to + 1 < copper.len() { ViaKind::Buried } else { ViaKind::Blind };
            let short = (!is_through).then_some((ends.0.layer, ends.1.layer, kind));
            out.vias.push(NewVia { at: place, width, drill, net: id, in_pad: None, short });
        }
    }
    // Locked copper comes back with the rest, and is there already.
    out.tracks.retain(|n| {
        let same = board.tracks.iter().filter(|t| t.locked && t.net == n.net && t.layer == n.layer);
        !same.into_iter().any(|t| on_line(n.a, t) && on_line(n.b, t))
    });
    out.vias.retain(|n| !board.vias.iter().any(|v| v.locked && v.net == n.net && distance(v.position, n.at) <= NEAR));

    let mut says = Vec::new();
    if !lost.is_empty() {
        says.push(format!("{} nets of it are not on this board, such as {}", lost.len(), lost[0]));
    }
    if unread > 0 {
        says.push(format!("{unread} pieces of copper that are no tracks are left out"));
    }
    // Freerouting does that between close pins without asking.
    let least = |net: NetId| rules.settings.setup.track_width.min(rules.net_class(net).get(Size::TrackWidth).unwrap_or(Nm::MAX));
    let thin = out.tracks.iter().filter(|t| t.width < least(t.net)).count();
    if thin > 0 {
        says.push(format!("{thin} tracks are thinner than the rules of this board allow. The design rule check shows them"));
    }
    if out.tracks.is_empty() && out.vias.is_empty() {
        return Err(says.into_iter().next().unwrap_or_else(|| "there are no new tracks in it".to_owned()));
    }
    Ok(Session { copper: out, says })
}

impl Session {
    /// Puts the tracks in the place of those that are not locked.
    pub fn put(&self, e: &mut Edit, board: &Board) -> Result<(), EditError> {
        e.delete(&loose_copper(board))?;
        self.copper.store(e, &board.nets)
    }
}

fn is_far(p: Pt) -> bool {
    p.x.unsigned_abs().max(p.y.unsigned_abs()) > 2_000_000_000
}

fn distance(a: Pt, b: Pt) -> f64 {
    (f64::from(a.x) - f64::from(b.x)).hypot(f64::from(a.y) - f64::from(b.y))
}

/// Whether a place is on a locked track. Curves come back as many short lines.
fn on_line(p: Pt, t: &ecad_board::Track) -> bool {
    let near = match t.arc() {
        Some(arc) => ecad_shape::ArcLine::drawn(arc, t.width).nearest(p),
        None => {
            let [x, y, a, b] = [t.start.x, t.start.y, t.end.x, t.end.y].map(f64::from);
            let (u, v) = (a - x, b - y);
            let k = (((f64::from(p.x) - x) * u + (f64::from(p.y) - y) * v) / (u * u + v * v).max(1.0)).clamp(0.0, 1.0);
            Pt { x: round(x + k * u), y: round(y + k * v) }
        }
    };
    distance(near, p) <= NEAR.max(f64::from(6_000 as Nm) * f64::from(u8::from(t.mid.is_some())))
}
