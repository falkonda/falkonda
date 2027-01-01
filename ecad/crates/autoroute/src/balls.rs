//! Chips with many balls below, where each ball goes down by itself.
//!
//! Saving vias is wrong there: a track that goes between the balls to a via further away shuts the way of all
//! balls that it passes, so in the end most of them fight for the top layer. And what goes down below the chip
//! has to come up again elsewhere, so vias are cheap close to all pads of the net, not only below the chip.

use crate::grid::Maps;
use crate::solid::Solid;
use crate::task::{Gap, LEAST_GAP, SLACK, Task, Thing};
use ecad_board::{Board, PadKind};
use ecad_geom::{Nm, Rect, Vec2};
use std::collections::HashMap;
use std::sync::Arc;

/// What a via costs such nets, in millimetres of track.
pub(crate) const PRICE: f64 = 0.4;
/// That is so close to its pads only. Further away it costs so much more, or lines change their layer on the way, too.
pub(crate) const NEAR: f64 = 1.5;
pub(crate) const FAR: f64 = 3.0;

/// Which nets start below a chip with so many balls that each should have a via of its own.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Down {
    #[default]
    Never,
    /// Only if vias may end inside the board, then from the start, though such vias come later. Others have no room between its
    /// balls, but only in the few places without some, so each via that is not needed is in the way.
    Short,
    Always,
}

impl Down {
    /// Whether vias are cheap for it on a board that may have some that end inside.
    pub(crate) fn is_on(self, has_short_vias: bool) -> bool {
        self == Down::Always || self == Down::Short && has_short_vias
    }
}

/// Where a track of the usual width does not fit between two vias of the last chip, but the thinnest one does, it may get as thin.
fn make_thin_between(task: &mut Task) {
    let Some((at, pitch)) = task.sites.last().map(|s| (s.at, s.pitch)) else { return };
    let most: Vec<Vec<f64>> = (0..task.classes.len()).map(|c| {
        let via = task.classes[c].small_via.unwrap_or(task.classes[c].via).width;
        (0..task.layers.len()).map(|l| pitch - via - 2.0 * (task.gap_at([c; 2], 1 << l, at).via + SLACK)).collect()
    }).collect();
    for net in &mut task.nets {
        let Some(class) = task.classes.get(net.class) else { continue };
        for ((neck, &thinnest), &most) in net.neck.iter_mut().zip(&class.thinnest).zip(&most[net.class]) {
            if *neck > most && thinnest <= most {
                *neck = thinnest;
            }
        }
    }
}

/// Marks the nets of chips with so many balls so close together that not all of them get out on one layer.
pub(crate) fn mark(board: &Board, task: &mut Task) {
    /// All balls of smaller ones are close to the rim. Memory chips have 78 or 96.
    const LEAST: usize = 64;
    /// Balls that are further apart let several tracks through.
    const PITCH: f64 = 1.3e6;
    /// How many places of the grid have balls, at least. Chips with pins along their rim have far fewer.
    const FULL: f64 = 0.5;
    if task.layers.len() < 4 {
        return;
    }
    for f in &board.footprints {
        let pads: Vec<_> = f.pads.iter().filter(|p| p.kind == PadKind::Smd && task.layers.iter().any(|&l| p.layers.contains(l))).collect();
        if pads.len() < LEAST {
            continue;
        }
        let at: Vec<_> = pads.iter().map(|p| p.position.vec()).collect();
        let nearest = |i: usize| (0..at.len()).filter(|&k| k != i).map(|k| (at[k] - at[i]).length()).fold(f64::INFINITY, f64::min);
        let mut pitches: Vec<f64> = (0..at.len()).map(nearest).collect();
        pitches.sort_by(f64::total_cmp);
        let pitch = pitches[pitches.len() / 2];
        let (width, height) = Rect::of(at.iter().map(|b| b.round())).size();
        let places = (width as f64 / pitch + 1.0) * (height as f64 / pitch + 1.0);
        if pitch < PITCH && pads.len() as f64 > FULL * places {
            let ball = pads.iter().map(|p| p.stack.on(task.layers[0]).size).map(|s| s.x.min(s.y) as f64 / 2.0).fold(f64::INFINITY, f64::min);
            let mut with_room = 0;
            for p in pads.iter().filter(|p| p.net.0 != 0) {
                let class = task.nets[p.net.0 as usize].class;
                let via = task.classes[class].small_via.unwrap_or(task.classes[class].via);
                let gap = task.gap_at([class; 2], 1, p.position.vec()).via.max(LEAST_GAP);
                let has_room = pitch * std::f64::consts::FRAC_1_SQRT_2 >= via.width / 2.0 + gap + ball;
                with_room += usize::from(has_room);
                // One that was led down already needs no other via here.
                if is_led(task, p.net.0, p.position.vec(), pitch) {
                    continue;
                }
                let net = &mut task.nets[p.net.0 as usize];
                net.goes_down = net.goes_down.max(if has_room { Down::Always } else { Down::Short });
            }
            if 2 * with_room > pads.len() {
                let layers = (0..task.layers.len()).filter(|&l| pads.iter().any(|p| p.layers.contains(task.layers[l]))).fold(0, |all, l| all | 1 << l);
                find_sites(task, &at, pitch, layers);
                make_thin_between(task);
            }
            look_ahead(task, &pads.iter().map(|p| (p.position.vec(), p.net.0)).collect::<Vec<_>>());
            let rim = Rect::of(at.iter().map(|b| b.round())).grown((-pitch / 2.0) as Nm);
            pads.iter().filter(|p| rim.contains(p.position)).for_each(|p| lead_between(task, p.position.vec(), p.net.0, pitch, ball));
        }
    }
}

/// Whether a ball has a via right beside it that it is joined to.
fn is_led(task: &Task, net: u32, at: Vec2, pitch: f64) -> bool {
    let pins = || task.nets[net as usize].pins.iter().map(|&p| &task.pins[p as usize]);
    let Some(ball) = pins().find(|p| p.is_pad && (p.center - at).length() < 1_000.0) else { return false };
    pins().any(|p| !p.is_pad && p.group == ball.group && p.layers().count_ones() > 1 && (p.center - at).length() < 1.1 * pitch)
}

/// A place in the middle of four balls, where a via for one of them leaves the lanes between them free.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Site {
    pub at: Vec2,
    /// From one to the next.
    pub pitch: f64,
    /// The layers of the balls.
    pub balls: u32,
    /// Counts the chips that have such places.
    pub chip: usize,
}

/// Finds the middles between the balls of a chip.
fn find_sites(task: &mut Task, balls: &[Vec2], pitch: f64, layers: u32) {
    /// So many of the four balls around it have to be there. Between the two halves of a memory chip there are only two.
    const LEAST: usize = 2;
    // The chip may be turned by any angle.
    let near = |a: Vec2| balls.iter().map(move |&b| b - a).filter(|d| (0.95..1.05).contains(&(d.length() / pitch)));
    let Some(u) = balls.iter().find_map(|&a| near(a).next()) else { return };
    let v = Vec2::new(-u.y, u.x);
    let mut around: HashMap<(i64, i64), (usize, Vec2)> = HashMap::new();
    for &b in balls {
        for (i, k) in [(0.5, 0.5), (0.5, -0.5), (-0.5, 0.5), (-0.5, -0.5)] {
            let at = b + Vec2::new(i * u.x + k * v.x, i * u.y + k * v.y);
            let from = at - balls[0];
            let key = |w: Vec2| (2.0 * (from.x * w.x + from.y * w.y) / (u.x * u.x + u.y * u.y)).round() as i64;
            around.entry((key(u), key(v))).or_insert((0, at)).0 += 1;
        }
    }
    let u1 = u.scaled(1.0 / u.length());
    let turned = |p: Vec2| Vec2::new(p.x * u1.x + p.y * u1.y, p.y * u1.x - p.x * u1.y);
    let (mut low, mut high) = (Vec2::new(f64::INFINITY, f64::INFINITY), Vec2::new(f64::NEG_INFINITY, f64::NEG_INFINITY));
    for b in balls.iter().map(|&b| turned(b)) {
        (low, high) = (Vec2::new(low.x.min(b.x), low.y.min(b.y)), Vec2::new(high.x.max(b.x), high.y.max(b.y)));
    }
    let is_inside = |p: Vec2| p.x > low.x && p.x < high.x && p.y > low.y && p.y < high.y;
    let mut at: Vec<Vec2> = around.into_values().filter(|a| a.0 >= LEAST && is_inside(turned(a.1))).map(|a| a.1).collect();
    at.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    let chip = task.sites.last().map_or(0, |s| s.chip + 1);
    task.sites.extend(at.into_iter().map(|at| Site { at, pitch, balls: layers, chip }));
}

/// Makes places beside the pattern a bit dearer for vias, and those in it for tracks. Each of its places will most likely be needed
/// by one of the balls around it, and without this it takes many rounds until all have found that out.
pub(crate) fn learn(task: &Task, maps: &mut Maps) {
    const ASIDE: f32 = 1.5;
    const IN_THE_WAY: f32 = 1.0;
    /// How far tracks stay away from the middle of a via, so that one lane is left between two of them.
    const REACH: f64 = 0.36;
    let layers = task.layers.len();
    // For vias the least of all places near a block counts, for tracks how many points of a block are in the way.
    let (mut vias, mut tracks): (HashMap<usize, f32>, HashMap<usize, f32>) = Default::default();
    for s in &task.sites {
        let own = maps.grid.nearest(s.at);
        let [x0, y0, x1, y1] = maps.grid.around(&Rect::of([s.at.round()]), s.pitch / 2.0);
        for (x, y) in (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))) {
            let i = y * maps.grid.columns + x;
            let price = if i == own { 0.0 } else { ASIDE };
            let all = vias.entry(maps.history_at(layers, x, y)).or_insert(price);
            *all = all.min(price);
            if (maps.grid.point(i) - s.at).length() < REACH * s.pitch {
                for l in (0..layers).filter(|l| s.balls >> l & 1 == 0) {
                    *tracks.entry(maps.history_at(l, x, y)).or_default() += IN_THE_WAY / 4.0;
                }
            }
        }
    }
    for (i, price) in vias.into_iter().chain(tracks) {
        maps.history[i] = maps.history[i].max(price);
    }
}

/// Remembers where laser vias may go down from the balls, on the layers below them.
fn look_ahead(task: &mut Task, balls: &[(Vec2, u32)]) {
    for &(at, net) in balls.iter().filter(|b| b.1 != 0) {
        let own = &task.nets[net as usize];
        let Some(top) = own.pins.iter().map(|&p| &task.pins[p as usize]).find(|p| p.center.round() == at.round()).map(|p| p.layers()) else { continue };
        let class = own.class;
        let from_here = task.shorts.iter().zip(&task.classes[class].shorts).filter(|(s, _)| s.kind == ecad_board::ViaKind::Micro && s.layers & top != 0);
        let (layers, width) = from_here.fold((0, 0.0f64), |(l, w), (s, size)| (l | s.layers & !top, w.max(size.width)));
        for l in (0..task.layers.len()).filter(|l| layers >> l & 1 == 1) {
            let gap = |c: usize| {
                let gap = task.gap_at([class, c], 1 << l, at);
                Gap { track: gap.via, via: gap.vias, ..gap }
            };
            let gaps: Vec<Gap> = (0..task.classes.len()).map(gap).collect();
            let known = task.gaps.iter().position(|g| *g == gaps).unwrap_or_else(|| {
                task.gaps.push(gaps);
                task.gaps.len() - 1
            });
            let solid = Arc::new(Solid::dot(at, width / 2.0));
            task.ahead.push(Thing { solid, layers: 1 << l, net, gaps: known as u32, stops_tracks: true, stops_vias: false, is_copper: false, is_area: false, around: None, spares: 0.0, only_small: false });
        }
    }
}

/// Lets the tracks of a ball that is not at the rim get so thin that they fit between two others. If not, all of them could only
/// go down, and soon there is no room for so many vias.
fn lead_between(task: &mut Task, at: Vec2, net: u32, pitch: f64, ball: f64) {
    /// To have a bit of room, if it is there. Few different widths need fewer maps.
    const EASE: f64 = 10_000.0;
    const STEP: f64 = 5_000.0;
    let own = &task.nets[net as usize];
    // Supplies have areas and need more than such a track.
    if own.power.is_some() || !own.planes.is_empty() {
        return;
    }
    let layers = own.pins.iter().map(|&p| &task.pins[p as usize]).find(|p| p.center.round() == at.round()).map_or(0, |p| p.layers());
    let beside = task.things.iter().filter(|t| t.is_copper && !t.is_area && t.net != net && t.layers & layers != 0 && t.solid.distance(at, 1.1 * pitch) < 1.1 * pitch);
    let gap = beside.map(|t| task.gap(t, own.class).track).fold(0.0, f64::max);
    let room = pitch - 2.0 * ball - 2.0 * gap;
    let class = &task.classes[own.class];
    let thin = |l: usize| (((room - EASE) / STEP).floor() * STEP).max(class.thinnest[l]);
    let neck = own.neck.iter().enumerate().map(|(l, &w)| if layers >> l & 1 == 1 && room >= class.thinnest[l] { w.min(thin(l)) } else { w }).collect();
    task.nets[net as usize].neck = neck;
}
