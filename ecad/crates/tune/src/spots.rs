//! Shapes for one place each, and pairs that go in a zigzag.

use crate::{Found, Known, Shape, areas, plan};
use ecad_board::{Board, Edit, EditError, Layer, LayerSet, NetId};
use ecad_connect::settle_nets;
use ecad_geom::{Nm, Pt};
use ecad_poly::Segment;
use ecad_route::{Near, Pattern, Place, Purpose, Reason, SavedShape, Task, Tuning, Zigzag, Zigzagged};
use ecad_sexpr::NodeId;

/// Where a line has to get longer.
#[derive(Clone, PartialEq, Debug)]
pub struct Spot {
    pub nets: Vec<NetId>,
    pub layer: Layer,
    pub at: Pt,
    pub add: Nm,
    /// Teeth may take no more of the line than this, even if they have to be higher.
    pub span: Nm,
    /// Legs that go straight away from the line and back get the same length with less of it apart from the other one,
    /// but teeth with slanted sides are gentler.
    pub is_steep: bool,
}

/// What became of the spots.
#[derive(Clone, Debug, Default)]
pub struct Laid {
    pub shapes: Vec<NodeId>,
    /// By how much the line got longer at each spot, and how far from it.
    pub gained: Vec<(Nm, f64)>,
}

/// Everything that is in a shape already, so that nothing is laid on it.
fn shaped(board: &Board, nets: &[NetId]) -> Vec<Segment> {
    let tracks = SavedShape::all(board).into_iter().flat_map(|s| s.tracks);
    let tracks = tracks.map(|t| &board.tracks[t]).filter(|t| nets.contains(&t.net));
    tracks.map(|t| Segment { a: t.start, b: t.end }).collect()
}

fn on(board: &Board, nets: &[NetId], layer: Layer) -> Vec<Place> {
    let tracks = board.tracks.iter().zip(0..).filter(|(t, _)| nets.contains(&t.net) && t.layer == layer);
    tracks.map(|(_, i)| Place::Track(i)).collect()
}

/// Lays teeth at each of the spots, as near to it as there is room. One step to undo, or a part of the last one.
/// They may cut an area of copper apart, so call [`stay_whole`] at the end.
pub fn lay_at(board: &mut Board, spots: &[Spot], label: &str, along: bool) -> Result<Laid, EditError> {
    settle_nets(board);
    let known = Known::of(board);
    let mut laid = Laid::default();
    let mut shapes: Vec<Shape> = Vec::new();
    let mut changes = None;
    {
        let places = known.places(board);
        let mut router = plan::router(board, &known, &places);
        for spot in spots {
            let tracks = router.items_of(&on(board, &spot.nets, spot.layer));
            let mut keep = shaped(board, &spot.nets);
            let legs = shapes.iter().filter(|s| spot.nets.contains(&s.shaped.net)).flat_map(|s| &s.shaped.points);
            keep.extend(legs.flat_map(|p| p.windows(2)).map(|p| Segment { a: p[0], b: p[1] }));
            let task = Task { tracks, add: Some(spot.add), keep, ..Task::default() };
            let near = Near::At(spot.at);
            let pattern = if spot.is_steep { Pattern::Accordion } else { Pattern::Sawtooth };
            let tuning = Tuning { pattern, span: Some(spot.span), near, ..Tuning::default() };
            let is_enough = router.start_tuning(task, tuning.clone());
            let Some(tuner) = router.tuner() else {
                laid.gained.push((0, 0.0));
                continue;
            };
            let new: Vec<_> = tuner.shaped().cloned().collect();
            let off = new.iter().flat_map(|s| s.points.iter().flatten()).map(|p| p.distance(spot.at) * 1e-6);
            laid.gained.push((tuner.gain(), off.fold(f64::INFINITY, f64::min).min(1e6)));
            let wanted = [0, 0, i64::from(spot.add)];
            let reason = Reason { purpose: Purpose::Skew, wanted, is_time: false, is_enough };
            if let Some(now) = router.finish(false) {
                changes = Some(now);
                shapes.extend(new.into_iter().map(|shaped| Shape { shaped, tuning: tuning.clone(), reason: reason.clone() }));
            }
        }
    }
    let Some(changes) = changes else { return Ok(laid) };
    laid.shapes = Found { changes, shapes }.store(board, label, along)?;
    settle_nets(board);
    Ok(laid)
}

/// How far the lines of some pairs may run without each other by the rules of the board, and how far they do, in
/// nanometres. `None` where no rule says it.
pub fn alone(board: &Board, pairs: &[[NetId; 2]]) -> Vec<Option<(Nm, i64)>> {
    ecad_drc::measure(board, &Known::of(board).rules, &[], pairs).alone
}

/// Takes those of the new shapes off that cut an area of copper apart. `before` is the board without them. This fills
/// all areas and so takes a while. Gives what is gone.
pub fn stay_whole(board: &mut Board, before: &Board, shapes: &[NodeId], label: &str) -> Result<Vec<NodeId>, EditError> {
    settle_nets(board);
    let known = Known::of(board);
    areas::keep_whole(board, &known, before, shapes, label)
}

/// Whether tracks on some layers that were moved have cut an area of copper apart.
fn is_cut(board: &Board, before: &Board, known: &Known, layers: LayerSet) -> bool {
    let areas = board.zones.iter().fold(LayerSet::EMPTY, |all, z| all | z.layers);
    let count = |b: &Board| ecad_fill::gaps(b, &known.rules).len();
    (areas & layers) != LayerSet::EMPTY && count(board) > count(before)
}

/// Takes the teeth off that make one line of a pair longer. Gives how many there were.
pub fn take_teeth_off(board: &mut Board, nets: &[NetId], label: &str, along: bool) -> Result<usize, EditError> {
    let is_own = |s: &SavedShape| s.purpose != Purpose::Pair && s.tracks.iter().all(|&t| nets.contains(&board.tracks[t].net));
    let shapes: Vec<SavedShape> = SavedShape::all(board).into_iter().filter(is_own).collect();
    if shapes.is_empty() {
        return Ok(0);
    }
    let take = |e: &mut Edit| {
        let mut count = 0;
        for shape in &shapes {
            count += usize::from(!shape.take_off(e)?.is_empty());
        }
        Ok(count)
    };
    let count = if along { board.edit_along(label, take)? } else { board.edit(label, take)? };
    settle_nets(board);
    Ok(count)
}

/// Leads the straight stretches of a pair in a slight zigzag, wherever there is room. `nets` are those of both lines.
/// Gives the stretches that are led like that now, none if nothing has changed.
pub fn weave(
    board: &mut Board,
    nets: &[Vec<NetId>; 2],
    zigzag: impl Fn(Layer) -> Option<Zigzag>,
    label: &str,
    along: bool,
) -> Result<Vec<Zigzagged>, EditError> {
    let before = board.clone();
    settle_nets(board);
    let known = Known::of(board);
    let (mut done, mut changes) = (Vec::new(), None);
    let mut on_layers = LayerSet::EMPTY;
    {
        let places = known.places(board);
        let mut router = plan::router(board, &known, &places);
        let mut layers: Vec<Layer> = board.tracks.iter().filter(|t| nets[0].contains(&t.net)).map(|t| t.layer).collect();
        layers.sort_unstable();
        layers.dedup();
        for layer in layers {
            let Some(zigzag) = zigzag(layer) else { continue };
            let [tracks, partner] = [0, 1].map(|i| router.items_of(&on(board, &nets[i], layer)));
            if tracks.is_empty() || partner.is_empty() {
                continue;
            }
            let keep = nets.iter().flat_map(|n| shaped(board, n)).collect();
            let new = router.start_weaving(Task { tracks, partner, keep, ..Task::default() }, &zigzag);
            if new.is_empty() {
                router.cancel();
            } else if let Some(now) = router.finish(false) {
                changes = Some(now);
                done.extend(new);
                on_layers.insert(layer);
            }
        }
    }
    let Some(changes) = changes else { return Ok(Vec::new()) };
    Found { changes, shapes: Vec::new() }.store(board, label, along)?;
    settle_nets(board);
    if is_cut(board, &before, &known, on_layers) {
        *board = before;
        done.clear();
    }
    Ok(done)
}
