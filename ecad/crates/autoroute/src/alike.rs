//! Equal circuits get equal tracks: channels, phases of a motor, lights in a row.
//!
//! It comes after a board is routed. Circuits that stand alike are looked up ([`ecad_repeat::standing_alike`]), the one
//! with the best tracks is chosen, and the others take these over, turned or mirrored. Nothing that is there already gives way
//! to them but tracks. Those that are in the way go, and what is open then is routed anew around the copies. If the board
//! is worse than before in the end, it stays as it was.

use crate::route::Router;
use crate::task::Task;
use crate::wishes::{Plan, Wishes};
use crate::world::{Piece, World};
use crate::{Copper, NewTrack, NewVia, Open, Outcome, Why, ends, fewer, route_task, stitch};
use ecad_board::{Board, EditError, NetId, Zone};
use ecad_compute::{Compute, Race, Watch};
use ecad_connect::Network;
use ecad_geom::{Nm, Pt, Rect, Vec2};
use ecad_repeat::{Layout, Same, Twin, Twins, Way, Wiring, same_copper, standing_alike};
use ecad_roles::Roles;
use ecad_rules::Rules;
use ecad_sexpr::NodeId;
use ecad_shape::Places;
use ecad_shape::item::Outlines;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

/// So many millimetres of track are as bad as a via, as in [`crate::fewer`].
const VIA: f64 = 12.0;
/// What each way out of a circuit costs, in millimetres of track, when the best one is chosen.
const WAY_OUT: f64 = 20.0;
/// What it costs if a copy cannot have one of the runs, as it needs one of its own then.
const BLOCKED: f64 = 10.0;
/// So many of the circuits with the best tracks are tried on all others.
const TRIED: usize = 4;
/// Alike tracks may cost so many times more on the whole board.
const WORTH_IT: f64 = 1.01;
/// All tries together may take this part of the steps that the whole board took, and ten times the `LEAST` in any case. One try may take `LEAST`.
const LEAST: u64 = 500_000;
const PART: u64 = 4;
/// The same for each track of a board that was routed before.
const STEPS: u64 = 5_000;
const MAX_ERROR: Nm = 5_000;

/// A circuit and those that got its tracks.
#[derive(Clone, Debug, PartialEq)]
pub struct Alike {
    pub name: String,
    pub copies: Vec<Copied>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Copied {
    pub name: String,
    /// How it lies compared with the first one, in words.
    pub way: String,
    pub same: Same,
    /// Why something is different, in words.
    pub why: Vec<String>,
}

impl Copied {
    /// From 0 to 1, where a via counts as much as 3 mm of track.
    pub fn share(&self) -> f64 {
        self.same.share(3e6)
    }

    /// How much is the same, and why the rest is not.
    pub fn words(&self) -> String {
        let Same { length, vias, same_vias, .. } = self.same;
        let way = if self.way.is_empty() { String::new() } else { format!("{}, ", self.way) };
        let why = if self.why.is_empty() { String::new() } else { format!(": {}", self.why.join(", ")) };
        // Each is counted from both sides.
        format!("{way}{:.0} % of {:.1} mm and {} of {} vias the same{why}", 100.0 * self.same.share(0.0), length / 2e6, same_vias.div_ceil(2), vias.div_ceil(2))
    }
}

/// Says in a line which circuits have equal tracks.
pub fn told(all: &[Alike]) -> Option<String> {
    /// So many circuits and groups are named.
    const NAMED: usize = 3;
    /// With less in common nobody would see it.
    const ALIKE: f64 = 0.5;
    let some = |names: &[&str], more: &str| match names {
        [one] => (*one).to_owned(),
        [all @ .., last] if names.len() <= NAMED + 1 => format!("{} and {last}", all.join(", ")),
        _ => format!("{} and {} {more}", names[..NAMED].join(", "), names.len() - NAMED),
    };
    let of = |a: &Alike| {
        let like: Vec<&Copied> = a.copies.iter().filter(|c| c.share() >= ALIKE && c.same.length > 0.0).collect();
        let names: Vec<&str> = like.iter().map(|c| &c.name[..]).collect();
        let share = like.iter().map(|c| c.share()).sum::<f64>() / names.len() as f64;
        let how = if like.iter().all(|c| c.same.is_all()) { "the same tracks as".to_owned() } else { format!("{:.0} % of their tracks like", (100.0 * share).floor()) };
        (!names.is_empty()).then(|| format!("{} {} {how} {}", some(&names, "others"), if names.len() == 1 { "has" } else { "have" }, a.name))
    };
    let found: Vec<String> = all.iter().filter_map(of).collect();
    let more = found.len().saturating_sub(NAMED);
    let more = if more > 0 { format!(", and so on for {more} more kinds of circuits") } else { String::new() };
    (!found.is_empty()).then(|| format!("Equal circuits: {}{more}", found[..found.len().min(NAMED)].join(". ")))
}

/// Something of copper, and what is known about it.
#[derive(Clone, Debug)]
struct Held<T> {
    is: T,
    /// It is a part of circuits that are alike, so it stays: whose it is.
    of: Option<Of>,
    /// It joins areas of copper.
    is_ground: bool,
}

/// A piece of the tracks of a circuit that is like others.
#[derive(Clone, Copy, Debug)]
struct Of {
    group: usize,
    /// The place in the group. The first one has nobody's tracks but its own.
    circuit: usize,
    is_first: bool,
    /// Nothing of what hangs together was left out, so it stays also if nothing leads on yet.
    is_whole: bool,
}

/// What a circuit does not get from the first one: the group, the place in it, the net, and for what it gives way.
type Banned = BTreeMap<(usize, usize, NetId), String>;

#[derive(Clone, Debug, Default)]
struct State {
    tracks: Vec<Held<NewTrack>>,
    vias: Vec<Held<NewVia>>,
}

impl State {
    fn of(out: &Outcome) -> State {
        let first = out.copper.vias.len() - out.ground_vias.min(out.copper.vias.len());
        let tracks = out.copper.tracks.iter().map(|t| Held { is: t.clone(), of: None, is_ground: false });
        let vias = out.copper.vias.iter().enumerate().map(|(i, v)| Held { is: v.clone(), of: None, is_ground: i >= first });
        State { tracks: tracks.collect(), vias: vias.collect() }
    }

    /// With the vias that join areas at the end, and how many these are.
    fn copper(&self) -> (Copper, usize) {
        let vias = |is_ground: bool| self.vias.iter().filter(move |v| v.is_ground == is_ground).map(|v| v.is.clone());
        let copper = Copper { tracks: self.tracks.iter().map(|t| t.is.clone()).collect(), vias: vias(false).chain(vias(true)).collect() };
        (copper, vias(true).count())
    }

}

fn piece_of_track(task: &Task, t: &NewTrack) -> Option<Piece> {
    let layer = task.layers.iter().position(|l| *l == t.layer)?;
    Some(Piece { net: t.net.0, layers: 1 << layer, a: t.a.vec(), b: t.b.vec(), half: f64::from(t.width) / 2.0, drill: 0.0 })
}

fn piece_of_via(task: &Task, v: &NewVia) -> Option<Piece> {
    let place = |l| task.layers.iter().position(|o| *o == l);
    let layers = match v.short {
        None => (1u32 << task.layers.len()) - 1,
        Some((top, bottom, _)) => (place(top)?..=place(bottom)?).fold(0, |m, l| m | 1 << l),
    };
    Some(Piece { net: v.net.0, layers, a: v.at.vec(), b: v.at.vec(), half: f64::from(v.width) / 2.0, drill: f64::from(v.drill) })
}

/// Tracks and vias that hang together.
#[derive(Clone, Debug, Default)]
struct Run {
    net: NetId,
    tracks: Vec<NewTrack>,
    vias: Vec<(NewVia, bool)>,
    /// Each as a place in the list of the circuit's parts, and one in that part's list of pads.
    pads: Vec<(usize, usize)>,
    /// Nothing of it was left out.
    is_whole: bool,
}

impl Run {
    fn cost(&self, task: &Task) -> f64 {
        self.tracks.iter().map(|t| t.a.distance(t.b) / 1e6 * price(task, t.layer)).sum::<f64>() + VIA * self.vias.len() as f64
    }
}

/// What a routed circuit costs, in millimetres of track. All of its nets are connected somehow. Where one leads on, each piece of
/// it needs a way of its own, but not to an area.
fn cost_of(board: &Board, task: &Task, twin: &Twin, runs: &[Run]) -> f64 {
    let own: HashSet<usize> = twin.all().collect();
    let mut nets: BTreeMap<NetId, (usize, bool)> = BTreeMap::new();
    for (i, f) in board.footprints.iter().enumerate() {
        for p in f.pads.iter().filter(|p| p.net != NetId::NONE) {
            let of_net = nets.entry(p.net).or_default();
            if own.contains(&i) { of_net.0 += 1 } else { of_net.1 = true }
        }
    }
    let joined = |net: NetId| runs.iter().filter(|r| r.net == net).map(|r| r.pads.len().saturating_sub(1)).sum::<usize>();
    let ways: usize = nets.into_iter().filter(|(net, (pads, leaves))| *pads > 0 && *leaves && task.nets[net.0 as usize].planes.is_empty())
        .map(|(net, (pads, _))| pads.saturating_sub(joined(net))).sum();
    runs.iter().map(|r| r.cost(task)).sum::<f64>() + WAY_OUT * ways as f64
}

/// The copper of a board as it is now, where one can ask what belongs to a circuit.
struct Look<'l> {
    network: &'l Network<'l>,
    /// Where each track and via stands in the state. Those that were there before are not in it.
    tracks: HashMap<NodeId, usize>,
    vias: HashMap<NodeId, usize>,
    known: std::cell::RefCell<HashMap<Vec<usize>, std::rc::Rc<Layout>>>,
}

impl<'l> Look<'l> {
    fn new(network: &'l Network<'l>, state: &State) -> Look<'l> {
        let board = network.contacts.outlines.board;
        let mut places: HashMap<_, Vec<usize>> = HashMap::new();
        for (i, t) in state.tracks.iter().enumerate() {
            places.entry((t.is.a, t.is.b, t.is.width, t.is.layer, t.is.net)).or_default().push(i);
        }
        let find = |t: &ecad_board::Track| Some((t.node, places.get_mut(&(t.start, t.end, t.width, t.layer, t.net))?.pop()?));
        let tracks = board.tracks.iter().rev().filter_map(find).collect();
        let mut places: HashMap<_, Vec<usize>> = HashMap::new();
        for (i, v) in state.vias.iter().enumerate() {
            let layers = v.is.short.map_or((ecad_board::Layer::F_CU, ecad_board::Layer::B_CU), |s| (s.0, s.1));
            places.entry((v.is.at, layers, v.is.net)).or_default().push(i);
        }
        let find = |v: &ecad_board::Via| Some((v.node, places.get_mut(&(v.position, (v.top, v.bottom), v.net))?.pop()?));
        let vias = board.vias.iter().rev().filter_map(find).collect();
        Look { network, tracks, vias, known: Default::default() }
    }

    fn layout(&self, parts: Vec<usize>) -> std::rc::Rc<Layout> {
        if let Some(known) = self.known.borrow().get(&parts) {
            return known.clone();
        }
        let new = std::rc::Rc::new(Layout::of(self.network, &parts));
        self.known.borrow_mut().insert(parts, new.clone());
        new
    }

    /// The pads that tracks from before join, those of each run by themselves.
    fn by_hand(&self, layout: &Layout) -> Vec<HashSet<(usize, usize)>> {
        let is_by_hand = |c: &NodeId| !self.tracks.contains_key(c) && !self.vias.contains_key(c);
        let runs = layout.runs.iter().filter(|r| r.copper.iter().all(|c| is_by_hand(&c.node)));
        runs.map(|r| r.pads.iter().map(|p| (layout.parts[p.0], p.1)).collect()).collect()
    }

    /// The runs of a circuit, brought somewhere else. Bows do not go along.
    fn runs(&self, state: &State, layout: &Layout, way: &Way) -> Vec<Run> {
        let board = self.network.contacts.outlines.board;
        let tracks: HashMap<NodeId, &ecad_board::Track> = board.tracks.iter().map(|t| (t.node, t)).collect();
        let vias: HashMap<NodeId, &ecad_board::Via> = board.vias.iter().map(|v| (v.node, v)).collect();
        layout.runs.iter().map(|r| {
            let mut run = Run { net: r.net, pads: r.pads.clone(), is_whole: true, ..Run::default() };
            for c in &r.copper {
                if let Some(t) = tracks.get(&c.node).filter(|t| t.mid.is_none()) {
                    let (a, b) = c.cut.unwrap_or((t.start, t.end));
                    run.tracks.push(NewTrack { a: way.point(a), b: way.point(b), width: t.width, layer: way.layer(t.layer), net: t.net });
                } else if let Some(v) = vias.get(&c.node) {
                    let is_ground = self.vias.get(&c.node).is_some_and(|&i| state.vias[i].is_ground);
                    let short = (v.kind != ecad_board::ViaKind::Through).then_some((v.top, v.bottom, v.kind));
                    run.vias.push((NewVia { at: way.point(v.position), width: v.largest_size(), drill: v.drill, net: v.net, in_pad: None, short }, is_ground));
                }
            }
            run
        }).collect()
    }
}

/// What a copy gets.
struct Take {
    runs: Vec<Run>,
    /// Its pads whose ways cannot be those of the first one, and why.
    left: HashSet<(usize, usize)>,
    why: Vec<String>,
    /// What does not fit, and what does, in millimetres of track.
    lost: f64,
}

/// Where a track or via may not be, as far as the net and its class say so.
fn is_allowed(task: &Task, p: &Piece, from: NetId) -> bool {
    let net = &task.nets[p.net as usize];
    let (class, old) = (task.class(p.net as usize), &task.nets[from.0 as usize]);
    if p.drill > 0.0 {
        return !net.no_vias && (net.class == old.class || 2.0 * p.half >= class.small_via.map_or(class.via.width, |v| v.width) - 1.0);
    }
    let layer = p.layers.trailing_zeros() as usize;
    let is_as_wide = || 2.0 * p.half >= class.thinnest[layer] - 1.0 && 2.0 * p.half <= class.widest[layer] + 1.0;
    net.barred & p.layers == 0 && (net.class == old.class || is_as_wide())
}

/// Looks what of the runs of one circuit fits another one. `world` has all that stays.
fn take<'a>(look: &Look, state: &State, task: &'a Task, world: &mut World<'a>, twin: &Twin, from: &Twin, all: &Twin, keeps: bool, why_not: impl Fn(NetId) -> Option<String>) -> Take {
    let board = look.network.contacts.outlines.board;
    let partner = |n: NetId| Some(NetId(task.on_board(task.nets[n.0 as usize].partner.as_ref()?.net)));
    // Parts that nothing is known about, as they stand differently.
    let missing = all.all().chain(all.others.iter().copied()).filter(|p| !twin.parts.contains(&Some(*p)));
    let missing: usize = missing.map(|p| board.footprints[p].pads.len()).sum();
    let slots: Vec<usize> = (0..from.parts.len()).filter(|&s| from.parts[s].is_some() && twin.parts[s].is_some()).collect();
    let layout = look.layout(slots.iter().filter_map(|&s| from.parts[s]).collect());
    let mut out = Take { runs: Vec::new(), left: HashSet::new(), why: Vec::new(), lost: WAY_OUT * missing as f64 };
    let mut handles = Vec::new();
    let name = |n: NetId| board.nets[n.0 as usize].clone();
    let mut runs = look.runs(state, &layout, &twin.way);
    let has_partner = |r: &Run| twin.nets.get(&r.net).is_some_and(|n| partner(*n).is_some());
    runs.sort_by_key(|r| !has_partner(r));
    let by_hand = look.by_hand(&look.layout(all.all().collect()));
    // Lines of pairs that have no room. The other line is of no use then.
    let mut lost: HashSet<NetId> = HashSet::new();
    let mut pairs: Vec<(NetId, Vec<u32>)> = Vec::new();
    for mut run in runs {
        let (old, new) = (run.net, twin.nets.get(&run.net).copied());
        // The same pads here.
        run.pads.iter_mut().for_each(|p| *p = pad_there(board, twin, from, slots[p.0], p.1).unwrap_or((usize::MAX, p.1)));
        let Some(net) = new else {
            out.why.push(format!("{} leads to several nets here", name(old)));
            out.left.extend(run.pads);
            out.lost += BLOCKED;
            continue;
        };
        if !task.plan.routes(net) {
            continue;
        }
        // What somebody laid here stays the only way.
        if by_hand.iter().any(|b| run.pads.iter().all(|p| b.contains(p))) {
            out.left.extend(run.pads);
            continue;
        }
        if let Some(why) = why_not(net) {
            out.why.push(why);
            out.left.extend(run.pads);
            out.lost += BLOCKED;
            continue;
        }
        run.net = net;
        run.tracks.iter_mut().for_each(|t| t.net = net);
        run.vias.iter_mut().for_each(|v| v.0.net = net);
        let whole = run.tracks.len() + run.vias.len();
        let fits = |p: Option<Piece>| p.is_some_and(|p| is_allowed(task, &p, old) && world.fits(&p));
        run.tracks.retain(|t| fits(piece_of_track(task, t)));
        run.vias.retain(|v| fits(piece_of_via(task, &v.0)));
        let left = run.tracks.len() + run.vias.len();
        run.is_whole = left == whole;
        if !run.is_whole {
            out.why.push(format!("no room for {}", name(net)));
            out.lost += BLOCKED;
            if partner(net).is_some() {
                lost.extend([Some(net), partner(net)].into_iter().flatten());
            }
        }
        if left == 0 || lost.contains(&net) {
            out.left.extend(run.pads);
            continue;
        }
        let pieces = run.tracks.iter().filter_map(|t| piece_of_track(task, t)).chain(run.vias.iter().filter_map(|v| piece_of_via(task, &v.0)));
        let own: Vec<u32> = pieces.map(|p| world.add(p)).collect();
        if partner(net).is_some() {
            pairs.push((net, own.clone()));
        }
        handles.extend(own);
        out.runs.push(run);
    }
    for (_, own) in pairs.iter().filter(|p| lost.contains(&p.0)) {
        own.iter().for_each(|h| world.remove(*h));
        handles.retain(|h| !own.contains(h));
    }
    let (gone, runs) = std::mem::take(&mut out.runs).into_iter().partition(|r| lost.contains(&r.net));
    out.runs = runs;
    out.left.extend(gone.into_iter().flat_map(|r: Run| r.pads));
    if !keeps {
        handles.into_iter().for_each(|h| world.remove(h));
    }
    out
}

/// The pad of a copy that lies where one of the first circuit comes to, as places in the lists of the board.
fn pad_there(board: &Board, twin: &Twin, from: &Twin, slot: usize, pad: usize) -> Option<(usize, usize)> {
    const NEAR: f64 = 3_000.0;
    let (part, there) = (from.parts[slot]?, twin.parts[slot]?);
    let at = twin.way.place(board.footprints[part].pads[pad].position.vec());
    let pads = &board.footprints[there].pads;
    let is_there = |q: &usize| (pads[*q].position.vec() - at).length() <= NEAR;
    Some(pad).filter(|q| *q < pads.len() && is_there(q)).or_else(|| (0..pads.len()).find(is_there)).map(|q| (there, q))
}

/// Gives circuits that stand alike the tracks of the best of them. Those of others that are in the way stay for now.
fn lay_alike(board: &Board, task: &Task, fixed: &World, group: usize, twins: &Twins, banned: &Banned, state: &mut State) -> Option<((usize, Alike), bool)> {
    let mut with = board.clone();
    state.copper().0.add_to(&mut with).ok()?;
    let outlines = Outlines::without_rules(&with, MAX_ERROR);
    let network = Network::new(&outlines);
    let look = Look::new(&network, state);
    let own: Vec<_> = twins.iter().map(|t| look.layout(t.all().collect())).collect();
    let mut pads_on: HashMap<NetId, usize> = HashMap::new();
    board.footprints.iter().flat_map(|f| &f.pads).filter(|p| p.net != NetId::NONE).for_each(|p| *pads_on.entry(p.net).or_default() += 1);
    // What leads only to pads that are free in the circuit `j`, or not there, is `i`'s own. So is what it keeps for the sake of others.
    // Vias between areas lead to no pad at all.
    let is_own = |i: usize, j: usize, r: &ecad_repeat::Run| {
        let leads_on = |part: usize, pad: &ecad_board::Pad| board.footprints[part].pads.iter().any(|q| q.number == pad.number && pads_on.get(&q.net).is_some_and(|n| *n > 1));
        let there = |part: usize| twins[i].parts.iter().position(|p| *p == Some(part)).and_then(|s| twins[j].parts[s]);
        let is_there = |p: &(usize, usize)| there(own[i].parts[p.0]).is_some_and(|q| leads_on(q, &board.footprints[own[i].parts[p.0]].pads[p.1]));
        banned.contains_key(&(group, i, r.net)) || !r.pads.is_empty() && !r.pads.iter().any(is_there)
    };
    // Their own copper goes, or makes way.
    let is_always_own = |i: usize, r: &ecad_repeat::Run| (0..twins.len()).all(|j| j == i || is_own(i, j, r));
    let keeps = own.iter().enumerate().flat_map(|(i, l)| l.runs.iter().map(move |r| (i, r))).filter(|(i, r)| is_always_own(*i, r));
    let keeps: HashSet<NodeId> = keeps.flat_map(|(_, r)| r.copper.iter().map(|c| c.node)).collect();
    let of_these: HashSet<NodeId> = own.iter().flat_map(|l| l.nodes()).filter(|n| !keeps.contains(n)).collect();
    let mut world = fixed.clone();
    let place = |map: &HashMap<NodeId, usize>| of_these.iter().filter_map(|n| map.get(n).copied()).collect::<HashSet<usize>>();
    let (of_tracks, of_vias) = (place(&look.tracks), place(&look.vias));
    // Pairs and fast signals of others don't make way: they found the best place while all was free.
    let stays = |of: Option<Of>, net: NetId| of.is_some() || task.nets[net.0 as usize].partner.is_some() || task.nets[net.0 as usize].edge.is_some();
    let tracks = state.tracks.iter().enumerate().filter(|(i, t)| stays(t.of, t.is.net) && !of_tracks.contains(i)).filter_map(|(_, t)| piece_of_track(task, &t.is));
    let vias = state.vias.iter().enumerate().filter(|(i, v)| stays(v.of, v.is.net) && !of_vias.contains(i)).filter_map(|(_, v)| piece_of_via(task, &v.is));
    tracks.chain(vias).for_each(|p| _ = world.add(p));
    // The best ones by themselves, and of these the one that is best everywhere.
    let runs: Vec<Vec<Run>> = own.iter().map(|l| look.runs(state, l, &Way::NONE)).collect();
    let costs: Vec<f64> = twins.iter().zip(&runs).map(|(t, r)| cost_of(board, task, t, r)).collect();
    // Who laid tracks in one of them by hand wants the others like that.
    let by_hand: Vec<usize> = own.iter().map(|l| look.by_hand(l).iter().map(|b| b.len().saturating_sub(1)).sum()).collect();
    let most = by_hand.iter().copied().max().unwrap_or(0);
    let mut order: Vec<usize> = (0..twins.len()).filter(|&i| !runs[i].is_empty() && by_hand[i] == most).collect();
    order.sort_by(|&a, &b| costs[a].total_cmp(&costs[b]).then(a.cmp(&b)));
    order.truncate(TRIED);
    let all = |i: usize, world: &mut World, keeps: bool| -> Vec<(usize, Take)> {
        let handles: Vec<_> = runs[i].iter().flat_map(|r| {
            let vias = r.vias.iter().filter_map(|v| piece_of_via(task, &v.0));
            r.tracks.iter().filter_map(|t| piece_of_track(task, t)).chain(vias).collect::<Vec<_>>()
        }).map(|p| world.add(p)).collect();
        let others = (0..twins.len()).filter(|&j| j != i);
        let out = others.map(|j| (j, take(&look, state, task, &mut world.clone(), &twins[i].to(&with, &twins[j]), &twins[i], &twins[j], keeps, |net| banned.get(&(group, j, net)).cloned()))).collect();
        handles.into_iter().for_each(|h| world.remove(h));
        out
    };
    let best = order.into_iter().map(|i| (all(i, &mut world, false).iter().map(|t| t.1.lost).sum::<f64>() + twins.len() as f64 * costs[i], i)).min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))?.1;
    let found = all(best, &mut world, true);
    let mut told = Alike { name: twins[best].name.clone(), copies: Vec::new() };
    let (mut no_tracks, mut no_vias) = (HashSet::<usize>::new(), HashSet::<usize>::new());
    let mut new = State::default();
    for (j, take) in found {
        // What it had until now goes, but where it needs a way of its own.
        for run in own[j].runs.iter() {
            let parts = &own[j].parts;
            if run.pads.iter().any(|p| take.left.contains(&(parts[p.0], p.1))) || is_own(j, best, run) {
                continue;
            }
            for c in &run.copper {
                if let Some(&i) = look.tracks.get(&c.node) {
                    no_tracks.insert(i);
                    let t = &state.tracks[i].is;
                    if let Some((a, b)) = c.cut {
                        let near = |p: Pt| if p.distance(a) < p.distance(b) { a } else { b };
                        let rest = [(t.a, near(t.a)), (near(t.b), t.b)].into_iter().filter(|r| r.0 != r.1);
                        new.tracks.extend(rest.map(|(a, b)| Held { is: NewTrack { a, b, ..t.clone() }, of: None, is_ground: false }));
                    }
                }
                no_vias.extend(look.vias.get(&c.node));
            }
        }
        let twin = &twins[j];
        let way = twins[best].way.back().then(&twin.way);
        for run in take.runs {
            let of = Some(Of { group, circuit: j, is_first: false, is_whole: run.is_whole });
            new.tracks.extend(run.tracks.into_iter().map(|is| Held { is, of, is_ground: false }));
            new.vias.extend(run.vias.into_iter().map(|(is, is_ground)| Held { is, of, is_ground }));
        }
        let mut why = take.why;
        why.extend(twin.others.iter().map(|&p| format!("{} stands differently", board.footprints[p].reference())));
        told.copies.push(Copied { name: twin.name.clone(), way: way.words(), same: Same::default(), why });
    }
    // The first one stays as it is.
    let of = Some(Of { group, circuit: best, is_first: true, is_whole: true });
    for r in &own[best].runs {
        for c in &r.copper {
            look.tracks.get(&c.node).into_iter().for_each(|&i| state.tracks[i].of = of);
            look.vias.get(&c.node).into_iter().for_each(|&i| state.vias[i].of = of);
        }
    }
    let mut i = 0..;
    state.tracks.retain(|_| i.next().is_none_or(|i| !no_tracks.contains(&i)));
    let mut i = 0..;
    state.vias.retain(|_| i.next().is_none_or(|i| !no_vias.contains(&i)));
    state.tracks.extend(new.tracks);
    state.vias.extend(new.vias);
    Some(((best, told), most > 0))
}

/// Whether something in the `world` is too close that was not there before. What is too close to a pad or an edge was so before.
fn is_closer(p: &Piece, world: &World, before: &World) -> bool {
    /// In nanometres.
    const MORE: f64 = 1.0;
    !world.fits(p) && world.missing(p, true) > before.missing(p, true) + MORE
}

/// Takes away what is too close to tracks that are alike now.
fn clear(task: &Task, fixed: &World, state: &mut State) -> usize {
    let mut world = fixed.clone();
    let tracks = state.tracks.iter().filter(|t| t.of.is_some()).filter_map(|t| piece_of_track(task, &t.is));
    tracks.chain(state.vias.iter().filter(|v| v.of.is_some()).filter_map(|v| piece_of_via(task, &v.is))).for_each(|p| _ = world.add(p));
    let is_in_the_way = |p: Option<Piece>| p.is_none_or(|p| is_closer(&p, &world, fixed));
    let gone: Vec<NetId> = state.tracks.iter().filter(|t| t.of.is_none() && is_in_the_way(piece_of_track(task, &t.is))).map(|t| t.is.net)
        .chain(state.vias.iter().filter(|v| v.of.is_none() && is_in_the_way(piece_of_via(task, &v.is))).map(|v| v.is.net)).collect();
    // The lines of a pair lie side by side again only if they are laid together.
    let partner = |n: &NetId| Some((n.0, task.on_board(task.nets[n.0 as usize].partner.as_ref()?.net)));
    let pairs: BTreeSet<u32> = gone.iter().filter_map(partner).flat_map(|(a, b)| [a, b]).collect();
    state.tracks.retain(|t| t.of.is_some() || !pairs.contains(&t.is.net.0) && !is_in_the_way(piece_of_track(task, &t.is)));
    state.vias.retain(|v| v.of.is_some() || !pairs.contains(&v.is.net.0) && !is_in_the_way(piece_of_via(task, &v.is)));
    gone.len()
}

/// Cuts loose ends. `keeps` those of circuits that are alike.
fn trim(board: &Board, task: &Task, state: &mut State, open: &[Open], keeps: bool) {
    let is_area = |z: &&Zone| z.keepout.is_none() && z.teardrop.is_none();
    let is_plane = |net: NetId, layer, at: Vec2| {
        let at = at.round();
        board.zones.iter().filter(is_area).any(|z| {
            z.net == net && z.layers.contains(layer) && z.outline.first().is_some_and(|o| ecad_poly::ring_contains(&ecad_shape::item::ring_of(o), at))
        })
    };
    let (mut copper, _) = State { tracks: state.tracks.clone(), vias: Vec::new() }.copper();
    copper.vias = state.vias.iter().map(|v| v.is.clone()).collect();
    let count = copper.tracks.len();
    ends::trim(task, &mut copper, count, &ends::Around { board: Some(board), is_plane: &is_plane, open });
    // What is left stands in the same order, and tracks may have got shorter.
    let mut tracks = copper.tracks.into_iter().peekable();
    let is_same = |a: &NewTrack, b: &NewTrack| (a.net, a.layer, a.width) == (b.net, b.layer, b.width)
        && [b.a, b.b].iter().all(|&p| ecad_poly::Segment { a: a.a, b: a.b }.distance_to(p) <= 2_000);
    state.tracks.retain_mut(|t| {
        let new = tracks.next_if(|n| is_same(&t.is, n));
        if keeps && t.of.is_some_and(|o| o.is_whole) {
            return true;
        }
        let Some(new) = new else { return false };
        t.is = new;
        true
    });
    let mut vias = copper.vias.into_iter().peekable();
    state.vias.retain(|v| vias.next_if(|n| *n == v.is).is_some() || keeps && v.of.is_some_and(|o| o.is_whole));
}

fn price(task: &Task, layer: ecad_board::Layer) -> f64 {
    task.layers.iter().position(|o| *o == layer).map_or(1.0, |i| f64::from(task.prices[i]))
}

/// The copper of a board as people have to pay for it, in millimetres of track.
fn cost(task: &Task, copper: &Copper) -> f64 {
    copper.tracks.iter().map(|t| t.a.distance(t.b) / 1e6 * price(task, t.layer)).sum::<f64>() + VIA * copper.vias.len() as f64
}

/// Compares the tracks of circuits that stand alike. The first of each is the one with this place.
fn compare(board: &Board, copper: &Copper, groups: &[&Twins], told: &mut [(usize, Alike)]) {
    let mut with = board.clone();
    if copper.add_to(&mut with).is_err() {
        return;
    }
    let outlines = Outlines::without_rules(&with, MAX_ERROR);
    let network = Network::new(&outlines);
    for (twins, (first, told)) in groups.iter().zip(told) {
        let others = twins.iter().enumerate().filter(|(j, _)| j != first).map(|t| t.1);
        for (t, c) in others.zip(&mut told.copies) {
            let mut known = HashSet::new();
            c.why.retain(|w| known.insert(w.clone()));
            let twin = twins[*first].to(&with, t);
            let (same, nets) = same_copper(&network, &twins[*first], &twin);
            c.same = same;
            // What has no reason yet.
            let own: HashSet<usize> = twin.all().collect();
            for (net, is_more) in nets {
                let name = &with.nets[net.0 as usize];
                if !c.why.iter().any(|w| w.ends_with(&format!(" {name}")) || w.starts_with(&format!("{name} "))) {
                    let leaves = with.footprints.iter().enumerate().any(|(i, f)| !own.contains(&i) && f.pads.iter().any(|p| p.net == net));
                    let has_area = with.zones.iter().any(|z| z.net == net && z.keepout.is_none() && z.teardrop.is_none());
                    c.why.push(match (is_more && has_area, leaves) {
                        (true, _) => format!("{name} needs more than its area of copper here"),
                        (_, true) => format!("{name} leads on another way"),
                        _ => format!("{name} has a way of its own"),
                    });
                }
            }
        }
    }
}

/// How many of these there are and how much of their copper is the same, whoever laid it.
pub fn sameness(board: &Board, copper: &Copper) -> Vec<Alike> {
    let roles = Roles::of(board);
    let groups = standing_alike(&Wiring::new(board, &roles));
    let copied = |t: &Twin| Copied { name: t.name.clone(), way: t.way.words(), same: Same::default(), why: Vec::new() };
    let mut told: Vec<(usize, Alike)> = groups.iter().map(|g| (0, Alike { name: g[0].name.clone(), copies: g[1..].iter().map(copied).collect() })).collect();
    compare(board, copper, &groups.iter().collect::<Vec<_>>(), &mut told);
    told.into_iter().map(|t| t.1).collect()
}

/// Circuits near what stayed open do not get those tracks that may be in the way.
fn ban(board: &Board, task: &Task, state: &State, open: &[Open], near: f64, banned: &mut Banned) -> usize {
    let before = banned.len();
    let ends: Vec<(NetId, Vec2)> = open.iter().flat_map(|o| [(o.net, o.from.vec()), (o.net, o.to.vec())]).collect();
    let mut look = |of: Option<Of>, p: Option<Piece>| {
        let (Some(of), Some(p)) = (of.filter(|o| !o.is_first), p) else { return };
        let line = ecad_poly::Segment { a: p.a.round(), b: p.b.round() };
        let is_close = |e: &&(NetId, Vec2)| line.distance_to(e.1.round()) as f64 <= near;
        if let Some((net, _)) = ends.iter().find(is_close) {
            let name = |n: u32| &board.nets[n as usize];
            let why = if net.0 == p.net { format!("no way for {}", name(p.net)) } else { format!("{} makes room for {}", name(p.net), name(net.0)) };
            banned.entry((of.group, of.circuit, NetId(p.net))).or_insert_with(|| why.clone());
            if let Some(other) = &task.nets[p.net as usize].partner {
                banned.entry((of.group, of.circuit, NetId(task.on_board(other.net)))).or_insert(why);
            }
        }
    };
    state.tracks.iter().for_each(|t| look(t.of, piece_of_track(task, &t.is)));
    state.vias.iter().for_each(|v| look(v.of, piece_of_via(task, &v.is)));
    banned.len() - before
}

/// Copies that lie where one of these nets was give way, and circuits keep what they had of it, so that it can go there again.
fn ban_there(board: &Board, task: &Task, groups: &[Twins], fixed: &World, state: &State, nets: &BTreeSet<NetId>, old: &Copper, banned: &mut Banned) -> usize {
    let before = banned.len();
    // Lines of a pair go together.
    let partner = |n: &NetId| Some(NetId(task.on_board(task.nets[n.0 as usize].partner.as_ref()?.net)));
    let of_all = state.tracks.iter().filter_map(|t| t.of).chain(state.vias.iter().filter_map(|v| v.of));
    let first: BTreeSet<(usize, usize)> = of_all.filter(|o| o.is_first).map(|o| (o.group, o.circuit)).collect();
    for net in nets {
        let both = [Some(*net), partner(net)];
        let has = |t: &Twin| t.all().flat_map(|p| &board.footprints[p].pads).any(|p| p.net == *net);
        let circuits = groups.iter().enumerate().flat_map(|(g, twins)| twins.iter().enumerate().map(move |(i, t)| ((g, i), t)));
        for ((group, circuit), _) in circuits.filter(|(at, t)| !first.contains(at) && has(t)) {
            both.into_iter().flatten().for_each(|n| _ = banned.entry((group, circuit, n)).or_insert_with(|| format!("no way for {}", board.nets[net.0 as usize])));
        }
        let mut world = fixed.clone();
        let tracks = old.tracks.iter().filter(|t| both.contains(&Some(t.net))).filter_map(|t| piece_of_track(task, t));
        tracks.chain(old.vias.iter().filter(|v| both.contains(&Some(v.net))).filter_map(|v| piece_of_via(task, v))).for_each(|p| _ = world.add(p));
        let pieces = state.tracks.iter().map(|t| (t.of, piece_of_track(task, &t.is))).chain(state.vias.iter().map(|v| (v.of, piece_of_via(task, &v.is))));
        for (of, p) in pieces.filter_map(|(of, p)| Some((of.filter(|o| !o.is_first)?, p?))).filter(|(_, p)| is_closer(p, &world, fixed)) {
            let why = format!("{} makes room for {}", board.nets[p.net as usize], board.nets[net.0 as usize]);
            for net in [Some(NetId(p.net)), partner(&NetId(p.net))].into_iter().flatten() {
                banned.entry((of.group, of.circuit, net)).or_insert_with(|| why.clone());
            }
        }
    }
    banned.len() - before
}

/// How far the middles of two pieces are from each other.
fn far(p: &Piece, q: &Piece) -> f64 {
    let line = |p: &Piece| ecad_poly::Segment { a: p.a.round(), b: p.b.round() };
    (line(p).distance_sq(&line(q)) as f64).sqrt()
}

/// How much of the lines of each pair lies without the other one beside it, in millimetres, by the first of its nets on the board.
fn apart(task: &Task, copper: &Copper) -> BTreeMap<NetId, f64> {
    /// Places that are looked at are so far from each other.
    const STEP: f64 = 0.2e6;
    let of = |net: u32| copper.tracks.iter().filter(|t| t.net.0 == task.on_board(net)).filter_map(|t| piece_of_track(task, t)).collect::<Vec<_>>();
    let pairs = task.pairs.iter().map(|pair| {
        let lines = pair.nets.map(of);
        let gap = 2.0 * pair.gap.iter().copied().fold(0.0, f64::max);
        let mut alone = 0.0;
        for (line, other) in [(&lines[0], &lines[1]), (&lines[1], &lines[0])] {
            for p in line {
                let (long, near) = ((p.b - p.a).length(), |q: &&Piece| q.layers & p.layers != 0);
                let steps = (long / STEP).ceil();
                let is_alone = |k: &usize| {
                    let at = p.a + (p.b - p.a).scaled((*k as f64 + 0.5) / steps);
                    !other.iter().filter(near).any(|q| far(&Piece { a: at, b: at, ..*p }, q) <= p.half + q.half + gap)
                };
                alone += (0..steps as usize).filter(is_alone).count() as f64 * long / steps.max(1.0) / 1e6;
            }
        }
        (NetId(task.on_board(pair.nets[0])), alone)
    });
    pairs.collect()
}

/// Fast signals that take longer ways now, and pairs whose lines lie apart.
fn harmed(task: &Task, old: &Copper, new: &Copper) -> Vec<NetId> {
    /// In millimetres.
    const MORE: f64 = 1.0;
    let long = fewer::fast_ones(old, task).into_iter().zip(fewer::fast_ones(new, task)).filter(|(a, b)| !fewer::is_as_short(a.1, b.1)).map(|n| NetId(n.0.0));
    long.chain(apart(task, old).into_iter().zip(apart(task, new)).filter(|(a, b)| b.1 > a.1 + MORE).map(|n| n.0.0)).collect()
}

/// Why a net of a circuit does not get the tracks of the best one, if that is for this `net`.
fn why_own(board: &Board, task: &Task, own: NetId, net: NetId, harmed: &[NetId]) -> String {
    let name = |n: NetId| &board.nets[n.0 as usize];
    match own == net {
        true if harmed.contains(&net) && task.nets[net.0 as usize].partner.is_some() => format!("{} lies beside its partner on a way of its own", name(own)),
        true => format!("{} is shorter on a way of its own", name(own)),
        false => format!("{} makes room for {}", name(own), name(net)),
    }
}

/// The same for these nets, and for those that got longer or have more vias now, the worst first, until the board is as good as before.
fn ban_dear(board: &Board, task: &Task, state: &State, harmed: &[NetId], [old, new]: [&Copper; 2], banned: &mut Banned) -> usize {
    /// Tracks this close are in each other's way, in nanometres.
    const GAP: f64 = 0.2e6;
    let count = banned.len();
    let mut nets: BTreeMap<NetId, f64> = BTreeMap::new();
    for (copper, sign) in [(old, -1.0), (new, 1.0)] {
        copper.tracks.iter().for_each(|t| *nets.entry(t.net).or_default() += sign * t.a.distance(t.b) / 1e6 * price(task, t.layer));
        copper.vias.iter().for_each(|v| *nets.entry(v.net).or_default() += sign * VIA);
    }
    let mut too_much = nets.values().sum::<f64>();
    let mut worst: Vec<(NetId, f64)> = nets.into_iter().filter(|n| n.1 >= VIA || harmed.contains(&n.0)).collect();
    worst.sort_by(|a, b| harmed.contains(&b.0).cmp(&harmed.contains(&a.0)).then(b.1.total_cmp(&a.1)).then(a.0.cmp(&b.0)));
    let pieces = state.tracks.iter().map(|t| (t.is.net, t.of)).chain(state.vias.iter().map(|v| (v.is.net, v.of)));
    let mut theirs: BTreeMap<NetId, BTreeSet<(usize, usize)>> = BTreeMap::new();
    pieces.filter_map(|(net, of)| Some((net, of.filter(|o| !o.is_first)?))).for_each(|(net, of)| _ = theirs.entry(net).or_default().insert((of.group, of.circuit)));
    let is_theirs = |of: &Option<Of>| of.is_some_and(|o| !o.is_first);
    let tracks = state.tracks.iter().filter(|t| is_theirs(&t.of)).filter_map(|t| Some((t.of?, piece_of_track(task, &t.is)?)));
    let alike: Vec<(Of, Piece)> = tracks.chain(state.vias.iter().filter(|v| is_theirs(&v.of)).filter_map(|v| Some((v.of?, piece_of_via(task, &v.is)?)))).collect();
    for (net, more) in worst {
        if too_much <= 0.0 && !harmed.contains(&net) {
            break;
        }
        // Either it has these tracks itself, or others of them took its place.
        let mut nets: BTreeSet<(usize, usize, NetId)> = theirs.get(&net).into_iter().flatten().map(|c| (c.0, c.1, net)).collect();
        let before: Vec<Piece> = old.tracks.iter().filter(|t| t.net == net).filter_map(|t| piece_of_track(task, t))
            .chain(old.vias.iter().filter(|v| v.net == net).filter_map(|v| piece_of_via(task, v))).collect();
        let is_close = |p: &Piece, q: &Piece| p.layers & q.layers != 0 && far(p, q) < p.half + q.half + GAP;
        nets.extend(alike.iter().filter(|(_, p)| p.net != net.0 && before.iter().any(|q| is_close(p, q))).map(|(of, p)| (of.group, of.circuit, NetId(p.net))));
        let count = banned.len();
        for (group, circuit, own) in nets {
            let why = why_own(board, task, own, net, harmed);
            if let Some(other) = &task.nets[own.0 as usize].partner {
                banned.entry((group, circuit, NetId(task.on_board(other.net)))).or_insert(why.clone());
            }
            banned.entry((group, circuit, own)).or_insert(why);
        }
        if banned.len() > count {
            too_much -= more;
        }
    }
    banned.len() - count
}

/// All circuits that these nets lead to keep what they had.
fn ban_all(board: &Board, task: &Task, groups: &[Twins], harmed: &[NetId], banned: &mut Banned) -> usize {
    let count = banned.len();
    for (group, twins) in groups.iter().enumerate() {
        let nets = |t: &Twin| t.all().flat_map(|p| &board.footprints[p].pads).map(|p| p.net).filter(|n| *n != NetId::NONE).collect::<BTreeSet<NetId>>();
        let all: Vec<BTreeSet<NetId>> = twins.iter().map(nets).collect();
        let Some(net) = harmed.iter().find(|n| all.iter().any(|a| a.contains(n))) else { continue };
        for (circuit, own) in all.iter().enumerate().flat_map(|(i, a)| a.iter().map(move |n| (i, *n))) {
            banned.entry((group, circuit, own)).or_insert_with(|| why_own(board, task, own, *net, harmed));
        }
    }
    banned.len() - count
}

/// The board with the tracks that circuits have alike, those of the best ones in `out`, and these. All others are not there.
/// None if these are less than half of all: then there is as much to do as without them.
pub(crate) fn only_alike(board: &Board, task: &Task, out: &Outcome) -> Option<(Board, Copper)> {
    if task.plan.no_alike {
        return None;
    }
    let roles = Roles::of(board);
    let groups = standing_alike(&Wiring::new(board, &roles));
    let fixed = (!groups.is_empty()).then(|| World::new(task))?;
    let mut state = State::of(out);
    for (i, twins) in groups.iter().enumerate() {
        lay_alike(board, task, &fixed, i, twins, &Banned::new(), &mut state);
    }
    state.tracks.retain(|t| t.of.is_some());
    state.vias.retain(|v| v.of.is_some());
    clear(task, &fixed, &mut state);
    trim(board, task, &mut state, &[], true);
    let (copper, _) = state.copper();
    let mut with = board.clone();
    let long = |c: &Copper| c.tracks.iter().map(|t| t.a.distance(t.b)).sum::<f64>();
    if 2.0 * long(&copper) < long(&out.copper) {
        return None;
    }
    copper.add_to(&mut with).ok()?;
    Some((with, copper))
}

/// Makes the tracks of circuits that stand alike the same, if the board is as good with them as without. `out` is all that was
/// routed on the board, with its ground vias, and that took so many `steps`.
pub fn make(board: &Board, rules: &Rules, plan: &Arc<Plan>, watch: &Watch, steps: u64, out: &mut Outcome, log: bool) -> Vec<Alike> {
    /// How close to open ends tracks are given up, one time after the other, in nanometres.
    const NEAR: [f64; 4] = [0.5e6, 1.5e6, 5e6, f64::INFINITY];
    /// So many times it looks for what makes the board dearer.
    const CHEAPER: usize = 2;
    /// With more nets than this, no more than this part of them is routed anew: that would take many minutes, and seldom comes out as good.
    const MANY: usize = 1_000;
    const ANEW: f64 = 0.2;
    /// So many times copies make room for nets that have no way at all.
    const LOOKS: usize = 8;
    let roles = Roles::of(board);
    let groups = standing_alike(&Wiring::new(board, &roles));
    if groups.is_empty() || watch.is_late() {
        return Vec::new();
    }
    let start = std::time::Instant::now();
    let say = |what: String| if log { eprintln!("alike {:6.2}: {what}", start.elapsed().as_secs_f64()) };
    let task = Task::planned(board, rules, &Places::new(board), plan.clone());
    let fixed = World::new(&task);
    let before = (out.open.len(), cost(&task, &out.copper));
    let mut banned = Banned::new();
    let mut near = NEAR.into_iter();
    let mut cheaper = 0..CHEAPER;
    // Without the loose ends of their old tracks they become more alike. With them, fast signals more often keep a short way.
    let mut keeps_ends = false;
    // Large boards take minutes, so all tries together may not take more than this.
    let most = (steps / PART).max(10 * LEAST);
    let nets = |open: &[Open]| open.iter().map(|o| o.net).collect::<BTreeSet<NetId>>();
    let is_late = |used: u64| watch.is_late() || used >= most;
    let (mut used, mut looks) = (0, 0..LOOKS);
    loop {
        let mut state = State::of(out);
        let (mut told, mut kept, mut by_hand) = (Vec::new(), Vec::new(), false);
        for (i, twins) in groups.iter().enumerate() {
            if let Some((t, is_by_hand)) = lay_alike(board, &task, &fixed, i, twins, &banned, &mut state) {
                by_hand |= is_by_hand;
                told.push(t);
                kept.push(twins);
            }
        }
        let gone = clear(&task, &fixed, &mut state);
        if !keeps_ends {
            trim(board, &task, &mut state, &[], true);
        }
        say(format!("{} groups are alike, {gone} pieces are in the way", kept.len()));
        let own = Race::new((steps / PART).max(LEAST).min(most - used)).part(&watch.quiet_part());
        let rest = rest(board, rules, &task, plan, &state, out);
        // So that nobody waits for minutes for what comes to nothing.
        let (anew, of_all) = (lost(&out.copper, &state.copper().0), nets_of(&out.copper).len());
        say(format!("{anew} of {of_all} nets lost tracks"));
        if of_all > MANY && anew as f64 > ANEW * of_all as f64 {
            say("it stays as it was".into());
            told.iter_mut().flat_map(|t| &mut t.1.copies).for_each(|c| c.why = vec![format!("{anew} of the {of_all} nets on this board would have to be routed anew")]);
            compare(board, &out.copper, &kept, &mut told);
            return told.into_iter().map(|t| t.1).collect();
        }
        // What was open before is not their fault.
        let is_new = |o: &&Open| !out.open.iter().any(|b| b.net == o.net);
        // Who has no way at all between the copies is known at once. To route the others for that would be in vain.
        let shut: Vec<Open> = rest.iter().flat_map(|(_, task)| no_way(task, &own)).filter(|o| is_new(&o)).collect();
        if !shut.is_empty() {
            let names = nets(&shut).into_iter().map(|n| &board.nets[n.0 as usize][..]);
            say(format!("no way for {}", names.collect::<Vec<_>>().join(", ")));
            used += own.steps();
            if !is_late(used) && looks.next().is_some() && (ban_there(board, &task, &groups, &fixed, &state, &nets(&shut), &out.copper, &mut banned) > 0 || NEAR[..3].iter().any(|near| ban(board, &task, &state, &shut, *near, &mut banned) > 0)) {
                continue;
            }
            say("it stays as it was".into());
            compare(board, &out.copper, &kept, &mut told);
            return told.into_iter().map(|t| t.1).collect();
        }
        say(format!("the rest is routed, after {} steps", used + own.steps()));
        let new = rest.map(|rest| finished(board, rules, &task, plan, &own, rest, &state, out));
        used += own.steps();
        if let Some(new) = &new {
            let now = (new.open.len(), cost(&task, &new.copper));
            let harmed = harmed(&task, &out.copper, &new.copper);
            say(format!("open {} and {}, cost {:.0} and {:.0}, vias {} and {}, harmed: [{}], {} steps of {steps}", before.0, now.0, before.1, now.1, out.copper.vias.len(), new.copper.vias.len(), harmed.iter().map(|n| &board.nets[n.0 as usize][..]).collect::<Vec<_>>().join(", "), own.steps()));
            if now.0 <= before.0 {
                // Who laid one by hand has a reason for longer ways.
                let is_worth_it = by_hand || now.1 <= before.1 * WORTH_IT && harmed.is_empty();
                let mut give_way = |round: usize| {
                    let all = if round > 0 { ban_all(board, &task, &groups, &harmed, &mut banned) } else { 0 };
                    all + ban_dear(board, &task, &state, &harmed, [&out.copper, &new.copper], &mut banned)
                };
                let is_good = is_worth_it && harmed.is_empty();
                if !is_good && !keeps_ends && !is_late(used) {
                    say("once more with the loose ends".into());
                    keeps_ends = true;
                    continue;
                }
                keeps_ends = false;
                if !is_good && !is_late(used) && cheaper.next().is_some_and(|round| give_way(round) > 0) {
                    say(format!("{} nets of circuits have ways of their own", banned.len()));
                    continue;
                }
                if is_worth_it {
                    *out = new.clone();
                } else {
                    say("it stays as it was".into());
                }
                compare(board, &out.copper, &kept, &mut told);
                return told.into_iter().map(|t| t.1).collect();
            }
            let open: Vec<Open> = new.open.iter().filter(is_new).copied().collect();
            if !is_late(used) && (ban_there(board, &task, &groups, &fixed, &state, &nets(&open), &out.copper, &mut banned) > 0 || near.by_ref().any(|near| ban(board, &task, &state, &open, near, &mut banned) > 0)) {
                say(format!("{} nets of circuits give way, as {} are open", banned.len(), open.iter().map(|o| &board.nets[o.net.0 as usize][..]).collect::<Vec<_>>().join(", ")));
                continue;
            }
        }
        say("it stays as it was".into());
        compare(board, &out.copper, &kept, &mut told);
        return told.into_iter().map(|t| t.1).collect();
    }
}

fn nets_of(c: &Copper) -> BTreeSet<NetId> {
    c.tracks.iter().map(|t| t.net).chain(c.vias.iter().map(|v| v.net)).collect()
}

/// How many nets have less tracks now.
fn lost(old: &Copper, new: &Copper) -> usize {
    let key = |t: &NewTrack| (t.net, t.layer, t.a.x, t.a.y, t.b.x, t.b.y);
    let there: HashSet<_> = new.tracks.iter().map(key).collect();
    old.tracks.iter().filter(|t| !there.contains(&key(t))).map(|t| t.net).collect::<BTreeSet<NetId>>().len()
}

/// Where `old` copper was and the `new` has none of the same net close by.
fn missing(task: &Task, old: &Copper, new: &Copper) -> Vec<Rect> {
    /// In nanometres.
    const CLOSE: f64 = 0.3e6;
    let pieces = |c: &Copper| -> Vec<Piece> { c.tracks.iter().filter_map(|t| piece_of_track(task, t)).chain(c.vias.iter().filter_map(|v| piece_of_via(task, v))).collect() };
    let mut of_net: HashMap<u32, Vec<Piece>> = HashMap::new();
    pieces(new).into_iter().for_each(|p| of_net.entry(p.net).or_default().push(p));
    let is_there = |p: &Piece| {
        let near = |at: Vec2| of_net.get(&p.net).into_iter().flatten().any(|q| q.layers & p.layers != 0 && far(&Piece { a: at, b: at, ..*p }, q) <= CLOSE);
        near(p.a) && near(p.b) && near((p.a + p.b).scaled(0.5))
    };
    pieces(old).iter().filter(|p| !is_there(p)).map(|p| Rect::of([p.a.round(), p.b.round()])).collect()
}

/// The board with this copper, and what is left to route on it.
fn rest(board: &Board, rules: &Rules, bare: &Task, plan: &Arc<Plan>, state: &State, old: &Outcome) -> Option<(Board, Task)> {
    const AROUND: Nm = 2_000_000;
    let copper = state.copper().0;
    let mut with = board.clone();
    copper.add_to(&mut with).ok()?;
    let mut task = Task::planned(&with, rules, &Places::new(&with), plan.clone());
    // What is missing now went about here before. Points between all other tracks would take longer to place than all the rest.
    let gone = missing(bare, &old.copper, &copper);
    task.missing = Some(gone.into_iter().map(|b| b.grown(AROUND)).collect());
    Some((with, task))
}

/// Who can't be connected whatever the others do.
fn no_way(task: &Task, watch: &Watch) -> Vec<Open> {
    let open = Router::new(task, task.grid_step(), watch).without_a_way().into_iter();
    open.map(|o| Open { net: NetId(task.on_board(o.net)), from: o.from.round(), to: o.to.round(), why: Why::NoRoom }).collect()
}

/// Routes the [rest] of the board.
fn finished(board: &Board, rules: &Rules, bare: &Task, plan: &Arc<Plan>, watch: &Watch, rest: (Board, Task), state: &State, old: &Outcome) -> Outcome {
    /// In nanometres.
    const NEAR: f64 = 2e6;
    let (copper, ground_vias) = state.copper();
    let (with, task) = rest;
    let found = route_task(task, &with, rules, watch, false);
    let mut new = Outcome { copper, ground_vias, open: found.open, wanted: old.wanted, ..old.clone() };
    let first = new.copper.vias.len() - ground_vias;
    // Vias between areas come where some had to go, and beside new tracks that may cut the areas.
    let lost: Vec<NewVia> = State::of(old).vias.into_iter().filter(|v| v.is_ground && !new.copper.vias.contains(&v.is)).map(|v| v.is).collect();
    let laid: Vec<ecad_poly::Segment> = found.copper.tracks.iter().map(|t| ecad_poly::Segment { a: t.a, b: t.b }).collect();
    new.copper.tracks.extend(found.copper.tracks);
    new.copper.vias.splice(first..first, found.copper.vias);
    let count = new.copper.vias.len();
    stitch::add_ground_vias(board, rules, plan, watch, &mut new);
    let is_near = |v: &NewVia| lost.iter().any(|l| l.net == v.net && l.at.distance(v.at) <= NEAR) || laid.iter().any(|t| t.distance_to(v.at) as f64 <= NEAR);
    let added = new.copper.vias.split_off(count);
    let all = added.len();
    new.copper.vias.extend(added.into_iter().filter(is_near));
    new.ground_vias -= count + all - new.copper.vias.len();
    let mut state = State::of(&new);
    trim(board, bare, &mut state, &new.open, false);
    (new.copper, new.ground_vias) = state.copper();
    let mut shorts: BTreeMap<NetId, usize> = BTreeMap::new();
    new.copper.vias.iter().filter(|v| v.short.is_some()).for_each(|v| *shorts.entry(v.net).or_default() += 1);
    new.short_vias.retain(|g| shorts.contains_key(&g.net));
    new
}

/// Does it on a board that is routed. The `old` tracks and vias stay as they are, but others get tracks like them.
pub fn of_routed(board: &mut Board, old: &HashSet<NodeId>, compute: &Compute, watch: &Watch) -> Result<Vec<Alike>, EditError> {
    let mut found = Outcome::default();
    let tracks = board.tracks.iter().filter(|t| !t.locked && t.mid.is_none() && !old.contains(&t.node));
    let vias = board.vias.iter().filter(|v| !v.locked && !old.contains(&v.node));
    let nodes: Vec<NodeId> = tracks.clone().map(|t| t.node).chain(vias.clone().map(|v| v.node)).collect();
    found.copper.tracks = tracks.map(|t| NewTrack { a: t.start, b: t.end, width: t.width, layer: t.layer, net: t.net }).collect();
    // Those without tracks join areas.
    let has_track = |v: &&ecad_board::Via| board.tracks.iter().any(|t| t.net == v.net && (t.start == v.position || t.end == v.position));
    let (own, ground): (Vec<_>, Vec<_>) = vias.partition(has_track);
    let new = |v: &ecad_board::Via| {
        let short = (v.kind != ecad_board::ViaKind::Through).then_some((v.top, v.bottom, v.kind));
        NewVia { at: v.position, width: v.largest_size(), drill: v.drill, net: v.net, in_pad: None, short }
    };
    found.copper.vias = own.into_iter().chain(ground.iter().copied()).map(new).collect();
    found.ground_vias = ground.len();
    let mut bare = board.clone();
    bare.edit("Remove tracks", |e| e.delete(&nodes))?;
    let rules = Rules::load(&bare, &Places::new(&bare));
    let Some(plan) = Wishes::of(&bare).0.plans(&bare, &rules).0.pop().filter(|p| !p.no_alike) else { return Ok(Vec::new()) };
    let before = found.copper.clone();
    // Nobody knows how long it took to route the board.
    let steps = STEPS * (before.tracks.len() + before.vias.len()) as u64;
    let told = compute.pool.install(|| make(&bare, &rules, &Arc::new(plan), watch, steps, &mut found, false));
    if found.copper != before {
        let names = board.nets.clone();
        board.edit("Route equal circuits alike", |e| {
            e.delete(&nodes)?;
            found.copper.store(e, &names)
        })?;
    }
    Ok(told)
}
