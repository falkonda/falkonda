//! Setting numbers: at once, as far as they go, and over time.

use ecad_say::{Said, say};
use crate::assembly::Assembly;
use crate::drag::Drag;
use crate::lead::Lead;
use crate::mech::{Mech, NONE};
use crate::model::{COMP_GONE, CompId, FAR, JOINT_GONE, NO_NUMBER, NO_VALUE, TOO_FAR, Unit, Val};
use crate::pose::{DEG, Place, mul, conj, rotation, unit};
use crate::solve::{Solved, Stand};
use crate::words::{Refusal, and, say, with_unit};
use kern_math::Vec3;

/// How far a number of a joint can go on the way the joints allow, from where it stands.
#[derive(Clone, Debug, PartialEq)]
pub struct Range {
    /// The lowest and the highest value. `None` if it goes on and on, like a wheel.
    pub lo: Option<f64>,
    pub hi: Option<f64>,
    /// The limits that stop it down there and up there. If there are none, the parts themselves let it go no further.
    pub lo_stops: Vec<Val>,
    pub hi_stops: Vec<Val>,
}

/// A part of a [`Track`]: numbers go to new values together, all others stay free.
#[derive(Clone, Debug, PartialEq)]
pub struct Leg {
    pub to: Vec<(Val, f64)>,
    pub seconds: f64,
    /// At one speed all the way. Otherwise it starts and stops softly.
    pub even: bool,
}
impl Leg {
    /// One number goes to a value in one second.
    pub fn new(v: impl Into<Val>, to: f64) -> Self { Self { to: vec![(v.into(), to)], seconds: 1.0, even: false } }
    /// At the same time another one.
    pub fn and(mut self, v: impl Into<Val>, to: f64) -> Self { self.to.push((v.into(), to)); self }
    pub fn seconds(mut self, s: f64) -> Self { self.seconds = s; self }
    pub fn even(mut self) -> Self { self.even = true; self }
}

/// A motion worked out: everything that moves, at many moments.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    /// The components that move, and the numbers that change.
    pub comps: Vec<CompId>,
    pub vals: Vec<Val>,
    pub shots: Vec<Shot>,
}
/// One moment of a [`Track`].
#[derive(Clone, Debug, PartialEq)]
pub struct Shot {
    /// Seconds from the beginning.
    pub at: f64,
    /// Where each of [`Track::comps`] is in its holder.
    pub places: Vec<Place>,
    /// Where each of [`Track::vals`] stands.
    pub values: Vec<f64>,
}

/// How many full turns a number in a loop goes in one call at most.
const TURNS: f64 = 200.0;

impl Track {
    pub fn seconds(&self) -> f64 { self.shots.last().map_or(0.0, |s| s.at) }
    /// Puts an assembly at a moment of the motion. In between two shots it goes straight from one to the other.
    pub fn show(&self, asm: &mut Assembly, at: f64) {
        let i = self.shots.partition_point(|s| s.at <= at).clamp(1, self.shots.len().max(1));
        let (Some(a), Some(b)) = (self.shots.get(i - 1), self.shots.get(i).or(self.shots.last())) else { return };
        let t = if b.at > a.at { ((at - a.at) / (b.at - a.at)).clamp(0.0, 1.0) } else { 0.0 };
        for ((c, p), q) in self.comps.iter().zip(&a.places).zip(&b.places) {
            let Some(i) = asm.comp_index(*c) else { continue };
            asm.comps[i].place = if t == 0.0 { *p } else if t == 1.0 { *q } else { between(p, q, t) };
        }
        for ((v, p), q) in self.vals.iter().zip(&a.values).zip(&b.values) {
            if let Some(x) = asm.joint_index(v.joint).and_then(|i| asm.joints[i].values.get_mut(v.k as usize)) { x.now = if t == 1.0 { *q } else { p + (q - p) * t }; }
        }
        asm.touch();
    }
}
/// The place that is a part of the way from `p` to `q`.
fn between(p: &Place, q: &Place, t: f64) -> Place {
    let r = rotation(mul(q.turn, conj(p.turn))) * t;
    let turn = Place::turned(Vec3::ZERO, r, r.norm() * DEG).map_or(p.turn, |d| unit(mul(d.turn, p.turn)));
    Place { turn, at: p.at.lerp(q.at, t) }
}

impl Assembly {
    fn check_value(&self, v: Val, to: f64) -> Result<Unit, Refusal> {
        let j = self.joint(v.joint).ok_or_else(|| say(JOINT_GONE))?;
        let u = j.kind.values().get(v.k as usize).ok_or_else(|| say(NO_VALUE))?.0;
        if !to.is_finite() { return Err(say(NO_NUMBER)); }
        if to.abs() > 1e3 * FAR { return Err(say(TOO_FAR)); }
        Ok(u)
    }

    /// Takes a number to a value on the way the joints allow and holds it there from now on. [`Assembly::set_drive`] with `None` lets it go.
    pub fn drive(&mut self, v: impl Into<Val>, to: f64) -> Result<Solved, Refusal> {
        let v = v.into();
        let s = self.go(v, to)?;
        self.set_drive(v, Some(to))?;
        Ok(s)
    }
    /// Takes a number to a value on the way the joints allow, and leaves it as free as it was.
    ///
    /// It never jumps: what cannot be reached from here without taking the parts apart is refused, and [`Refusal::reach`] tells how far
    /// it would get.
    pub fn go(&mut self, v: impl Into<Val>, to: f64) -> Result<Solved, Refusal> {
        let v = v.into();
        let u = self.check_value(v, to)?;
        if let Some(why) = self.asleep(v.joint) { return Err(why); }
        let x = self.value(v).copied().unwrap_or_default();
        if let Some((end, below)) = x.lo.filter(|lo| to < *lo).map(|e| (e, true)).or(x.hi.filter(|hi| to > *hi).map(|e| (e, false))) {
            return Err(Refusal { joints: vec![v.joint], reach: Some(end), ..{
                let (to, end) = (with_unit(to, u), with_unit(end, u));
                say(if below { say!("{to} is below its lower limit of {end}.") } else { say!("{to} is above its upper limit of {end}.") })
            } });
        }
        let mut a = self.clone();
        let (mut d, mut moved) = (Drag::value(v), 0.0f64);
        let from = x.now;
        // a long way is cut, so no step ever has to follow more than one turn. Outside of loops nothing has to follow
        let turns = match u { Unit::Degrees if self.in_loop(v) => ((to - from).abs() / 360.0).ceil(), _ => 1.0 };
        if turns > TURNS { return Err(Refusal { joints: vec![v.joint], ..say(say!("{} would have to turn {} times, which is too much at once.", self.joint_name(v.joint).large(), turns)) }); }
        let parts = turns.max(1.0) as usize;
        for i in 1..=parts {
            let mid = if i == parts { to } else { from + (to - from) * i as f64 / parts as f64 };
            let mut s = d.step(&mut a, mid);
            // one more step wherever the last one ran out of time
            for _ in 0..40 { if s.rest && s.off < 1e-9 * (1.0 + mid.abs()) || !s.ok || s.moved < 1e-9 { break; } s = d.step(&mut a, mid); }
            moved = moved.max(s.moved);
            if !s.ok { return Err(a.why_not()); }
            if s.off > 1e-9 * (1.0 + mid.abs()) {
                let now = a.value(v).map_or(from, |v| v.now);
                let why = if a.edge_is_held(v) { say!("{} cannot move: other numbers that are held decide where it stands.", self.joint_name(v.joint).large()) } else { say!("{} only gets to {}: {}.", self.joint_name(v.joint).large(), with_unit(now, u), a.tell_stops(&s.stops)) };
                return Err(Refusal { joints: s.stops.iter().map(|v| v.joint).collect(), reach: Some(now), ..say(why) });
            }
        }
        if let Some(i) = a.joint_index(v.joint) { a.joints[i].values[v.k as usize].drive = x.drive.map(|_| to); }
        *self = a;
        Ok(Solved { ok: true, off: self.off(), moved })
    }
    /// Whether loops have to follow when this number changes.
    fn in_loop(&self, v: Val) -> bool {
        let mut a = self.clone();
        if let Some(x) = a.joint_index(v.joint).and_then(|i| a.joints[i].values.get_mut(v.k as usize)) { x.drive = None; }
        let m = Mech::new(&a, None);
        m.dof(&a, v).is_some_and(|(d, _)| d.var != NONE && m.vars[d.var as usize].group != NONE)
    }
    /// Whether links or driven numbers leave this one no choice.
    fn edge_is_held(&self, v: Val) -> bool {
        let mut a = self.clone();
        if let Some(x) = a.joint_index(v.joint).and_then(|i| a.joints[i].values.get_mut(v.k as usize)) { x.drive = None; }
        let m = Mech::new(&a, None);
        m.dof(&a, v).is_none_or(|(d, _)| d.var == NONE)
    }
    /// What holds something back, as the end of a sentence.
    pub(crate) fn tell_stops(&self, stops: &[Val]) -> Said {
        if stops.is_empty() { return say!("the parts do not let it go further"); }
        let l: Vec<Said> = stops.iter().map(|v| self.joint_name(v.joint)).collect();
        if l.len() == 1 { say!("{} is at its limit", l[0]) } else { say!("{} are at their limits", and(&l)) }
    }

    /// Sends every number that has a rest value there, all at the same time.
    pub fn home(&mut self) -> Result<Track, Refusal> {
        let to: Vec<(Val, f64)> = self.joints.iter().flat_map(|j| j.values().iter().enumerate().filter_map(|(k, v)| v.rest.map(|r| (j.id.val(k as u8), v.within(r))))).collect();
        let t = self.motion(&[Leg { to, seconds: 1.0, even: false }], 60.0)?;
        t.show(self, t.seconds());
        Ok(t)
    }

    /// How far a number can go up and down from where it stands. In a loop that is less than its limits say, or more than one would think.
    pub fn range(&self, v: impl Into<Val>) -> Result<Range, Refusal> {
        let v = v.into();
        let u = self.check_value(v, 0.0)?;
        let mut a = self.clone();
        let x = a.joint_index(v.joint).map(|i| { let x = &mut a.joints[i].values[v.k as usize]; x.drive = None; *x }).unwrap_or_default();
        let m = Mech::new(&a, None);
        let mut out = Range { lo: x.lo, hi: x.hi, lo_stops: x.lo.map(|_| v).into_iter().collect(), hi_stops: x.hi.map(|_| v).into_iter().collect() };
        let Some((d, f)) = m.dof(&a, v) else { return Ok(out) };
        if d.var == NONE { let now = d.o * f; return Ok(Range { lo: Some(now), hi: Some(now), lo_stops: vec![], hi_stops: vec![] }); }
        let var = &m.vars[d.var as usize];
        if var.group == NONE {
            // links may bring limits of others with them
            for (end, up) in [(var.lo, d.s < 0.0), (var.hi, d.s > 0.0)] {
                let to = (end.is_finite()).then_some((d.s * end + d.o) * f);
                let by = to.and_then(|_| crate::drag::stop(&a, &m, d.var, (d.s > 0.0) == up)).into_iter().collect();
                if up { (out.hi, out.hi_stops) = (to, by); } else { (out.lo, out.lo_stops) = (to, by); }
            }
            return Ok(out);
        }
        let size = m.groups[var.group as usize].size;
        let step = match u { Unit::Degrees => 4.0, Unit::Mm => 0.05 * size };
        for up in [false, true] {
            let (mut b, mut drag) = (a.clone(), Drag::value(v));
            let sign = if up { 1.0 } else { -1.0 };
            let end = if up { x.hi } else { x.lo };
            let (mut to, mut found) = (x.now, None);
            for _ in 0..400 {
                to += sign * step;
                // a full turn, or far beyond all parts: it never ends
                if (to - x.now).abs() > match u { Unit::Degrees => 360.0 + step, Unit::Mm => 60.0 * size } { break; }
                let s = drag.rest(&mut b, end.map_or(to, |e| if up { to.min(e) } else { to.max(e) }));
                if !s.ok { return Err(self.why_not()); }
                let now = b.value(v).map_or(to, |v| v.now);
                if s.off > 1e-7 * step { found = Some((now, s.stops)); break; }
                if end.is_some_and(|e| if up { now >= e } else { now <= e }) { found = Some((now, vec![v])); break; }
            }
            // the last bit, now that nothing pulls back to where it began
            if let Some((_, by)) = &mut found && *by != [v] { let mut again = Drag::value(v); for _ in 0..4 { let s = again.rest(&mut b, to + sign * step); if s.moved < 1e-9 * size { break; } *by = s.stops; again = Drag::value(v); } }
            let (value, by) = found.map_or((None, vec![]), |(_, by)| (b.value(v).map(|v| v.now), by));
            if up { (out.hi, out.hi_stops) = (value, by); } else { (out.lo, out.lo_stops) = (value, by); }
        }
        Ok(out)
    }

    /// Works out a motion in time: one leg after the other, with this many shots per second. The assembly itself stays as it is.
    ///
    /// Numbers of other legs stay where they are meanwhile; what no leg names is free and follows. Where the parts cannot follow it is
    /// refused, with the moment it got to.
    pub fn motion(&self, legs: &[Leg], per_second: f64) -> Result<Track, Refusal> {
        let mut a = self.clone();
        let mut vals: Vec<Val> = vec![];
        for l in legs {
            if !(l.seconds > 0.0 && l.seconds <= 86_400.0) { return Err(say(say!("A motion needs a time above zero."))); }
            for (v, to) in &l.to {
                let u = self.check_value(*v, *to)?;
                let x = self.value(*v).copied().unwrap_or_default();
                if x.within(*to) != *to { return Err(Refusal { joints: vec![v.joint], reach: Some(x.within(*to)), ..say(say!("{} cannot go to {}: its limit is {}.", self.joint_name(v.joint).large(), with_unit(*to, u), with_unit(x.within(*to), u))) }); }
                if !vals.contains(v) { vals.push(*v); }
            }
        }
        if !(per_second > 0.0 && per_second <= 1000.0) { return Err(say(say!("A motion needs between 1 and 1000 shots per second."))); }
        if legs.iter().map(|l| l.seconds).sum::<f64>() * per_second * (self.comps.len() + self.joints.len()) as f64 > 2e7 { return Err(say(say!("These are too many shots."))); }
        // they are led by hand, so nothing else may hold them
        for v in &vals { if let Some(i) = a.joint_index(v.joint) { a.joints[i].values[v.k as usize].drive = None; } }
        let m = Mech::new(&a, None);
        let mut s = Stand::new(&m);
        if !(s.close(&m, 24) && m.wrong.is_empty()) { return Err(self.why_not()); }
        a.write(&m, &mut s);
        let mut lead = Lead::new(&a, &m, &vals)?;
        let start = a.clone();
        let shot = |a: &Self, at: f64| Shot { at, places: a.comps.iter().map(|c| c.place).collect(), values: a.joints.iter().flat_map(|j| j.values().iter().map(|v| v.now)).collect() };
        let mut shots = vec![shot(&a, 0.0)];
        let (mut now, mut time) = (vals.iter().map(|v| a.value(*v).map_or(0.0, |v| v.now)).collect::<Vec<_>>(), 0.0);
        for l in legs {
            let from = now.clone();
            let n = (l.seconds * per_second).ceil().max(1.0) as usize;
            for i in 1..=n {
                let t = i as f64 / n as f64;
                let part = if l.even { t } else { t * t * t * (10.0 + t * (6.0 * t - 15.0)) };
                let want: Vec<f64> = vals.iter().zip(&from).map(|(v, from)| l.to.iter().rev().find(|(w, _)| w == v).map_or(*from, |(_, to)| if i == n { *to } else { from + (to - from) * part })).collect();
                if !lead.take(&m, &mut s, &want) {
                    let at = time + l.seconds * i as f64 / n as f64;
                    let who: Vec<Said> = l.to.iter().map(|(v, _)| self.joint_name(v.joint)).collect();
                    let held = lead.held(&a, &m, &s);
                    return Err(Refusal { joints: held.iter().map(|v| v.joint).collect(), ..say(say!("{} cannot go all the way: after {} seconds {}.", and(&who).large(), crate::words::num(at), self.tell_stops(&held))) });
                }
                a.write(&m, &mut s);
                shots.push(shot(&a, time + l.seconds * t));
                now = want;
            }
            time += l.seconds;
        }
        // only what moves is kept
        let moves = |n: usize, same: &dyn Fn(&Shot, usize) -> bool| (0..n).filter(|&i| !shots.iter().all(|s| same(s, i))).collect::<Vec<_>>();
        let comps = moves(start.comps.len(), &|s, i| s.places[i] == shots[0].places[i]);
        let changed = moves(shots[0].values.len(), &|s, i| s.values[i] == shots[0].values[i]);
        let names: Vec<Val> = start.joints.iter().flat_map(|j| (0..j.kind.free()).map(|k| j.id.val(k as u8))).collect();
        for s in &mut shots { s.places = comps.iter().map(|&i| s.places[i]).collect(); s.values = changed.iter().map(|&i| s.values[i]).collect(); }
        Ok(Track { comps: comps.iter().map(|&i| start.comps[i].id).collect(), vals: changed.iter().map(|&i| names[i]).collect(), shots })
    }

    /// Whether a component is there. For those that ask about one.
    pub(crate) fn need(&self, c: CompId) -> Result<usize, Refusal> { self.comp_index(c).ok_or_else(|| say(COMP_GONE)) }
}

