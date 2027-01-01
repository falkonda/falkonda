//! Evens a pair right where one of its lines falls behind, and leads pairs in a zigzag over the glass.

use ecad_say::word;
use crate::along::{Along, Cause};
use crate::glass::{Glass, Weave};
use ecad_advice::Advisor;
use ecad_board::{Board, EditError, Layer, NetId};
use ecad_geom::{MM, Nm, Pt};
use ecad_route::Zigzag;
use ecad_rules::Rules;
use ecad_shape::Places;
use ecad_signal::material::Cloth;
use ecad_sexpr::NodeId;
use ecad_tune::{Ask, Spot, alone, lay_at, stay_whole, take_teeth_off, wants};

/// Teeth take no more of a line than this if there is another way.
const SPAN: Nm = 5 * MM;
/// Less is not enough for teeth.
const LEAST: i64 = 300_000;
/// So far below what a rule allows they stay.
const CLOSE: i64 = 100_000;
/// How often what is left is looked at again.
const ROUNDS: usize = 3;

/// The way across the threads, in degrees. Less helps little on short ways, and more makes longer ones.
pub const ANGLE: f64 = 10.0;
/// How far a zigzag goes from side to side, in distances of the threads, and what is the least that helps.
const WIDE: [f64; 2] = [3.0, 0.8];

/// Teeth that were laid.
#[derive(Clone, PartialEq, Debug)]
pub struct Put {
    /// What they make good for.
    pub cause: Cause,
    pub at: Pt,
    pub layer: Layer,
    /// 0 if the first line got longer, 1 for the second one.
    pub line: usize,
    /// By so much, in millimetres.
    pub add: f64,
    /// How far they are from the place itself, in millimetres.
    pub off: f64,
}

#[derive(Clone, Debug)]
pub struct Mended {
    pub before: Along,
    /// The same as before if nothing was better.
    pub after: Along,
    pub put: Vec<Put>,
    /// Older teeth that are gone.
    pub taken_off: usize,
    /// Why the pair was left as it was, or not all could be done.
    pub but: Option<&'static str>,
    shapes: Vec<NodeId>,
}

impl Mended {
    pub fn has_changed(&self) -> bool {
        self.taken_off + self.put.len() > 0
    }
}

/// A pair that was led in a zigzag.
#[derive(Clone, Debug)]
pub struct Woven {
    pub before: Weave,
    pub after: Weave,
    /// How much of the way goes in a zigzag now, in millimetres, and how far it goes from side to side in the mean.
    pub length: f64,
    pub wide: f64,
    /// How much longer both lines are, in millimetres.
    pub longer: f64,
    pub but: Option<&'static str>,
}

fn advisor(board: &Board, older: Option<&Advisor>) -> Advisor {
    let rules = Rules::load(board, &Places::new(board));
    match older {
        Some(a) => a.again(board, &rules),
        None => Advisor::new(board, &rules),
    }
}

/// How much is wrong with a pair, to compare two ways of it.
fn harm(a: &Along) -> f64 {
    let over = |lag: f64| (lag.abs() - a.needs.lag).max(0.0);
    let on_the_way: f64 = a.marks.iter().map(|m| over(m.lag) * (m.to[0] - m.from[0])).sum();
    on_the_way / a.length[0].max(1.0) + over(a.end) + 0.05 * a.end.abs()
}

/// Teeth are a small evil of their own, so more of them have to be worth it.
fn worth(a: &Along, teeth: usize) -> f64 {
    harm(a) + 0.05 * a.needs.lag * teeth as f64
}

struct Planned {
    spot: Spot,
    cause: Cause,
    line: usize,
}

/// Where to lay teeth, and how much of them. `full` are layers without room for more.
fn plan(a: &Along, advisor: &Advisor, full: &[Layer]) -> Vec<Planned> {
    let reach = a.needs.edge / a.delay.max(1.0);
    let mut out: Vec<Planned> = Vec::new();
    // What the teeth so far do to the lag.
    let mut done = 0.0;
    let mut add = |k: usize, is_end: bool, lag: f64, cause: Cause| -> bool {
        // The line that is ahead gets longer.
        let line = usize::from(lag < 0.0);
        let near = |i: &usize| (a.marks[*i].from[0] - a.marks[k].from[0]).abs();
        let free = (0..a.marks.len()).filter(|&i| !full.contains(&a.marks[i].place.layer));
        let Some(i) = free.min_by(|a, b| near(a).total_cmp(&near(b))) else { return false };
        let m = &a.marks[i];
        let single = advisor.lines.single(&m.place, m.sizes[2 * line]);
        let long = lag.abs() / single.map_or(a.delay, |s| s.delay) * f64::from(MM);
        let at = m.points[line][usize::from(is_end)];
        let spot = Spot { nets: a.nets[line].clone(), layer: m.place.layer, at, add: long.round() as Nm, span: SPAN, is_steep: false };
        out.push(Planned { spot, cause, line });
        true
    };
    let cause_of = |k: usize| {
        let before = a.jumps.iter().filter(|j| j.before <= k);
        let worst = before.max_by(|a, b| (a.before, a.lag.abs()).partial_cmp(&(b.before, b.lag.abs())).expect("no NaN"));
        worst.map_or(Cause::Pads, |j| j.cause)
    };
    for (k, m) in a.marks.iter().enumerate() {
        if (m.lag + done).abs() <= a.needs.lag {
            continue;
        }
        let soon = a.marks[k..].iter().take_while(|n| n.from[0] - m.from[0] < reach);
        if soon.clone().any(|n| (n.lag + done).abs() <= a.needs.lag) {
            continue;
        }
        // The lag that it has for most of what comes next.
        let long = soon.max_by(|a, b| (a.to[0] - a.from[0]).total_cmp(&(b.to[0] - b.from[0])));
        let lag = long.unwrap_or(m).lag + done;
        if add(k, false, lag, cause_of(k)) {
            done -= lag;
        }
    }
    let end = a.end + done;
    if end.abs() > a.needs.lag / 2.0 && !a.marks.is_empty() {
        add(a.marks.len() - 1, true, end, Cause::Pads);
    }
    out
}

/// The nets of a pair, two by two.
fn couples(a: &Along, advisor: &Advisor) -> Vec<[NetId; 2]> {
    a.nets[0].iter().filter_map(|&p| Some([p, advisor.intent.net(p).partner?])).collect()
}

/// How much more of the way its lines may run without each other, in nanometres. Negative if it is too much already.
fn room_alone(board: &Board, a: &Along, advisor: &Advisor) -> i64 {
    let all = alone(board, &couples(a, advisor)).into_iter().flatten();
    all.map(|(most, now)| i64::from(most) - now).min().unwrap_or(i64::from(Nm::MAX))
}

/// How many lengths on the board are not as its rules want them.
fn wrong(board: &Board) -> usize {
    wants(board, &Ask::Rules).iter().filter(|w| !w.is_open && !w.is_good()).count()
}

/// How pairs are mended.
#[derive(Clone, Copy, Default, Debug)]
pub struct How {
    /// Of the signals, in bits per second, for those who know better than what is usual.
    pub speed: Option<f64>,
    /// Also where the rules of the board say that the lines may not run without each other for so long. That is a
    /// choice between two evils: teeth are a small one, being behind all the way is mostly a larger one.
    pub is_free: bool,
}

/// Why nothing or not all was done: a rule about lines without each other is in the way, so [`How::is_free`] helps.
pub const RULED: &str = word!("its lines may not run without each other for longer, by the rules of the board");

/// Evens pairs where one of their lines falls behind. Teeth that are there already go first, as they often are at the
/// other end of the board. A pair stays as it was if it gets no better. It is one step to undo, or a part of the last one
/// with `along`. `told` hears of each pair that is done. `None` stands for what is no pair that can be followed.
pub fn mend(
    board: &mut Board,
    nets: &[NetId],
    how: How,
    label: &str,
    along: bool,
    mut told: impl FnMut(usize),
) -> Result<Vec<Option<Mended>>, EditError> {
    let original = board.clone();
    let mut all = Vec::new();
    let mut has_changed = along;
    let mut now = advisor(board, None);
    for (i, &net) in nets.iter().enumerate() {
        let one = mend_one(board, &now, net, how, label, has_changed)?;
        if one.as_ref().is_some_and(Mended::has_changed) {
            now = advisor(board, Some(&now));
            has_changed = true;
        }
        all.push(one);
        told(i + 1);
    }
    let shapes: Vec<NodeId> = all.iter().flatten().flat_map(|m| m.shapes.iter().copied()).collect();
    if shapes.is_empty() {
        return Ok(all);
    }
    let gone = stay_whole(board, &original, &shapes, label)?;
    if !gone.is_empty() {
        now = advisor(board, Some(&now));
    }
    for m in all.iter_mut().flatten().filter(|m| m.shapes.iter().any(|s| gone.contains(s))) {
        m.but = Some(word!("some teeth would have cut a copper area apart"));
        let net = m.before.net;
        if let Some(now) = Along::of(&now, board, net, how.speed) {
            m.after = now;
        }
        m.shapes.retain(|s| !gone.contains(s));
    }
    Ok(all)
}

fn mend_one(board: &mut Board, first: &Advisor, net: NetId, how: How, label: &str, along: bool) -> Result<Option<Mended>, EditError> {
    let How { speed, is_free } = how;
    let Some(before) = Along::of(first, board, net, speed) else { return Ok(None) };
    let mut told = Mended { after: before.clone(), before, put: Vec::new(), taken_off: 0, but: None, shapes: Vec::new() };
    if told.before.is_good() {
        return Ok(Some(told));
    }
    let original = board.clone();
    let nets: Vec<NetId> = told.before.nets.iter().flatten().copied().collect();
    let room = |board: &Board, a: &Along| if is_free { i64::from(Nm::MAX) } else { room_alone(board, a, first) };
    let old_room = room(&original, &told.before);
    let mut is_ruled = false;
    let mut best: Option<(Along, Vec<Put>, Vec<NodeId>, usize, Board)> = None;
    // At first with the teeth that are there taken off, then beside them.
    // Where the rules leave little room for lines without each other, steep legs take less of it than teeth.
    for (is_steep, keeps) in [(false, false), (false, true), (true, false), (true, true)] {
        if is_steep && !is_ruled {
            break;
        }
        let mut tried = original.clone();
        let taken_off = if keeps { 0 } else { take_teeth_off(&mut tried, &nets, label, along)? };
        if !keeps && taken_off == 0 {
            continue;
        }
        // Without old teeth to take off there is no room to win.
        if keeps && old_room < LEAST {
            is_ruled = true;
            break;
        }
        let (mut put, mut shapes) = (Vec::new(), Vec::new());
        let mut full: Vec<Layer> = Vec::new();
        // What is known of the board as it is now, and how much room its rules leave.
        let (mut now, mut a, mut left) = (None, told.before.clone(), old_room);
        if !keeps {
            let new = advisor(&tried, Some(first));
            match Along::of(&new, &tried, net, speed) {
                Some(found) => (a, now) = (found, Some(new)),
                None => continue,
            }
            left = room(&tried, &a);
        }
        for _ in 0..ROUNDS {
            let planned = if a.is_good() { Vec::new() } else { plan(&a, now.as_ref().unwrap_or(first), &full) };
            let has_changed = along || taken_off + put.len() > 0;
            if !planned.is_empty() {
                // All of them together may take what the rules leave.
                let share = (left - CLOSE) / planned.len() as i64;
                let span = share.max(LEAST).min(i64::from(SPAN)) as Nm;
                let spots: Vec<Spot> = planned.iter().map(|p| Spot { span, is_steep, ..p.spot.clone() }).collect();
                let laid = lay_at(&mut tried, &spots, label, has_changed)?;
                for (p, (gain, off)) in planned.iter().zip(&laid.gained) {
                    if gain * 10 < p.spot.add * 9 {
                        full.push(p.spot.layer);
                    }
                    if *gain > 0 {
                        let add = f64::from(*gain) / f64::from(MM);
                        put.push(Put { cause: p.cause, at: p.spot.at, layer: p.spot.layer, line: p.line, add, off: *off });
                    }
                }
                if laid.shapes.is_empty() {
                    continue;
                }
                shapes.extend(laid.shapes);
                let new = advisor(&tried, Some(first));
                let Some(found) = Along::of(&new, &tried, net, speed) else { break };
                (a, now) = (found, Some(new));
                left = room(&tried, &a);
            }
            let is_done = a.is_good() || planned.is_empty();
            if left < 0.min(old_room) {
                is_ruled = true;
                break;
            }
            if best.as_ref().is_none_or(|b| worth(&a, put.len()) < worth(&b.0, b.1.len())) {
                best = Some((a.clone(), put.clone(), shapes.clone(), taken_off, tried.clone()));
            }
            if is_done {
                break;
            }
        }
        if best.as_ref().is_some_and(|b| b.0.is_good()) {
            break;
        }
    }
    let Some((after, put, shapes, taken_off, tried)) = best.filter(|b| harm(&b.0) < 0.9 * harm(&told.before)) else {
        told.but = Some(match is_ruled {
            true => RULED,
            false => word!("there is no room for teeth where they would help"),
        });
        return Ok(Some(told));
    };
    if wrong(&tried) > wrong(&original) {
        told.but = Some(word!("the rules of the board for lengths don't allow it"));
        return Ok(Some(told));
    }
    *board = tried;
    told.but = (!after.is_good()).then_some(match is_ruled {
        true => RULED,
        false => word!("there was not enough room for all of it"),
    });
    Ok(Some(Mended { after, put, shapes, taken_off, ..told }))
}

/// The zigzag that suits the threads around a layer.
pub fn zigzag(glass: &Glass, layer: Layer) -> Option<Zigzag> {
    let pitch = |c: &&Cloth| c.warp.pitch.max(c.fill.pitch);
    let pitch = glass.cloths(layer).iter().map(pitch).fold(0.0, f64::max);
    let [wide, least] = WIDE.map(|w| (w * pitch * f64::from(MM)).round() as Nm);
    (pitch > 0.0).then_some(Zigzag { angle: ANGLE, wide, least })
}

/// Leads a pair in a slight zigzag, so that each of its lines crosses the threads of the glass many times. The board
/// stays as it was if that does not help.
pub fn weave(board: &mut Board, net: NetId, glass: Option<&'static Cloth>, label: &str, along: bool) -> Result<Option<Woven>, EditError> {
    let first = advisor(board, None);
    let Some(old) = Along::of(&first, board, net, None) else { return Ok(None) };
    let threads = Glass::new(&first, glass, std::slice::from_ref(&old));
    let angle = ecad_stackup::turned(board).map_or(0.0, |t| t.0);
    let before = threads.weave(&old, angle);
    let mut told = Woven { before: before.clone(), after: before, length: 0.0, wide: 0.0, longer: 0.0, but: None };
    let original = board.clone();
    let done = ecad_tune::weave(board, &old.nets, |l| zigzag(&threads, l), label, along)?;
    if done.is_empty() {
        told.but = Some(word!("there is no room beside its straight stretches"));
        return Ok(Some(told));
    }
    let now = advisor(board, Some(&first));
    let new = Along::of(&now, board, net, None);
    let after = new.as_ref().map(|new| Glass::new(&now, glass, std::slice::from_ref(new)).weave(new, angle));
    let (Some(new), Some(after)) = (new, after) else {
        *board = original;
        return Ok(None);
    };
    told.but = if after.usual > 0.9 * told.before.usual {
        Some(word!("it would not help"))
    } else if !old.is_good() || new.is_good() {
        (wrong(board) > wrong(&original)).then_some(word!("the rules of the board for lengths don't allow it"))
    } else {
        Some(word!("its lines would not be equally long any more"))
    };
    if told.but.is_some() {
        *board = original;
        return Ok(Some(told));
    }
    let length: f64 = done.iter().map(|d| d.length).sum();
    let wide = done.iter().map(|d| d.length * d.wide).sum::<f64>() / length.max(1e-9);
    let longer = (new.length[0] + new.length[1] - old.length[0] - old.length[1]) / 2.0;
    Ok(Some(Woven { after, length, wide, longer, ..told }))
}
