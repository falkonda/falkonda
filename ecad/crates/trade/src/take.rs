//! Changes the schematic and the board: pins, footprint, place and tracks.

use crate::judge::Change;
use ecad_autoroute::route_soon;
use ecad_autoroute::wishes::Wishes;
use ecad_board::{Board, Layer, NetId};
use ecad_compute::{Compute, Watch};
use ecad_drc::{Finding, Kind, Severity};
use ecad_edit::EditError;
use ecad_geom::{Angle, Nm, Pt, Rect, pt};
use ecad_instead::{StandIn, Way, put};
use ecad_library::{Libraries, Symbol};
use ecad_mend::{Mender, strand};
use ecad_rules::Rules;
use ecad_schematic::{Audience, Design, Nets};
use ecad_sexpr::NodeId;
use ecad_shape::closed::courtyard;
use ecad_shape::item::pad_copper;
use ecad_shape::{Places, Shape};
use ecad_shops::need::places;
use ecad_update::Options;
use std::collections::{BTreeMap, BTreeSet};

pub const LABEL: &str = "Take another part";
/// How exactly curves are followed, in nanometres.
const CURVES: Nm = 5_000;
/// So far a part of another size may move, in steps, in nanometres.
const STEP: Nm = 500_000;
const STEPS: i32 = 12;

/// Puts the new part into the schematic, and the resistor that changes with it. One step to undo.
pub fn draw(design: &mut Design, reference: &str, new: &StandIn, symbol: &Symbol, change: Option<&Change>) -> Result<(), EditError> {
    design.as_one(LABEL, |design| {
        for place in places(design, &[reference.to_owned()]) {
            design.edit(place.page, LABEL, |e| put(e, place.symbol, new, &symbol.doc, &place.of_buying))?;
        }
        for c in change {
            for place in places(design, std::slice::from_ref(&c.reference)) {
                design.edit(place.page, LABEL, |e| {
                    e.set_field(place.symbol, "Value", &c.to)?;
                    // Its order number is that of the old value.
                    let page = e.page();
                    let symbol = page.symbols.iter().find(|s| s.node == place.symbol);
                    let old = symbol.iter().flat_map(|s| &s.fields).filter(|f| place.of_buying.iter().any(|n| *n == *f.name));
                    let old: Vec<NodeId> = old.map(|f| f.node).collect();
                    if old.is_empty() { Ok(()) } else { e.delete(&old) }
                })?;
            }
        }
        Ok(())
    })
}

/// Brings the board up to the schematic: values, nets and the new footprint at the old place.
pub fn bring(board: &mut Board, design: &Design, libraries: &Libraries, is_replaced: bool) -> Result<(), String> {
    let components = design.components(&Nets::new(design), Audience::Board);
    let options = Options { replace_footprints: is_replaced, ..Options::default().for_design(design) };
    let report = ecad_update::apply(board, &components, &design.variants(), libraries, &options).map_err(|e| e.to_string())?;
    match report.notes.iter().find(|n| n.kind.is_error()) {
        Some(note) => Err(note.to_string()),
        None => Ok(()),
    }
}

/// What the board says about itself after the change.
#[derive(Clone, Debug, Default)]
pub struct Laid {
    /// Tracks and vias that went and came.
    pub gone: usize,
    pub new: usize,
    /// Mistakes that were not there before, in words, and connections that found no way.
    pub mistakes: Vec<String>,
    pub open: usize,
}

type Key = (Kind, Vec<String>);

fn key(f: &Finding<Kind>) -> Key {
    let mut all: Vec<String> = f.items.iter().map(|i| i.uuid.clone()).collect();
    all.sort();
    (f.kind, if f.kind == Kind::UnconnectedItems { Vec::new() } else { all })
}

fn tally<'a>(all: impl Iterator<Item = &'a Finding<Kind>>) -> BTreeMap<Key, usize> {
    let mut out = BTreeMap::new();
    // Names and lines that are printed over each other wait for another day.
    all.filter(|f| f.severity == Severity::Error || f.kind == Kind::UnconnectedItems).for_each(|f| *out.entry(key(f)).or_default() += 1);
    out
}

/// The same with the nets that touching gives to tracks.
fn findings(board: &Board) -> Vec<Finding<Kind>> {
    let found = ecad_drc::check(board.clone(), false).findings;
    found.into_iter().filter(|f| f.excluded.is_none()).collect()
}

/// Lays the tracks of a part anew whose pins or whose footprint changed. `old` is the board before.
pub fn lay(board: &mut Board, old: &Board, reference: &str, way: Way, compute: &Compute, watch: &Watch) -> Result<Laid, String> {
    let say = |e: EditError| e.to_string();
    let was = old.footprint(reference).ok_or("it is not on the board")?;
    let known = tally(findings(old).iter());
    let mut out = Laid::default();
    if way == Way::Package {
        settle(board, old, reference).map_err(say)?;
    }
    let part = board.footprint(reference).ok_or("it is not on the board any more")?;
    // The nets whose pads are not where they were.
    let shape = |p: &ecad_board::Pad| (p.position, p.number.clone());
    let before: BTreeMap<_, NetId> = was.pads.iter().map(|p| (shape(p), p.net)).collect();
    let name = |b: &Board, n: NetId| b.nets[n.0 as usize].clone();
    let is_moved = |p: &&ecad_board::Pad| way == Way::Package || before.get(&shape(p)).is_none_or(|n| name(old, *n) != name(board, p.net));
    let moved: Vec<&ecad_board::Pad> = part.pads.iter().filter(is_moved).collect();
    if !moved.is_empty() {
        let nets: BTreeSet<NetId> = moved.iter().map(|p| p.net).filter(|n| *n != NetId::NONE).collect();
        let gone = wrong(board, old, was, &moved);
        out.gone = gone.len();
        if !gone.is_empty() {
            board.edit(LABEL, |e| e.delete(&gone)).map_err(say)?;
        }
        refill(board).map_err(say)?;
        let count = board.tracks.len() + board.vias.len();
        let named: Vec<String> = nets.iter().map(|n| name(board, *n)).collect();
        let (own, _) = Wishes::of(board);
        let wishes = Wishes { only: named, no_ground_vias: true, no_supply_areas: true, ..own };
        let rules = Rules::load(board, &Places::new(board));
        route_soon(board, &rules, &wishes, compute, watch).copper.add_to(board).map_err(say)?;
        refill(board).map_err(say)?;
        *board = mended(board.clone(), &known, compute, watch);
        refill(board).map_err(say)?;
        out.new = (board.tracks.len() + board.vias.len()).saturating_sub(count);
    }
    for (f, more) in left(&findings(board), &known) {
        match f.kind {
            Kind::UnconnectedItems => out.open += more,
            _ => out.mistakes.push(f.message.clone()),
        }
    }
    Ok(out)
}

/// Those of which there are more than before, with how many more.
fn left<'a>(now: &'a [Finding<Kind>], known: &BTreeMap<Key, usize>) -> Vec<(&'a Finding<Kind>, usize)> {
    let count = tally(now.iter());
    let more = count.iter().filter_map(|(k, n)| Some((k, n.checked_sub(known.get(k).copied().unwrap_or(0)).filter(|n| *n > 0)?)));
    more.filter_map(|(k, n)| Some((now.iter().find(|f| key(f) == *k)?, n))).collect()
}

/// Repairs what the change broke, and nothing else.
fn mended(board: Board, known: &BTreeMap<Key, usize>, compute: &Compute, watch: &Watch) -> Board {
    let mut mender = Mender::new(board);
    let mut tried: Vec<Key> = Vec::new();
    while !watch.is_stopped() {
        let now: Vec<Finding<Kind>> = mender.findings().cloned().collect();
        let all = left(&now, known);
        let Some((next, _)) = all.into_iter().find(|(f, _)| ecad_mend::can_help(f.kind) && !tried.contains(&key(f))) else { break };
        tried.push(key(next));
        if let Ok(done) = mender.mend(next, compute, watch) {
            mender = Mender::new(done.board);
        }
    }
    mender.board().clone()
}

fn refill(board: &mut Board) -> Result<(), EditError> {
    if board.zones.iter().all(|z| z.keepout.is_some()) {
        return Ok(());
    }
    let poured = ecad_fill::refill(board.clone());
    board.edit("Fill zones", |e| poured.store(e))
}

/// The ways of tracks that lead to where a pad was, or that now touch a pad of another net.
fn wrong(board: &Board, old: &Board, was: &ecad_board::Footprint, moved: &[&ecad_board::Pad]) -> Vec<NodeId> {
    let copper = |p: &ecad_board::Pad, l: Layer| if p.layers.contains(l) { pad_copper(p, p.stack.on(l), CURVES) } else { Vec::new() };
    let layers: Vec<Layer> = board.layers.iter().map(|l| l.layer).filter(|l| l.is_copper()).collect();
    let rules = Rules::load(board, &ecad_rules::NoShapes);
    let gap = |n: NetId| rules.net_class(n).get(ecad_rules::Size::Clearance).unwrap_or(200_000);
    let net = |b: &Board, n: NetId| b.nets[n.0 as usize].clone();
    let mut out: BTreeSet<NodeId> = BTreeSet::new();
    let mut check = |node: NodeId, own: NetId, shape: &Shape, layer: Option<Layer>, locked: bool| {
        if locked || out.contains(&node) {
            return;
        }
        let on = |l: &&Layer| layer.is_none_or(|own| own == **l);
        let own_name = net(board, own);
        let hits = layers.iter().filter(on).any(|&l| {
            let short = moved.iter().any(|p| p.net != own && copper(p, l).iter().any(|s| s.touches(shape, gap(own).max(gap(p.net)))));
            // What led to the old pad leads nowhere now, unless a pad of its net lies there again.
            let left = || {
                was.pads.iter().filter(|p| net(old, p.net) == own_name && copper(p, l).iter().any(|s| s.touches(shape, 0))).any(|p| {
                    !moved.iter().any(|m| m.net == own && copper(m, l).iter().any(|s| s.touches(shape, 0) && s.touches(&Shape::Circle { center: p.position, radius: 1 }, 0)))
                })
            };
            short || left()
        });
        if hits {
            out.extend(strand(board, node));
            out.insert(node);
        }
    };
    for t in &board.tracks {
        check(t.node, t.net, &Shape::track(t.start, t.end, t.width), Some(t.layer), t.locked);
    }
    for v in &board.vias {
        check(v.node, v.net, &Shape::Circle { center: v.position, radius: v.size_on(v.top) / 2 }, None, v.locked);
    }
    // Areas around the pads of a supply were laid for the old ones.
    let areas = board.zones.iter().filter(|z| z.teardrop.is_some() && moved.iter().any(|p| p.net == z.net));
    out.into_iter().chain(areas.map(|z| z.node)).collect()
}

/// Turns and shifts a part of another size so that it has room and its pads come close to what they are joined with.
fn settle(board: &mut Board, old: &Board, reference: &str) -> Result<(), EditError> {
    let (Some(part), Some(was)) = (board.footprint(reference), old.footprint(reference)) else { return Ok(()) };
    let side = if part.side == Layer::B_CU { Layer::B_COURTYARD } else { Layer::F_COURTYARD };
    let node = part.node;
    let own = bounds(part, side);
    let others: Vec<Rect> = board.footprints.iter().filter(|f| f.node != node).filter(|f| f.side == part.side || f.pads.iter().any(|p| p.drill.is_some())).map(|f| bounds(f, if f.side == Layer::B_CU { Layer::B_COURTYARD } else { Layer::F_COURTYARD })).collect();
    let edge = ecad_shape::closed::board_area(board, CURVES);
    let edge = if edge.is_good { edge.area.bounds() } else { Rect::EMPTY };
    let gap = Rules::load(board, &ecad_rules::NoShapes).settings.setup.edge_clearance;
    // Where the old pads of each net were: there the tracks end.
    let ends: BTreeMap<String, Vec<Pt>> = was.pads.iter().fold(BTreeMap::new(), |mut all, p| {
        all.entry(old.nets[p.net.0 as usize].clone()).or_insert_with(Vec::new).push(p.position);
        all
    });
    let at = part.transform.translate;
    let pads: Vec<(Pt, &[Pt])> = part.pads.iter().filter_map(|p| Some((p.position, ends.get(&board.nets[p.net.0 as usize])?.as_slice()))).collect();
    let turned = |p: Pt, turns: i32| {
        let d = p - at;
        at + match turns { 0 => d, 1 => pt(d.y, -d.x), 2 => pt(-d.x, -d.y), _ => pt(-d.y, d.x) }
    };
    let mut best: Option<(f64, i32, Pt)> = None;
    for turns in 0..4 {
        let corners = Rect::of([turned(own.min, turns), turned(own.max, turns)]);
        for (x, y) in (-STEPS..=STEPS).flat_map(|x| (-STEPS..=STEPS).map(move |y| (x, y))) {
            let by = pt(x * STEP, y * STEP);
            let room = Rect::of([corners.min + by, corners.max + by]);
            if others.iter().any(|o| overlaps(o, &room)) || !edge.is_empty() && !holds(&edge, &room, gap) {
                continue;
            }
            let way = |(p, ends): &(Pt, &[Pt])| ends.iter().map(|e| (turned(*p, turns) + by).distance(*e)).fold(f64::INFINITY, f64::min);
            let cost = pads.iter().map(way).sum::<f64>() + by.distance(pt(0, 0)) * 0.5;
            if best.is_none_or(|b| cost < b.0) {
                best = Some((cost, turns, by));
            }
        }
    }
    let Some((_, turns, by)) = best else { return Ok(()) };
    board.edit(LABEL, |e| {
        if turns != 0 {
            e.rotate(&[node], at, Angle(f64::from(turns) * 90.0))?;
        }
        if by == pt(0, 0) { Ok(()) } else { e.translate(&[node], by) }
    })
}

fn overlaps(a: &Rect, b: &Rect) -> bool {
    a.min.x < b.max.x && b.min.x < a.max.x && a.min.y < b.max.y && b.min.y < a.max.y
}

fn holds(a: &Rect, b: &Rect, gap: Nm) -> bool {
    b.min.x >= a.min.x + gap && b.min.y >= a.min.y + gap && b.max.x <= a.max.x - gap && b.max.y <= a.max.y - gap
}

/// The room that a part needs, by its courtyard or else its pads.
fn bounds(f: &ecad_board::Footprint, side: Layer) -> Rect {
    let yard = courtyard(f, side);
    let yard = if yard.is_good { yard.area.bounds() } else { Rect::EMPTY };
    if yard.is_empty() { ecad_update::extent(f) } else { yard }
}
