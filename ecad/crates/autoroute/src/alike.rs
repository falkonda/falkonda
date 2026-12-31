//! Equal circuits get equal tracks: channels, phases of a motor, lights in a row.
//!
//! It comes after a board is routed. Circuits that stand alike are looked up ([`ecad_repeat::standing_alike`]), the one
//! with the best tracks is chosen, and the others take these over, turned or mirrored. Nothing that is there already gives way
//! to them but tracks. Those that are in the way go, and what is open then is routed anew around the copies. If the board
//! is worse than before in the end, it stays as it was.

use crate::task::Task;
use crate::wishes::Plan;
use crate::world::{Piece, World};
use crate::{Copper, NewTrack, NewVia, Outcome, ends, route_task, stitch};
use ecad_board::{Board, NetId, Zone};
use ecad_compute::Watch;
use ecad_connect::Network;
use ecad_geom::{Nm, Pt, Vec2};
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
/// What a connection between two pads is worth, in millimetres of track, when the best circuit is chosen.
const JOINED: f64 = 20.0;
/// What it costs if a copy cannot have one of the runs, as it needs one of its own then.
const BLOCKED: f64 = 10.0;
/// So many of the circuits with the best tracks are tried on all others.
const TRIED: usize = 4;
/// Alike tracks may cost so many times more on the whole board.
const WORTH_IT: f64 = 1.03;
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

/// Something of copper, and what is known about it.
#[derive(Clone, Debug)]
struct Held<T> {
    is: T,
    /// It is a part of circuits that are alike, so it stays.
    is_alike: bool,
    /// It joins areas of copper.
    is_ground: bool,
}

#[derive(Clone, Debug, Default)]
struct State {
    tracks: Vec<Held<NewTrack>>,
    vias: Vec<Held<NewVia>>,
}

impl State {
    fn of(out: &Outcome) -> State {
        let first = out.copper.vias.len() - out.ground_vias.min(out.copper.vias.len());
        let tracks = out.copper.tracks.iter().map(|t| Held { is: t.clone(), is_alike: false, is_ground: false });
        let vias = out.copper.vias.iter().enumerate().map(|(i, v)| Held { is: v.clone(), is_alike: false, is_ground: i >= first });
        State { tracks: tracks.collect(), vias: vias.collect() }
    }

    /// With the vias that join areas at the end, and how many these are.
    fn copper(&self) -> (Copper, usize) {
        let vias = |is_ground: bool| self.vias.iter().filter(move |v| v.is_ground == is_ground).map(|v| v.is.clone());
        let copper = Copper { tracks: self.tracks.iter().map(|t| t.is.clone()).collect(), vias: vias(false).chain(vias(true)).collect() };
        (copper, vias(true).count())
    }

    fn only(&self, is_alike: bool) -> State {
        let tracks = self.tracks.iter().filter(|t| t.is_alike == is_alike).cloned().collect();
        State { tracks, vias: self.vias.iter().filter(|v| v.is_alike == is_alike).cloned().collect() }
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
}

impl Run {
    fn cost(&self, task: &Task) -> f64 {
        let price = |l| task.layers.iter().position(|o| *o == l).map_or(1.0, |i| f64::from(task.prices[i]));
        self.tracks.iter().map(|t| t.a.distance(t.b) / 1e6 * price(t.layer)).sum::<f64>() + VIA * self.vias.len() as f64
    }

    fn worth(&self, task: &Task) -> f64 {
        let is_in_plane = !self.vias.is_empty() && !task.nets[self.net.0 as usize].planes.is_empty();
        let joined = (self.pads.len() + usize::from(is_in_plane)).saturating_sub(1);
        JOINED * joined as f64 - self.cost(task)
    }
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

    /// The runs of a circuit, brought somewhere else. Bows do not go along.
    fn runs(&self, state: &State, layout: &Layout, way: &Way) -> Vec<Run> {
        let board = self.network.contacts.outlines.board;
        let tracks: HashMap<NodeId, &ecad_board::Track> = board.tracks.iter().map(|t| (t.node, t)).collect();
        let vias: HashMap<NodeId, &ecad_board::Via> = board.vias.iter().map(|v| (v.node, v)).collect();
        layout.runs.iter().map(|r| {
            let mut run = Run { net: r.net, pads: r.pads.clone(), ..Run::default() };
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
    worth: f64,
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
fn take<'a>(look: &Look, state: &State, task: &'a Task, world: &mut World<'a>, twin: &Twin, from: &Twin, keeps: bool) -> Take {
    let board = look.network.contacts.outlines.board;
    let slots: Vec<usize> = (0..from.parts.len()).filter(|&s| from.parts[s].is_some() && twin.parts[s].is_some()).collect();
    let layout = look.layout(slots.iter().filter_map(|&s| from.parts[s]).collect());
    let mut out = Take { runs: Vec::new(), left: HashSet::new(), why: Vec::new(), worth: 0.0 };
    let mut handles = Vec::new();
    let name = |n: NetId| board.nets[n.0 as usize].clone();
    for mut run in look.runs(state, &layout, &twin.way) {
        let (old, new) = (run.net, twin.nets.get(&run.net).copied());
        // The same pads here.
        run.pads.iter_mut().for_each(|p| *p = pad_there(board, twin, from, slots[p.0], p.1).unwrap_or((usize::MAX, p.1)));
        let Some(net) = new else {
            out.why.push(format!("{} leads to several nets here", name(old)));
            out.left.extend(run.pads);
            out.worth -= BLOCKED;
            continue;
        };
        run.net = net;
        run.tracks.iter_mut().for_each(|t| t.net = net);
        run.vias.iter_mut().for_each(|v| v.0.net = net);
        let pieces: Option<Vec<Piece>> = run.tracks.iter().map(|t| piece_of_track(task, t)).chain(run.vias.iter().map(|v| piece_of_via(task, &v.0))).collect();
        let fits = |p: &Piece| is_allowed(task, p, old) && world.fits(p);
        match pieces.filter(|all| all.iter().all(fits)) {
            Some(all) => {
                handles.extend(all.into_iter().map(|p| world.add(p)));
                out.worth += run.worth(task);
                out.runs.push(run);
            }
            None => {
                out.why.push(format!("no room for {}", name(net)));
                out.left.extend(run.pads);
                out.worth -= BLOCKED;
            }
        }
    }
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
fn lay_alike(board: &Board, task: &Task, fixed: &World, twins: &Twins, state: &mut State) -> Option<(usize, Alike)> {
    let mut with = board.clone();
    state.copper().0.add_to(&mut with).ok()?;
    let outlines = Outlines::without_rules(&with, MAX_ERROR);
    let network = Network::new(&outlines);
    let look = Look::new(&network, state);
    let own: Vec<_> = twins.iter().map(|t| look.layout(t.all().collect())).collect();
    // Their own copper goes, or makes way.
    let of_these: HashSet<NodeId> = own.iter().flat_map(|l| l.nodes()).collect();
    let mut world = fixed.clone();
    let place = |map: &HashMap<NodeId, usize>| of_these.iter().filter_map(|n| map.get(n).copied()).collect::<HashSet<usize>>();
    let (of_tracks, of_vias) = (place(&look.tracks), place(&look.vias));
    let tracks = state.tracks.iter().enumerate().filter(|(i, t)| t.is_alike && !of_tracks.contains(i)).filter_map(|(_, t)| piece_of_track(task, &t.is));
    let vias = state.vias.iter().enumerate().filter(|(i, v)| v.is_alike && !of_vias.contains(i)).filter_map(|(_, v)| piece_of_via(task, &v.is));
    tracks.chain(vias).for_each(|p| _ = world.add(p));
    // The best ones by themselves, and of these the one that is best everywhere.
    let runs: Vec<Vec<Run>> = own.iter().map(|l| look.runs(state, l, &Way::NONE)).collect();
    let worth: Vec<f64> = runs.iter().map(|r| r.iter().map(|r| r.worth(task)).sum()).collect();
    let mut order: Vec<usize> = (0..twins.len()).filter(|&i| !runs[i].is_empty()).collect();
    order.sort_by(|&a, &b| worth[b].total_cmp(&worth[a]).then(a.cmp(&b)));
    order.truncate(TRIED);
    let all = |i: usize, world: &mut World, keeps: bool| -> Vec<(usize, Take)> {
        let handles: Vec<_> = runs[i].iter().flat_map(|r| {
            let vias = r.vias.iter().filter_map(|v| piece_of_via(task, &v.0));
            r.tracks.iter().filter_map(|t| piece_of_track(task, t)).chain(vias).collect::<Vec<_>>()
        }).map(|p| world.add(p)).collect();
        let others = (0..twins.len()).filter(|&j| j != i);
        let out = others.map(|j| (j, take(&look, state, task, &mut world.clone(), &twins[i].to(&with, &twins[j]), &twins[i], keeps))).collect();
        handles.into_iter().for_each(|h| world.remove(h));
        out
    };
    let best = order.into_iter().map(|i| (all(i, &mut world, false).iter().map(|t| t.1.worth).sum::<f64>() + worth[i], i)).max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)))?.1;
    let found = all(best, &mut world, true);
    let mut told = Alike { name: twins[best].name.clone(), copies: Vec::new() };
    let (mut no_tracks, mut no_vias) = (HashSet::<usize>::new(), HashSet::<usize>::new());
    let mut new = State::default();
    for (j, take) in found {
        // What it had until now goes, but where it needs a way of its own.
        for run in own[j].runs.iter() {
            let parts = &own[j].parts;
            if run.pads.iter().any(|p| take.left.contains(&(parts[p.0], p.1))) {
                continue;
            }
            for c in &run.copper {
                if let Some(&i) = look.tracks.get(&c.node) {
                    no_tracks.insert(i);
                    let t = &state.tracks[i].is;
                    if let Some((a, b)) = c.cut {
                        let near = |p: Pt| if p.distance(a) < p.distance(b) { a } else { b };
                        let rest = [(t.a, near(t.a)), (near(t.b), t.b)].into_iter().filter(|r| r.0 != r.1);
                        new.tracks.extend(rest.map(|(a, b)| Held { is: NewTrack { a, b, ..t.clone() }, is_alike: false, is_ground: false }));
                    }
                }
                no_vias.extend(look.vias.get(&c.node));
            }
        }
        let twin = &twins[j];
        let way = twins[best].way.back().then(&twin.way);
        for run in take.runs {
            new.tracks.extend(run.tracks.into_iter().map(|is| Held { is, is_alike: true, is_ground: false }));
            new.vias.extend(run.vias.into_iter().map(|(is, is_ground)| Held { is, is_alike: true, is_ground }));
        }
        let mut why = take.why;
        why.extend(twin.others.iter().map(|&p| format!("{} stands differently", board.footprints[p].reference())));
        told.copies.push(Copied { name: twin.name.clone(), way: way.words(), same: Same::default(), why });
    }
    // The first one stays as it is.
    for r in &own[best].runs {
        for c in &r.copper {
            look.tracks.get(&c.node).into_iter().for_each(|&i| state.tracks[i].is_alike = true);
            look.vias.get(&c.node).into_iter().for_each(|&i| state.vias[i].is_alike = true);
        }
    }
    let mut i = 0..;
    state.tracks.retain(|_| i.next().is_none_or(|i| !no_tracks.contains(&i)));
    let mut i = 0..;
    state.vias.retain(|_| i.next().is_none_or(|i| !no_vias.contains(&i)));
    state.tracks.extend(new.tracks);
    state.vias.extend(new.vias);
    Some((best, told))
}

/// Takes away what is too close to tracks that are alike now, and what hangs loose then.
fn clear(board: &Board, task: &Task, fixed: &World, state: &mut State) -> usize {
    let mut world = fixed.clone();
    let tracks = state.tracks.iter().filter(|t| t.is_alike).filter_map(|t| piece_of_track(task, &t.is));
    tracks.chain(state.vias.iter().filter(|v| v.is_alike).filter_map(|v| piece_of_via(task, &v.is))).for_each(|p| _ = world.add(p));
    let is_in_the_way = |p: Option<Piece>| p.is_none_or(|p| !world.fits(&p));
    let gone: Vec<NetId> = state.tracks.iter().filter(|t| !t.is_alike && is_in_the_way(piece_of_track(task, &t.is))).map(|t| t.is.net)
        .chain(state.vias.iter().filter(|v| !v.is_alike && is_in_the_way(piece_of_via(task, &v.is))).map(|v| v.is.net)).collect();
    // The lines of a pair lie side by side again only if they are laid together.
    let partner = |n: &NetId| Some((n.0, task.nets[n.0 as usize].partner.as_ref()?.net));
    let pairs: BTreeSet<u32> = gone.iter().filter_map(partner).flat_map(|(a, b)| [a, b]).collect();
    state.tracks.retain(|t| t.is_alike || !pairs.contains(&t.is.net.0) && !is_in_the_way(piece_of_track(task, &t.is)));
    state.vias.retain(|v| v.is_alike || !pairs.contains(&v.is.net.0) && !is_in_the_way(piece_of_via(task, &v.is)));
    trim(board, task, state);
    gone.len()
}

fn trim(board: &Board, task: &Task, state: &mut State) {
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
    ends::trim(task, &mut copper, count, &ends::Around { board: Some(board), is_plane: &is_plane, open: &[] });
    // What is left stands in the same order, and tracks may have got shorter.
    let mut tracks = copper.tracks.into_iter().peekable();
    let is_same = |a: &NewTrack, b: &NewTrack| (a.net, a.layer, a.width) == (b.net, b.layer, b.width)
        && [b.a, b.b].iter().all(|&p| ecad_poly::Segment { a: a.a, b: a.b }.distance_to(p) <= 2_000);
    state.tracks.retain_mut(|t| {
        let Some(new) = tracks.next_if(|n| is_same(&t.is, n)) else { return false };
        t.is = new;
        true
    });
    let mut vias = copper.vias.into_iter().peekable();
    state.vias.retain(|v| vias.next_if(|n| *n == v.is).is_some());
}

/// The copper of a board as people have to pay for it, in millimetres of track.
fn cost(task: &Task, copper: &Copper) -> f64 {
    let price = |l| task.layers.iter().position(|o| *o == l).map_or(1.0, |i| f64::from(task.prices[i]));
    copper.tracks.iter().map(|t| t.a.distance(t.b) / 1e6 * price(t.layer)).sum::<f64>() + VIA * copper.vias.len() as f64
}

/// Compares the tracks of circuits that stand alike. The first of each is the one with this place.
fn compare(board: &Board, copper: &Copper, groups: &[Twins], told: &mut [(usize, Alike)]) {
    let mut with = board.clone();
    if copper.add_to(&mut with).is_err() {
        return;
    }
    let outlines = Outlines::without_rules(&with, MAX_ERROR);
    let network = Network::new(&outlines);
    for (twins, (first, told)) in groups.iter().zip(told) {
        let others = twins.iter().enumerate().filter(|(j, _)| j != first).map(|t| t.1);
        for (t, c) in others.zip(&mut told.copies) {
            c.same = same_copper(&network, &twins[*first], &twins[*first].to(&with, t));
        }
    }
}

/// How many of these there are and how much of their copper is the same, whoever laid it.
pub fn sameness(board: &Board, copper: &Copper) -> Vec<Alike> {
    let roles = Roles::of(board);
    let groups = standing_alike(&Wiring::new(board, &roles));
    let copied = |t: &Twin| Copied { name: t.name.clone(), way: t.way.words(), same: Same::default(), why: Vec::new() };
    let mut told: Vec<(usize, Alike)> = groups.iter().map(|g| (0, Alike { name: g[0].name.clone(), copies: g[1..].iter().map(copied).collect() })).collect();
    compare(board, copper, &groups, &mut told);
    told.into_iter().map(|t| t.1).collect()
}

/// Makes the tracks of circuits that stand alike the same, if the board is as good with them as without. `out` is all that was
/// routed on the board, with its ground vias.
pub fn make(board: &Board, rules: &Rules, plan: &Arc<Plan>, watch: &Watch, out: &mut Outcome, log: bool) -> Vec<Alike> {
    let roles = Roles::of(board);
    let groups = standing_alike(&Wiring::new(board, &roles));
    if groups.is_empty() || watch.is_late() {
        return Vec::new();
    }
    let start = std::time::Instant::now();
    let say = |what: String| if log { eprintln!("alike {:6.2}: {what}", start.elapsed().as_secs_f64()) };
    let task = Task::planned(board, rules, &Places::new(board), plan.clone());
    let fixed = World::new(&task);
    let mut state = State::of(out);
    let mut told = Vec::new();
    let mut kept = Vec::new();
    for twins in groups {
        if let Some(t) = lay_alike(board, &task, &fixed, &twins, &mut state) {
            told.push(t);
            kept.push(twins);
        }
    }
    say(format!("{} groups are alike", kept.len()));
    let gone = clear(board, &task, &fixed, &mut state);
    let before = (out.open.len(), cost(&task, &out.copper));
    say(format!("{gone} pieces were in the way"));
    let mut best: Option<Outcome> = None;
    for all in [false, true] {
        let start = if all { state.only(true) } else { state.clone() };
        let Some(new) = finished(board, rules, plan, watch, &start, out) else { continue };
        let now = (new.open.len(), cost(&task, &new.copper));
        say(format!("{}: open {} and {}, cost {:.0} and {:.0}, vias {} and {}", if all { "all others anew" } else { "only what was in the way" }, before.0, now.0, before.1, now.1, out.copper.vias.len(), new.copper.vias.len()));
        if best.as_ref().is_none_or(|b| (now.0, now.1) < (b.open.len(), cost(&task, &b.copper))) {
            best = Some(new);
        }
    }
    if let Some(best) = best.filter(|b| b.open.len() <= before.0 && cost(&task, &b.copper) <= before.1 * WORTH_IT) {
        *out = best;
    } else {
        say("it stays as it was".into());
    }
    compare(board, &out.copper, &kept, &mut told);
    told.into_iter().map(|t| t.1).collect()
}

/// Routes what is open, with this copper on the board.
fn finished(board: &Board, rules: &Rules, plan: &Arc<Plan>, watch: &Watch, state: &State, old: &Outcome) -> Option<Outcome> {
    let (copper, ground_vias) = state.copper();
    let mut with = board.clone();
    copper.add_to(&mut with).ok()?;
    let task = Task::planned(&with, rules, &Places::new(&with), plan.clone());
    let found = route_task(task, &with, rules, &watch.quiet_part(), false);
    let mut new = Outcome { copper, ground_vias, open: found.open, wanted: old.wanted, ..old.clone() };
    let first = new.copper.vias.len() - ground_vias;
    new.copper.tracks.extend(found.copper.tracks);
    new.copper.vias.splice(first..first, found.copper.vias);
    stitch::add_ground_vias(board, rules, plan, watch, &mut new);
    let mut shorts: BTreeMap<NetId, usize> = BTreeMap::new();
    new.copper.vias.iter().filter(|v| v.short.is_some()).for_each(|v| *shorts.entry(v.net).or_default() += 1);
    new.short_vias.retain(|g| shorts.contains_key(&g.net));
    Some(new)
}
