//! From a part to the steps on the machine: how the block lies and is held, which tools do it, and in which order.
use crate::block::{Around, Block};
use crate::clear::{Field, How, Done, Walls, clear, walls};
use crate::form::{Hole, Lies, Part, Place, Shape, after, inside, mm, oblong};
use crate::skin::{beveled, bevels, smooth};
use crate::tools::{Control, Kind, Machine, POINT, Run, Stuff, TIP, Tool, drawer, run};
use crate::way::{Go, Move, Tab, Trail, far, times};
use app_print::area::{Area, U, islands, offset, sub, total};
use app_print::Watch;
use ecad_say::{Said, say};
use rayon::prelude::*;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold { /** Between two jaws, from below. */ Vise, /** A plate, clamped or stuck down at its rim, with a board below that may be cut. */ Board }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zero { Corner, Middle }

/// A tool with values of one's own instead of the proposed ones.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pick { pub tool: Tool, pub turns: Option<f64>, pub feed: Option<f64>, pub deep: Option<f64> }
impl Pick { pub fn of(tool: Tool) -> Self { Self { tool, turns: None, feed: None, deep: None } } }

/// What somebody wants. What is `None` is chosen.
#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    pub machine: Machine, pub stuff: &'static Stuff, /** The fastest that the spindle turns. */ pub most: Option<f64>,
    pub hold: Option<Hold>, /** Turned over once and milled from the other side too. */ pub both: Option<bool>,
    /// Of the block beyond the part, mm.
    pub side: Option<f64>, pub above: Option<f64>, pub below: Option<f64>, /** How deep the jaws hold it. */ pub grip: Option<f64>,
    pub tabs: Option<bool>, pub tab: Option<[f64; 2]>,
    /// Tools with their own values, and whether there are no others.
    pub tools: Vec<Pick>, pub only: bool,
    /// Left on the walls before the last pass.
    pub more: Option<f64>, /** How high the ridges between two ways of a ball may be. */ pub ridge: f64,
    pub zero: Zero, /** The height 0 is the table and not the top of the block. */ pub table: bool,
    pub hurry: f64, /** Steps that are left out. */ pub off: Vec<String>,
}
impl Job {
    pub fn new(machine: &Machine, stuff: &'static Stuff) -> Self { Self { machine: *machine, stuff, most: None, hold: None, both: None, side: None, above: None, below: None, grip: None, tabs: None, tab: None, tools: vec![], only: false, more: None, ridge: 0.01, zero: Zero::Corner, table: false, hurry: 1.0, off: vec![] } }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step { Rough, Rest, Floors, Walls, Surface, Spot, Drill, Edges, Out }
impl Step {
    pub fn id(self) -> &'static str { match self { Self::Rough => "rough", Self::Rest => "rest", Self::Floors => "floors", Self::Walls => "walls", Self::Surface => "surface", Self::Spot => "spot", Self::Drill => "drill", Self::Edges => "edges", Self::Out => "out" } }
    pub fn name(self) -> Said { match self { Self::Rough => say!("Clear the material"), Self::Rest => say!("Clear the narrow places"), Self::Floors => say!("Finish the floors"), Self::Walls => say!("Finish the walls"), Self::Surface => say!("Finish the curved faces"), Self::Spot => say!("Mark the holes"), Self::Drill => say!("Drill", as "step"), Self::Edges => say!("Chamfer the edges"), Self::Out => say!("Cut it out") } }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Op { /** Never changes while the job stays the same: side, step, size of the tool. */ pub id: String, pub step: Step, pub tool: Tool, pub run: Run, pub moves: Vec<Move>, pub secs: f64, pub on: bool }
impl Op { pub fn cutting(&self) -> bool { self.moves.iter().any(|m| m.go != Go::Rapid) } }

/// One way the block lies on the machine.
pub struct Side {
    pub part: Part, /** From the part as drawn to here. */ pub place: Place,
    /// The block, with the corner of the part at the origin.
    pub lo: [f64; 3], pub hi: [f64; 3],
    pub zero: [f64; 3], pub ops: Vec<Op>, /** Boxes that the tool must not touch. */ pub jaws: Vec<([f64; 3], [f64; 3])>, pub tabs: Vec<Tab>,
    /// Nothing is cut below this.
    pub floor: f64, pub safe: f64,
    /// Holes that were drilled, and what is left in a corner because no tool gets there, seen from above.
    pub drilled: Vec<usize>, pub missed: Area, /** Drilled with a point where the drawing has a flat bottom. */ pub pointed: Vec<usize>,
}
pub struct Plan { pub job: Job, pub hold: Hold, pub grip: f64, pub margins: [f64; 3], pub sides: Vec<Side>, pub notes: Vec<Note> }
#[derive(Clone, Debug, PartialEq)]
pub enum Note {
    /// Nothing flat and opposite for the jaws, on this side.
    Slips(usize), /** They would be there if it were turned by a quarter. */ Turned, /** The jaws have too little to hold, mm. */ Thin(f64),
    /// Too little around the part to hold a plate, mm that are needed.
    Rim(f64),
    /// mm³ hollow between material, and where.
    Hidden(f64, [f64; 3]), /** Only reached from below, and it isn't turned over. */ Below(f64, [f64; 3]),
    /// Holes without a drill of their size, by diameter.
    NoDrill(f64, Vec<[f64; 3]>), /** Longer drills than usual. */ Long(f64, f64), /** The block below the part stays on it, mm. */ Slab(f64), /** The drill goes so far into the board below. */ Into(f64), NoTools,
}

pub const OVER: Place = [1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0];

/// How long the flat faces for the jaws are, in front and at the back, between two heights.
fn jaws_hold(p: &Part, z0: f64, z1: f64, across: usize) -> f64 {
    let long = |y: f64| { let mut l: Vec<(f64, f64)> = p.walls.iter().filter(|w| (w.a[across] - y).abs() < 0.02 && (w.b[across] - y).abs() < 0.02 && w.lo <= z0 + 0.05 && w.hi >= z1 - 0.05).map(|w| { let k = 1 - across; (w.a[k].min(w.b[k]), w.a[k].max(w.b[k])) }).collect(); l.sort_by(|a, b| a.0.total_cmp(&b.0)); let (mut s, mut e) = (0.0, f64::NEG_INFINITY); for (a, b) in l { if b > e { s += b - a.max(e); e = b; } } s };
    long(0.0).min(long(p.size[across]))
}

/// Whether a vise gets hold of it, by the faces at its front and back (`across` 1) or at its left and right (0).
pub fn holdable(p: &Part, across: usize) -> bool { let h = p.size[2]; jaws_hold(p, (h * 0.15).min(2.0), (h * 0.4).clamp(1.0, 5.0), across) > (p.size[1 - across] * 0.25).min(20.0) }

/// Everything on the machine, or `None` if it was stopped or there is nothing.
pub fn plan(shape: Shape, turn: &Place, job: &Job, watch: &Watch) -> Option<Plan> {
    let mut notes = vec![];
    let first = Part::new(shape, turn)?;
    let size = first.size;
    let m = &job.machine;
    // how it is held
    // (a small chamfer or round below doesn't matter to them)
    let pair = |p: &Part, across| jaws_hold(p, (size[2] * 0.15).min(2.0), (size[2] * 0.4).clamp(1.0, 5.0), across);
    let flip = after(turn, &OVER);
    let second = Part::new(shape, &flip)?;
    let holds = pair(&second, 1) > (size[0] * 0.25).min(20.0);
    let hold = job.hold.unwrap_or(if m.stiff < 0.3 || size[2] < 4.0 || !holds { Hold::Board } else { Hold::Vise });
    let [between, open] = first.hidden();
    let both = job.both.unwrap_or(hold == Hold::Vise || open.0 > 0.5 || !bevels(&second).is_empty());
    if between.0 > 0.5 && let Some(p) = between.1 { notes.push(Note::Hidden(between.0, p)); }
    if !both && open.0 > 0.5 && let Some(p) = open.1 { notes.push(Note::Below(open.0, p)); }

    let grip = job.grip.unwrap_or(5.0).max(1.0);
    let above = job.above.unwrap_or(if hold == Hold::Vise { 1.0 } else { 0.0 }).max(0.0);
    let below = if hold == Hold::Board { 0.0 } else { job.below.unwrap_or(grip + 2.0).max(grip + 1.5) };
    let more = job.more.unwrap_or(if m.stiff < 0.3 { 0.15 } else { 0.2 }).max(0.0);
    let depth1 = size[2] + above + if hold == Hold::Vise { 0.5 } else { 0.3 };

    // which tools
    let mut list = if job.only { job.tools.iter().map(|p| p.tool).collect() } else { drawer(m.most) };
    if !job.only { for p in &job.tools { if !list.contains(&p.tool) { list.push(p.tool); } } }
    let run_of = |t: &Tool| {
        let mut r = run(t, job.stuff, m, job.hurry, job.most);
        if let Some(p) = job.tools.iter().find(|p| p.tool.kind == t.kind && (p.tool.d - t.d).abs() < 1e-6) {
            if let Some(n) = p.turns { r.feed *= n / r.turns; r.down *= n / r.turns; r.turns = n; r.held = None; }
            if let Some(f) = p.feed { r.down *= f / r.feed; r.feed = f; }
            if let Some(d) = p.deep { r.deep = d.max(crate::tools::least_deep(t)); }
            r.power = r.deep * r.beside * r.feed * job.stuff.force / 60e6 / 0.8;
        }
        r
    };
    let mut parts = vec![first];
    let mut places = vec![*turn];
    if both { parts.push(second); places.push(flip); }
    // so far down a side is milled at most
    let sheet = hold == Hold::Board;
    let floor = |i: usize| floor_of(sheet, i, parts.len(), size, below, grip);
    let flat: Vec<Tool> = { let mut l: Vec<Tool> = list.iter().copied().filter(|t| t.kind == Kind::Flat).collect(); l.sort_by(|a, b| b.d.total_cmp(&a.d).then(a.flute.total_cmp(&b.flute))); l };
    if flat.is_empty() { notes.push(Note::NoTools); }
    let (mut chains, mut drills) = (vec![], vec![]);
    for (i, p) in parts.iter().enumerate() {
        if watch.stopped() { return None; }
        let mut f = Field { part: p, lo: [-3.0, -3.0, 0.0], hi: [size[0] + 3.0, size[1] + 3.0, size[2]], shut: vec![], jaws: None, sheet: false, cut: None, outline: p.shadow(-1.0), shadows: HashMap::new() };
        let mut levels: Vec<f64> = p.floors.iter().map(|q| q.0).filter(|z| *z < size[2] - 1e-3).collect();
        if i == 0 || sheet { levels.push(floor(i).max(-0.3)); }
        // round holes that a drill of their size makes
        let (d, no) = drill_list(p, &list, m, both && i == 1, sheet);
        for (h, _) in &d { let h = &p.holes[*h]; f.shut.push((h.mid, h.r + 0.05, h.top)); }
        if !p.slopes(&[]).is_empty() { for k in 1..5 { levels.push(size[2] * f64::from(k) / 5.0); } }
        levels.sort_by(|a, b| b.total_cmp(a));
        levels.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
        while levels.len() > 14 { let k = levels.len(); let j = (1..k - 1).min_by(|a, b| (levels[a - 1] - levels[a + 1]).total_cmp(&(levels[b - 1] - levels[b + 1]))).unwrap_or(1); levels.remove(j); }
        let l: Vec<f64> = levels.iter().flat_map(|z| flat.iter().map(move |t| z + t.flute).chain([*z])).collect();
        f.ready(&l);
        let c = chain(&f, &levels, &flat, depth1, &run_of, m, i == 1 && !sheet, more);
        chains.push(c);
        drills.push((d, no));
    }
    let rough = chains.iter().filter_map(|c| c.0.first()).copied().max_by(|a, b| a.d.total_cmp(&b.d));
    // the slot around a part in a plate
    let slot = rough.map_or(6.0, |t| t.d * 1.25 + 2.0 * more);
    let side = job.side.unwrap_or(if sheet { (slot + 12.0).ceil() } else { 3.0 }).max(0.0);
    if sheet && side < slot + 5.0 { notes.push(Note::Rim((slot + 5.0).ceil())); }
    if !sheet {
        if !holds { notes.push(Note::Slips(1)); if pair(&parts[parts.len() - 1], 0) > (size[1] * 0.25).min(20.0) { notes.push(Note::Turned); } }
        if both && size[2] < 5.0 { notes.push(Note::Thin(size[2])); }
        if !both { notes.push(Note::Slab(below)); }
    }

    let lo = [-side, -side, -below];
    let hi = [size[0] + side, size[1] + side, size[2] + above];
    let mut block = Block::new(lo, hi, chains.iter().filter_map(|c| c.0.last()).map(|t| t.d / 16.0).fold(0.3, f64::min).max(0.05), 110_000);
    let n = parts.len();
    let mut sides = vec![];
    let mut made: Vec<bool> = vec![];
    for (i, p) in parts.into_iter().enumerate() {
        let last = i + 1 == n;
        let (lo, hi) = if i == 0 { (lo, hi) } else { block = block.over(size[1], size[2]); ([lo[0], size[1] - hi[1], if sheet { -above } else { 0.0 }], [hi[0], size[1] - lo[1], size[2] + below]) };
        let bottom = floor_of(sheet, i, n, size, below, grip);
        let jaws: Vec<([f64; 3], [f64; 3])> = if sheet { vec![] } else {
            let (y0, y1, top, z0) = if i == 0 { (lo[1], hi[1], -below + grip, -below - 30.0) } else { (0.0, size[1], bottom - 1.0, -30.0) };
            vec![([lo[0] - 15.0, y0 - 25.0, z0], [hi[0] + 15.0, y0, top]), ([lo[0] - 15.0, y1, z0], [hi[0] + 15.0, y1 + 25.0, top])]
        };
        let safe = hi[2] + 5.0;
        let zero = [match job.zero { Zero::Corner => if i == 0 || sheet { lo[0] } else { 0.0 }, Zero::Middle => size[0] / 2.0 }, match job.zero { Zero::Corner => if i == 0 { lo[1] } else if sheet { hi[1] } else { 0.0 }, Zero::Middle => size[1] / 2.0 }, if job.table || i > 0 && !sheet { lo[2] } else { hi[2] }];
        let mut s = Side { place: { let mut t = places[i]; let (a, _) = crate::form::reach(shape, &t); for k in 0..3 { t[4 * k + 3] -= a[k]; } t }, lo, hi, zero, ops: vec![], jaws, tabs: vec![], floor: bottom, safe, drilled: vec![], missed: std::mem::take(&mut chains[i].1), pointed: vec![], part: p };
        if made.is_empty() { made = vec![false; s.part.walls.len()]; }
        let ok = mill(&mut s, &mut block, &mut made, &Todo { job, sheet, last, side: i, slot, more, chain: &chains[i].0, drills: &drills[i].0, balls: &list, run: &run_of, watch, share: (i as f64 / n as f64, 1.0 / n as f64) }, &mut notes);
        if !ok { return None; }
        for (d, l) in &drills[i].1 { match notes.iter_mut().find_map(|n| if let Note::NoDrill(q, p) = n && (*q - d).abs() < 0.01 { Some(p) } else { None }) { Some(p) => p.extend(l), None => notes.push(Note::NoDrill(*d, l.clone())) } }
        for o in &mut s.ops { o.secs = times(o.moves.first().map_or([0.0; 3], |m| m.to), &o.moves, m.rapid, m.accel).iter().sum(); }
        sides.push(s);
    }
    watch.at(1.0);
    Some(Plan { job: job.clone(), hold, grip, margins: [side, above, below], sides, notes })
}
fn floor_of(sheet: bool, i: usize, n: usize, size: [f64; 3], below: f64, grip: f64) -> f64 { if sheet { if i + 1 == n { -0.3 } else { 0.0 } } else if i == 0 { (grip + 1.0 - below).min(-0.5) } else { (size[2] * 0.4).clamp(2.0, 6.0).min(size[2] * 0.6) + 1.0 } }

type Drills = Vec<(usize, Tool)>;
type NoDrill = Vec<(f64, Vec<[f64; 3]>)>;
/// Which holes are drilled and with what, and those that no drill fits.
fn drill_list(p: &Part, list: &[Tool], m: &Machine, turned: bool, sheet: bool) -> (Drills, NoDrill) {
    let (mut l, mut no): (Drills, NoDrill) = (vec![], vec![]);
    let least = list.iter().filter(|t| t.kind == Kind::Flat).map(|t| t.d).fold(f64::INFINITY, f64::min);
    for (i, h) in p.holes.iter().enumerate() {
        // what goes through was done from the first side
        if turned && h.through && !sheet || h.top - h.low < 0.3 { continue; }
        let deep = h.top - h.low + POINT * 2.0 * h.r;
        // a flat bottom is milled where an end mill gets in
        let flat = !h.through && h.tip.is_none();
        let mills = |t: &Tool| t.kind == Kind::Flat && t.d <= h.r * 2.0 / 1.12 && t.flute >= h.top - h.low;
        if flat && list.iter().any(mills) { continue; }
        // large holes are better milled, too
        let best = list.iter().filter(|t| t.kind == Kind::Drill && (t.d - 2.0 * h.r).abs() < 0.03 && t.d <= m.most * 1.7).min_by(|a, b| (a.d - 2.0 * h.r).abs().total_cmp(&(b.d - 2.0 * h.r).abs()));
        if let Some(t) = best && deep <= t.flute * 2.5 { l.push((i, if deep + 1.0 > t.flute { Tool { flute: (deep + 6.0).ceil(), ..*t } } else { *t })); }
        else if h.r * 2.0 < least * 1.02 || !list.iter().any(mills) { let at = [h.mid[0], h.mid[1], h.top]; match no.iter_mut().find(|n: &&mut (f64, _)| (n.0 - h.r * 2.0).abs() < 0.01) { Some(n) => n.1.push(at), None => no.push((h.r * 2.0, vec![at])) } }
    }
    // one drill for all of its size
    for i in 0..l.len() { let d = l[i].1.d; let f = l.iter().filter(|t| (t.1.d - d).abs() < 1e-6).map(|t| t.1.flute).fold(0.0, f64::max); l[i].1.flute = f; }
    (l, no)
}

/// How much of the open ground at a height this tool gets to, and where it is too wide for a narrow place.
fn reach(f: &Field, z: f64, t: &Tool, (holder, more): (f64, f64)) -> (f64, Area) {
    let r = t.d / 2.0;
    let open = sub(&vec![oblong([f.lo[0], f.lo[1]], [f.hi[0], f.hi[1]])], &f.keep(z, r));
    let been = offset(&f.free(z, t, holder, more, None), (r + more + 0.01) * U, 20.0);
    let got = total(&app_print::area::and(&open, &been)) / U / U;
    let left = sub(&open, &been);
    let mut miss = vec![];
    for i in islands(&left) {
        let a = total(&i);
        if a < 0.02 * U * U || offset(&i, -0.04 * U, 20.0).is_empty() { continue; }
        // what stays in a corner is about as long as wide; a slot is long, or lies by itself
        let touches = !app_print::area::and(&offset(&i, 0.03 * U, 20.0), &been).is_empty();
        // (and never larger than the tool, or it is ground that it doesn't get down to)
        if touches && a < 3.2 * r * r * U * U && t.d <= ((f.part.size[2] - z) / 4.0).max(3.0) + 0.01 && !offset(&i, -(a / 3.0 / std::f64::consts::PI).sqrt(), 20.0).is_empty() { continue; }
        miss.extend(i);
    }
    (got, miss)
}
/// The end mills for one side, the largest first, and what none of them gets to.
fn chain(f: &Field, levels: &[f64], flat: &[Tool], deep: f64, run: &dyn Fn(&Tool) -> Run, m: &Machine, turned: bool, more: f64) -> (Vec<Tool>, Area) {
    if flat.is_empty() || levels.is_empty() && !turned { return (flat.iter().copied().find(|t| t.flute >= 1.0).into_iter().collect(), vec![]); }
    let top = f.part.size[2];
    let got: Vec<(Tool, Vec<f64>, Area)> = flat.par_iter().map(|t| { let mut l = vec![]; let mut miss = vec![]; for z in levels { let (a, b) = reach(f, *z, t, (m.holder[0] / 2.0, more)); l.push(a); miss.extend(b); } (*t, l, miss) }).collect();
    let missed: Vec<f64> = got.iter().map(|g| g.2.iter().map(|r| app_print::area::size(r)).sum::<f64>() / U / U).collect();
    let least = missed.iter().copied().fold(f64::INFINITY, f64::min);
    let fine = missed.iter().position(|v| *v <= least * 1.02 + 1e-6).unwrap_or(0);
    // time to take the volume away
    let vol = |g: &Vec<f64>| { let mut s = 0.0; for i in 0..levels.len() { s += g[i] * (if i == 0 { top } else { levels[i - 1] } - levels[i]).max(0.0); } s + if turned { (f.hi[0] - f.lo[0]) * (f.hi[1] - f.lo[1]) * 4.0 } else { 0.0 } };
    let rate = |t: &Tool| { let r = run(t); let over = (t.flute / deep.min(top)).min(1.0); r.deep * r.beside * r.feed / 60.0 / 1.3 * over };
    let v: Vec<f64> = got.iter().map(|g| vol(&g.1)).collect();
    let all = v.iter().copied().fold(0.0, f64::max);
    let mut best = (f64::INFINITY, vec![fine]);
    for a in 0..=fine {
        let mut test = |l: Vec<usize>| {
            let mut t = v[l[0]] / rate(&got[l[0]].0);
            for w in l.windows(2) { t += (v[w[1]] - v[w[0]]).max(0.0) / rate(&got[w[1]].0) * 3.0; }
            t += (all - v[l[l.len() - 1]]).max(0.0) / rate(&got[fine].0);
            t += m.change * (l.len() - 1) as f64;
            if t < best.0 { best = (t, l); }
        };
        if a == fine { test(vec![a]); continue; }
        test(vec![a, fine]);
        for b in a + 1..fine { if got[b].0.d < got[a].0.d && got[b].0.d > got[fine].0.d { test(vec![a, b, fine]); } }
    }
    let l: Vec<Tool> = best.1.iter().map(|i| got[*i].0).collect();
    (l, app_print::area::clean(&got[fine].2))
}

struct Todo<'a> { job: &'a Job, sheet: bool, last: bool, side: usize, slot: f64, more: f64, chain: &'a [Tool], drills: &'a [(usize, Tool)], balls: &'a [Tool], run: &'a (dyn Fn(&Tool) -> Run + Sync), watch: &'a Watch, share: (f64, f64) }

/// Heights from `top` down to each of `must`, in between not more than `deep` apart.
fn down(top: f64, must: &[f64], deep: f64) -> Vec<f64> {
    let mut m: Vec<f64> = must.iter().copied().filter(|z| *z < top - 1e-4).collect();
    m.sort_by(|a, b| b.total_cmp(a));
    m.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
    let mut at = top;
    let mut l = vec![];
    for z in m { let n = ((at - z) / deep - 1e-6).ceil().max(1.0); for k in 1..=n as usize { l.push(if k == n as usize { z } else { at - (at - z) * k as f64 / n }); } at = z; }
    l
}

fn mill(s: &mut Side, block: &mut Block, made: &mut [bool], d: &Todo, notes: &mut Vec<Note>) -> bool {
    let m = &d.job.machine;
    let size = s.part.size;
    let holder = m.holder[0] / 2.0;
    let part = &s.part;
    let outline = part.shadow(-1.0);
    let jaws = s.jaws.first().map(|j| (j.1[2], s.jaws.iter().map(|j| oblong([j.0[0] - 1.0, j.0[1] - 1.0], [j.1[0] + 1.0, j.1[1] + 1.0])).collect::<Area>()));
    let shut = d.drills.iter().map(|(i, _)| { let h = &part.holes[*i]; (h.mid, h.r + 0.05, h.top) }).collect();
    let mut f = Field { part, lo: s.lo, hi: s.hi, shut, jaws, sheet: d.sheet, cut: None, outline: outline.clone(), shadows: HashMap::new() };
    let bev = bevels(part);
    let point = d.balls.iter().filter(|t| t.kind == Kind::Point).copied().min_by(|a, b| a.d.total_cmp(&b.d)).filter(|_| !bev.is_empty());
    let edged: Vec<bool> = { let mut v = vec![false; part.tri.len()]; if point.is_some() { for b in &bev { for t in &b.tri { v[*t as usize] = true; } } } v };
    // the points of drilled holes are no faces of their own
    let mut skip = edged.clone();
    for (i, h) in part.holes.iter().enumerate() { if h.tip.is_some() && d.drills.iter().any(|q| q.0 == i) { for t in 0..part.tri.len() { if part.lies[t] == Lies::Slope && part.t(t).iter().all(|p| p[2] < h.low + 0.01 && far([p[0], p[1]], h.mid) < h.r + 0.02) { skip[t] = true; } } } }
    let leans = (0..part.tri.len()).any(|t| part.lies[t] == Lies::Slope && !skip[t]);
    let curved = (0..part.tri.len()).any(|t| part.lies[t] == Lies::Slope && !edged[t] && !skip[t]);
    let mut ops: Vec<Op> = vec![];
    let quick = m.feed;
    let least = s.jaws.first().map_or(-1e9, |j| j.1[2]);
    let safe = s.safe;
    let job = d.job;
    let side = d.side;
    let mut at = 0.0;
    let mut go = |step: Step, tool: Tool, run: Run, tabs: &[Tab], block: &mut Block, work: &mut dyn FnMut(&mut Trail)| {
        at = (at + 0.12f64).min(0.95);
        d.watch.at(d.share.0 + d.share.1 * at);
        let mut id = format!("{}-{}-{}", side + 1, step.id(), crate::tools::num(tool.d, 2));
        // a long one and a short one of the same width
        if ops.iter().any(|o: &Op| o.id == id && o.tool != tool) { id.push_str("-long"); }
        // a step that is left out isn't thought of by the others
        let on = !job.off.contains(&id);
        let mut spare = (!on).then(|| block.clone());
        let b = spare.as_mut().unwrap_or(block);
        let mut t = Trail::new(b, tool.cutter(), safe, run.down, tabs);
        (t.least, t.quick) = (least, quick);
        work(&mut t);
        let moves = t.done();
        if moves.iter().any(|m| m.go != Go::Rapid) { match ops.iter_mut().find(|o| o.id == id) { Some(o) => o.moves.extend(moves), None => ops.push(Op { id, step, tool, run, moves, secs: 0.0, on }) } }
    };

    let first_only = d.sheet;
    // heights of the floors, and as deep as this side goes
    let lowest = if d.sheet { let z = (0..part.tri.len()).filter(|t| matches!(part.lies[*t], Lies::Flat | Lies::Slope) && !skip[*t]).map(|t| part.t(t).iter().map(|p| p[2]).fold(f64::INFINITY, f64::min)).fold(size[2], f64::min); z.max(0.0) } else { s.floor };
    let left = d.chain.iter().map(|t| (d.run)(t).deep).fold((d.more * 0.75).min(0.15), f64::min);
    let floors: Vec<f64> = part.floors.iter().map(|q| q.0).filter(|z| *z > lowest - 1e-6 && *z < s.hi[2] - 1e-3).collect();
    let mut must: Vec<f64> = floors.iter().map(|z| z + left).collect();
    if !d.sheet || curved { must.push(lowest); }
    let of = |i: &usize| !made[*i] && !d.drills.iter().any(|q| part.walls[*i].hole == Some(q.0));
    let todo: Vec<bool> = (0..part.walls.len()).map(|i| of(&i)).collect();
    let near = Walls::new(part, |i| !todo[i]);
    // where walls end: at a floor, or anywhere on something that leans
    let mut ends: Vec<f64> = floors.clone();
    if !first_only { ends.push(s.floor); }
    let odd: Vec<usize> = (0..part.walls.len()).filter(|i| todo[*i] && part.walls[*i].lo > s.floor.max(0.0) + 1e-3 && !ends.iter().any(|z| (part.walls[*i].lo - z).abs() < 2e-3)).collect();

    let been = std::cell::RefCell::new(Done::default());
    let finish = |t: &mut Trail, f: &Field, how: &How, list: &[f64], only: &(dyn Fn(usize) -> bool + Sync)| {
        // in few deep passes, as there is little to take
        // (but never more at once than the slots before took)
        let deep = (how.tool.d * if m.stiff < 0.3 { 1.0 } else { 1.5 }).min(how.tool.flute).min(how.run.deep * how.tool.d * 1.2 / (how.more + 2.5 * t.block.c)).max(how.run.deep);
        let top = part.walls.iter().enumerate().filter(|(i, _)| todo[*i] && only(*i)).map(|(_, w)| w.hi).fold(f64::NEG_INFINITY, f64::max);
        if top == f64::NEG_INFINITY { return; }
        let mut last = top;
        for z in down(top, list, deep) {
            if d.watch.stopped() { return; }
            walls(f, t, &near, z, last, how, &mut been.borrow_mut(), only);
            last = z;
        }
    };
    for (i, tool) in d.chain.iter().enumerate() {
        if d.watch.stopped() { return false; }
        let run = (d.run)(tool);
        let how = How { tool: *tool, run, holder, more: d.more };
        let mut l = down(s.hi[2], &must, run.deep);
        if leans { for w in { let mut v = l.clone(); v.insert(0, s.hi[2]); v }.windows(2) { let n = ((w[0] - w[1]) / (tool.d * 0.15).clamp(0.3, 1.0)).ceil() as usize; for k in 1..n { l.push(w[0] - (w[0] - w[1]) * k as f64 / n as f64); } } }
        let mut all: Vec<f64> = l.iter().chain(&floors).copied().collect();
        all.extend(l.iter().chain(&floors).map(|z| z + tool.flute));
        f.ready(&all);
        go(if i == 0 { Step::Rough } else { Step::Rest }, *tool, run, &[], block, &mut |t| for z in &l { if d.watch.stopped() { return; } clear(&f, t, *z, &how); });
        go(Step::Floors, *tool, run, &[], block, &mut |t| for z in &floors { if d.watch.stopped() { return; } clear(&f, t, *z, &how); });
        // walls that go down to the ground of a plate wait until it is cut out
        go(Step::Walls, *tool, run, &[], block, &mut |t| {
            finish(t, &f, &how, &ends, &|i| !(d.sheet && part.walls[i].lo < 1e-3) && !odd.contains(&i));
            if !odd.is_empty() {
                let (lo, hi) = odd.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |s, i| (s.0.min(part.walls[*i].lo), s.1.max(part.walls[*i].hi)));
                let n = ((hi - lo) / 0.5).ceil().clamp(1.0, 200.0) as usize;
                let mut last = hi;
                let set: std::collections::HashSet<usize> = odd.iter().copied().collect();
                for k in 1..=n { if d.watch.stopped() { return; } let z = hi - (hi - lo) * k as f64 / n as f64; walls(&f, t, &near, z, last, &how, &mut been.borrow_mut(), &|i| set.contains(&i) && part.walls[i].lo <= z + 0.01); last = z; }
            }
        });
    }
    // where a tool that reaches so far would touch something with its holder
    let barred = |t: &Trail, flute: f64| { let a = Around::new(t.block, holder.max(t.cutter.r) + 0.3); let j = f.jaws.clone(); move |x: f64, y: f64, z: f64| a.at(x, y) > z + flute || j.as_ref().is_some_and(|(top, a)| z < top + 1.0 && inside(a, x, y)) };
    if curved {
        // the largest first, and for what it doesn't get to a smaller or longer one, if that is worth changing the tool
        let mut skip = skip.clone();
        let mut had_been: Vec<Tool> = vec![];
        for turn in 0..3 {
            if d.watch.stopped() { return false; }
            let bar = |t: &Tool| { let a = Around::new(block, holder.max(t.d / 2.0) + 0.3); let (j, flute) = (f.jaws.clone(), t.flute); move |x: f64, y: f64, z: f64| a.at(x, y) > z + flute || j.as_ref().is_some_and(|(top, a)| z < top + 1.0 && inside(a, x, y)) };
            let Some((b, all)) = ball(part, &skip, &d.balls.iter().filter(|t| !had_been.contains(t)).copied().collect::<Vec<_>>(), job.ridge, turn > 0, &|t| (d.run)(t).feed, m.change, &bar) else { break };
            let mut run = (d.run)(&b);
            // it only takes the steps away
            run.feed = (run.feed * 1.2).min(m.feed);
            had_been.push(b);
            let had = skip.clone();
            if !all { let bar = bar(&b); let done: Vec<bool> = (0..part.tri.len()).into_par_iter().map(|i| part.lies[i] != Lies::Slope || skip[i] || { let q = part.t(i); let mid = [0, 1, 2].map(|k| (q[0][k] + q[1][k] + q[2][k]) / 3.0); q.iter().chain([&mid]).all(|p| gets(part, &b, i, [0, 1, 2].map(|k| p[k] * 0.98 + mid[k] * 0.02), &bar)) }).collect(); skip = done; }
            go(Step::Surface, b, run, &[], block, &mut |t| smooth(part, t, &b, &run, &had, job.ridge, s.floor.max(0.0) - if d.sheet { 0.0 } else { 0.5 }, &barred(t, b.flute), d.watch));
            if all { break; }
        }
    }
    if d.watch.stopped() { return false; }
    // holes: first a mark, so that the drill doesn't wander
    let mut drills: Vec<(usize, Tool)> = d.drills.to_vec();
    drills.sort_by(|a, b| b.1.d.total_cmp(&a.1.d));
    if job.stuff.metal && !drills.is_empty() && let Some(p) = d.balls.iter().filter(|t| t.kind == Kind::Point).min_by(|a, b| a.d.total_cmp(&b.d)) {
        let run = (d.run)(p);
        go(Step::Spot, *p, run, &[], block, &mut |t| {
            let mut l: Vec<&Hole> = drills.iter().map(|q| &part.holes[q.0]).collect();
            order(&mut l, |h| h.mid);
            for h in l { let top = t.block.highest(h.mid[0], h.mid[1], h.r).max(h.top); let z = top - ((h.r * 0.9).min(1.5).min(p.d / 2.0 - 0.2) - TIP).max(0.1); /* a wall close beside the hole keeps it higher */ let z = z.max(part.drop(&t.cutter, h.mid[0], h.mid[1]).0); if z > top - 0.05 { continue; } if t.block.highest(h.mid[0], h.mid[1], holder + 0.3) > z + p.flute + 1.0 { continue; } t.over(h.mid, z); t.to([h.mid[0], h.mid[1], z], run.down); t.lift(); }
        });
    }
    let mut sizes: Vec<Tool> = drills.iter().map(|q| q.1).collect();
    sizes.dedup();
    let mut into = 0.0f64;
    let ends_at = |h: &Hole, tool: &Tool| { let tip = POINT * tool.d; let z = if h.through { h.low - tip - if h.low < 1e-3 { 0.5 } else { 0.2 } } else if h.tip.is_some() { h.low - tip } else { h.low }; if d.sheet { z } else { z.max(s.lo[2] + 1.0) } };
    for was in sizes {
        let mut tool = was;
        let run = (d.run)(&tool);
        // the holder needs room beside everything that is higher
        let need = drills.iter().filter(|q| q.1 == was).map(|q| { let h = &part.holes[q.0]; block.highest(h.mid[0], h.mid[1], holder + 0.3) - ends_at(h, &tool) }).fold(0.0, f64::max);
        if need > tool.flute && !job.only { tool.flute = (need + 1.0).ceil(); }
        if tool.flute > Tool::new(Kind::Drill, tool.d).flute + 0.1 { let n = Note::Long(tool.d, tool.flute); if !notes.contains(&n) { notes.push(n); } }
        let mut l: Vec<usize> = drills.iter().filter(|q| q.1 == was).map(|q| q.0).collect();
        order(&mut l, |i| part.holes[*i].mid);
        go(Step::Drill, tool, run, &[], block, &mut |t| for i in &l {
            let h = &part.holes[*i];
            let z = ends_at(h, &tool);
            if t.block.highest(h.mid[0], h.mid[1], holder + 0.3) > z + tool.flute { continue; }
            if d.sheet && z < 0.0 { into = into.max(-z); }
            t.over(h.mid, z);
            let top = t.block.highest(h.mid[0], h.mid[1], h.r).max(h.top.min(s.hi[2]));
            let peck = if top - z > tool.d * 3.0 && job.stuff.metal || top - z > tool.d * 5.0 { tool.d * if job.stuff.drill.1 > 0.0175 { 1.5 } else { 1.0 } } else { f64::INFINITY };
            let mut a = top;
            loop {
                let b = (a - peck).max(z);
                t.to([h.mid[0], h.mid[1], b], run.down);
                if b <= z + 1e-9 { break; }
                // out, so that the chips come out too, and back to just above
                t.plumb(top + 1.0);
                t.plumb(b + 0.5);
                a = b;
            }
            t.lift();
        });
    }
    if into > 0.5 { match notes.iter_mut().find_map(|n| if let Note::Into(v) = n { Some(v) } else { None }) { Some(v) => *v = v.max(into), None => notes.push(Note::Into(into)) } }
    s.drilled = drills.iter().map(|q| q.0).collect();
    s.pointed = s.drilled.iter().copied().filter(|i| !part.holes[*i].through && part.holes[*i].tip.is_none()).collect();
    if let Some(p) = point {
        let run = (d.run)(&p);
        go(Step::Edges, p, run, &[], block, &mut |t| beveled(part, t, &p, &run, &bev, s.floor, &barred(t, p.flute), d.watch));
    }
    // out of the plate, at the very end
    if d.sheet && d.last && !d.chain.is_empty() {
        f.cut = Some(d.slot);
        f.shadows.clear();
        let deepest = s.floor;
        let frame = f.keep(deepest, 0.1);
        let held = job.tabs.unwrap_or(true);
        s.tabs = if held { tabs(&outline, &frame, d.slot, size[2], job) } else { vec![] };
        let tabs = s.tabs.clone();
        // the largest that gets around it, else also the small ones
        let mut l: Vec<Tool> = vec![];
        for t in d.chain { l.push(*t); f.ready(&[deepest, deepest + t.flute]); if reach(&f, deepest, t, (holder, d.more)).1.is_empty() { break; } }
        if l.len() > 1 && reach(&f, deepest, &l[l.len() - 1], (holder, d.more)).1.is_empty() && l[l.len() - 1].d > l[0].d * 0.45 { l = vec![l[l.len() - 1]]; }
        for tool in l {
            let run = (d.run)(&tool);
            let how = How { tool, run, holder, more: d.more };
            let lv = down(s.hi[2], &[deepest], run.deep);
            f.ready(&lv.iter().flat_map(|z| [*z, *z + tool.flute]).collect::<Vec<_>>());
            go(Step::Out, tool, run, &tabs, block, &mut |t| {
                for z in &lv { if d.watch.stopped() { return; } clear(&f, t, *z, &how); }
                finish(t, &f, &how, &[deepest], &|_| true);
            });
        }
    }
    if d.watch.stopped() { return false; }
    // which walls need nothing from the other side
    for (i, w) in part.walls.iter().enumerate() {
        if made[i] { continue; }
        let v = [w.b[0] - w.a[0], w.b[1] - w.a[1]];
        let l = v[0].hypot(v[1]).max(1e-9);
        let m = [(w.a[0] + w.b[0]) / 2.0 + v[1] / l * 0.02, (w.a[1] + w.b[1]) / 2.0 - v[0] / l * 0.02];
        // the material is at its left, the tool at its right
        made[i] = w.hole.is_some_and(|h| s.drilled.contains(&h)) || w.lo >= s.floor.max(0.0) - 1e-3 && !(d.sheet && !d.last && w.lo < 1e-3) && d.chain.iter().any(|t| { let r = t.d / 2.0; part.drop(&t.cutter(), m[0] + v[1] / l * r, m[1] - v[0] / l * r).0 <= w.lo + 0.02 && w.hi - w.lo <= t.flute + 0.1 });
    }
    s.ops = ops;
    true
}

/// Whether a ball touches this place of a leaning triangle, and nothing else is in its way.
fn gets(p: &Part, t: &Tool, i: usize, q: [f64; 3], bar: &dyn Fn(f64, f64, f64) -> bool) -> bool {
    let (n, r) = (p.n[i], t.d / 2.0);
    let (x, y, z) = (q[0] + n[0] * r, q[1] + n[1] * r, q[2] + n[2] * r - r);
    // measured across the face, not upwards: where it is steep that is a great deal more
    p.drop(&t.cutter(), x, y).0 <= z + 0.015 / n[2].max(0.05) && !bar(x, y, z)
}
/// The ball to begin with, so that all that leans is done soonest: one for everything, or a quick one first and another for the rest.
/// Also whether nothing is left for another.
#[allow(clippy::too_many_arguments)]
fn ball<B: Fn(f64, f64, f64) -> bool + Sync>(p: &Part, skip: &[bool], list: &[Tool], ridge: f64, more: bool, feed: &dyn Fn(&Tool) -> f64, change: f64, bar: &dyn Fn(&Tool) -> B) -> Option<(Tool, bool)> {
    let mut l: Vec<Tool> = list.iter().copied().filter(|t| t.kind == Kind::Ball).collect();
    l.sort_by(|a, b| b.d.total_cmp(&a.d).then(a.flute.total_cmp(&b.flute)));
    // places on the leaning faces, by their size
    let all: f64 = (0..p.tri.len()).filter(|i| p.lies[*i] == Lies::Slope && !skip[*i]).map(|i| size_of(p, i)).sum();
    if all < 0.01 { return None; }
    let step = (all / 1500.0).max(1e-6);
    let mut at = vec![];
    let mut sum = 0.0;
    for i in 0..p.tri.len() { if p.lies[i] == Lies::Slope && !skip[i] { sum += size_of(p, i); while sum > step { sum -= step; let t = p.t(i); let k = at.len() as f64; let (a, b) = ((k * 0.754_877).fract(), (k * 0.569_84).fract()); let (a, b) = if a + b > 1.0 { (1.0 - a, 1.0 - b) } else { (a, b) }; at.push((i, [0, 1, 2].map(|k| t[0][k] * (1.0 - a - b) + t[1][k] * a + t[2][k] * b))); } } }
    if at.is_empty() { return None; }
    let l: Vec<(Tool, Vec<bool>)> = l.into_iter().map(|t| { let b = bar(&t); (t, at.par_iter().map(|(i, q)| gets(p, &t, *i, *q, &b)).collect()) }).collect();
    let n = at.len() as f64;
    let any = (0..at.len()).filter(|i| l.iter().any(|q| q.1[*i])).count() as f64;
    // what no ball gets to is no reason to change to another
    if any < 1.0 || more && any < n * 0.1 && any * step < 5.0 { return None; }
    let pace = |t: &Tool| step / (2.0 * (t.d * ridge).max(1e-6).sqrt()) / feed(t).max(1.0) * 60.0;
    let count = |q: &[bool]| q.iter().filter(|v| **v).count() as f64;
    let enough = any - (any * 0.01).max(1.0);
    let mut best: Option<(f64, Tool, bool)> = None;
    let mut put = |secs: f64, t: Tool, all: bool| if best.as_ref().is_none_or(|b| secs < b.0 * 0.98) { best = Some((secs, t, all)); };
    for (t, q) in &l { let k = count(q); if k >= enough { put(k * pace(t), *t, true); } }
    for (t, q) in &l {
        let k = count(q);
        if k < any * 0.2 || k >= enough { continue; }
        // the quickest that does all the rest, or nearly
        let rest = l.iter().filter(|(_, v)| q.iter().zip(v).filter(|(a, b)| **a || **b).count() as f64 >= enough).map(|(u, _)| (any - k) * pace(u) * 1.5).fold(f64::INFINITY, f64::min);
        if rest.is_finite() { put(k * pace(t) + rest + change, *t, false); }
    }
    // no two of them do it: the one that does most
    best.map(|b| (b.1, b.2)).or_else(|| l.iter().max_by(|a, b| count(&a.1).total_cmp(&count(&b.1))).map(|q| (q.0, false)))
}
fn size_of(p: &Part, i: usize) -> f64 { let t = p.t(i); crate::cutter::len(crate::cutter::cross(crate::cutter::sub(t[1], t[0]), crate::cutter::sub(t[2], t[0]))) / 2.0 }

/// A short way through all of them: always the nearest next.
pub fn order<T>(l: &mut [T], at: impl Fn(&T) -> [f64; 2]) { for i in 1..l.len() { let a = at(&l[i - 1]); let j = (i..l.len()).min_by(|x, y| far(at(&l[*x]), a).total_cmp(&far(at(&l[*y]), a))).unwrap_or(i); l.swap(i, j); } }

/// Small bridges that hold the part in its plate: on straight stretches, evenly around.
fn tabs(outline: &Area, frame: &Area, slot: f64, high: f64, job: &Job) -> Vec<Tab> {
    let [wide, thick] = job.tab.unwrap_or([if job.stuff.metal { 4.0 } else { 6.0 }, (high * 0.3).clamp(0.6, if job.stuff.metal { 1.2 } else { 2.5 }).min(high * 0.6)]);
    let mut l = vec![];
    for r in outline {
        let q: Vec<[f64; 2]> = r.iter().map(|p| mm(*p)).collect();
        let n = q.len();
        let around: f64 = (0..n).map(|i| far(q[i], q[(i + 1) % n])).sum();
        // nothing stands on the other side of a slot that was cleared
        let at = |s: f64| { let mut s = s.rem_euclid(around); for i in 0..n { let d = far(q[i], q[(i + 1) % n]); if s <= d || i + 1 == n { let v = [(q[(i + 1) % n][0] - q[i][0]) / d.max(1e-9), (q[(i + 1) % n][1] - q[i][1]) / d.max(1e-9)]; return ([q[i][0] + v[0] * s, q[i][1] + v[1] * s], v); } s -= d; } (q[0], [1.0, 0.0]) };
        // out of the part, which is at the left
        let place = |s: f64| { let (p, v) = at(s); ([p[0] + v[1] * slot / 2.0, p[1] - v[0] * slot / 2.0], v, inside(frame, p[0] + v[1] * (slot + 0.3), p[1] - v[0] * (slot + 0.3))) };
        let count = if app_print::area::size(r) > 0.0 { (around / 90.0 + 2.0).floor().clamp(2.0, 8.0) } else { (around / 90.0 + 1.0).floor().clamp(2.0, 6.0) }.min((around / (wide * 3.0 + slot)).floor()).max(1.0) as usize;
        for k in 0..count {
            let mid = around * (k as f64 + 0.5) / count as f64;
            // the straightest place around there
            let turn = |s: f64| { let v = place(s).1; let w = wide / 2.0 + slot / 2.0; [-w, -w / 2.0, w / 2.0, w].iter().map(|e| { let u = at(s + e).1; 1.0 - (u[0] * v[0] + u[1] * v[1]) }).sum::<f64>() };
            let best = (-10..=10).map(|i| mid + around / count as f64 * 0.4 * f64::from(i) / 10.0).filter(|s| place(*s).2).min_by(|a, b| (turn(*a) + (a - mid).abs() / around * 0.05).total_cmp(&(turn(*b) + (b - mid).abs() / around * 0.05)));
            if let Some(s) = best { let (mid, way, _) = place(s); l.push(Tab { mid, way, half: wide / 2.0, side: slot / 2.0 + 0.5, top: thick }); }
        }
    }
    l
}
impl Plan {
    pub fn control(&self) -> Control { self.job.machine.control }
    /// Seconds with everything, changes of tools too.
    pub fn secs(&self) -> f64 { self.sides.iter().map(|s| { let l: Vec<&Op> = s.ops.iter().filter(|o| o.on).collect(); l.iter().map(|o| o.secs).sum::<f64>() + self.job.machine.change * l.windows(2).filter(|w| w[0].tool != w[1].tool).count() as f64 }).sum() }
}
