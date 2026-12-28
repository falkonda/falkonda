//! Putting a new joint in: which part comes to which, how it is turned, and which kind of joint is meant.

use crate::assembly::Assembly;
use crate::mech::{Mech, NONE};
use crate::model::{Ask, CompId, Connector, JOINT_GONE, Joint, JointId, Kind, Taken, Unit, Value};
use crate::pose::{DEG, Place, Rt};
use crate::solve::Solved;
use crate::words::{Refusal, num, say, small};
use kern_math::Vec3;

/// One way to put a part to where a joint wants it.
#[derive(Clone, Debug, PartialEq)]
pub struct Fit {
    /// The two z axes point against each other.
    pub flip: bool,
    /// How far the second x axis is turned from the first one, in degrees.
    pub start: f64,
    /// The component that comes, and where it then is in the world. All that hangs on it comes along.
    pub comp: CompId,
    pub place: Place,
    /// How far it turns, in degrees, and how far its connector goes, in mm.
    pub turn: f64,
    pub shift: f64,
}

/// What came of adding a joint.
#[derive(Clone, Debug, PartialEq)]
pub struct Added {
    pub id: JointId,
    /// All ways to put the loose part there, the one that was taken first. [`Assembly::choose`] takes another one.
    /// Empty if both parts were held already and only their joints moved.
    pub fits: Vec<Fit>,
    /// How many ways to move the joint took away. 0: other joints said the same already, and that does no harm.
    pub took: usize,
    pub solved: Solved,
}

/// A joint that is probably meant.
#[derive(Clone, Debug, PartialEq)]
pub struct Guess {
    /// Ready for [`Assembly::add`], with sides, limits and flips as they should be.
    pub ask: Ask,
    /// Why, in one sentence.
    pub why: String,
    /// How sure that is, from 0 to 1.
    pub sure: f64,
}

impl Assembly {
    /// Puts a joint in and brings the parts together.
    ///
    /// Of two parts that are both loose the second one comes to the first; a part that hangs on the ground never comes to one that does
    /// not. It comes on the shortest way with the smallest turn, unless `ask` says how it should stand. If the joint cannot hold together
    /// with the others nothing changes, and the refusal says which ones are in its way.
    pub fn add(&mut self, ask: Ask) -> Result<Added, Refusal> {
        let before = self.state();
        let mut fits = self.fits(&ask);
        let mut first = None;
        // both parts stand already: one flip after the other, the smaller turn first
        let tries: Vec<(bool, f64)> = if fits.is_empty() {
            let (flip, start) = self.nearest(&ask);
            if ask.flip.is_none() { let (_, other) = self.nearest(&ask.clone().flip(!flip)); vec![(flip, start), (!flip, other)] } else { vec![(flip, start)] }
        } else { vec![(fits[0].flip, fits[0].start)] };
        for (flip, start) in tries {
            let mut a = self.clone();
            let id = a.tie(ask.clone().flip(flip).start(start))?;
            if let Some(f) = fits.first() { a.bring(id, f)?; }
            let solved = a.solve();
            if solved.ok {
                let after = a.state().free;
                if fits.is_empty() { fits.clear(); }
                *self = a;
                return Ok(Added { id, fits, took: before.free.saturating_sub(after), solved });
            }
            if first.is_none() { first = Some(a.why_not()); }
        }
        Err(first.unwrap_or_else(|| say("This joint does not hold.")))
    }

    /// All ways to put the loose part of a new joint to the other one: both flips where they are not given, and for joints that do not
    /// turn also each quarter. The smallest turn comes first. Empty if both parts are held already, or if the joint makes no sense.
    pub fn fits(&self, ask: &Ask) -> Vec<Fit> {
        if ask.a.on == ask.b.on || [&ask.a, &ask.b].iter().any(|c| c.check().is_err() || (c.on != CompId::GROUND && self.component(c.on).is_none())) { return vec![]; }
        let m = Mech::new(self, None);
        let Some(moves_b) = self.who_comes(&m, &ask.a, &ask.b) else { return vec![] };
        let at = |c: &Connector| Rt::from(&self.world(c.on)).of(&c.rt());
        let (a, b) = (at(&ask.a), at(&ask.b));
        let rel = a.inverse().of(&b);
        let mut out = vec![];
        for flip in match ask.flip { Some(f) => vec![f], None if matches!(ask.kind, Kind::Ball) => vec![false], None => vec![false, true] } {
            for start in starts(ask, &rel, flip) {
                let to = seated(ask, &rel, flip, start);
                // the whole world of the one that comes is moved, so that its connector is where it belongs
                let (by, c) = if moves_b { (a.of(&to).of(&b.inverse()), ask.b) } else { (b.of(&to.inverse()).of(&a.inverse()), ask.a) };
                let place = Place::from(&by.of(&Rt::from(&self.world(c.on))));
                let was = if moves_b { b.t } else { a.t };
                out.push(Fit { flip, start, comp: c.on, place, turn: by.rotation().norm() * DEG, shift: by.point(was).dist(was) });
            }
        }
        // alike ones keep their order, so that the plain one comes first
        out.sort_by(|a, b| (a.turn * 1e6).round().total_cmp(&(b.turn * 1e6).round()));
        out
    }
    /// Whether the second side comes to the first, or the other way round. `None` if they hang together already.
    fn who_comes(&self, m: &Mech, a: &Connector, b: &Connector) -> Option<bool> {
        let root = |c: &Connector| if c.on == CompId::GROUND { Some(0) } else { m.at(self.comp_index(c.on)?).map(|(b, _)| m.root[b as usize]) };
        match (root(a), root(b)) { (Some(p), Some(q)) if p == q => None, (Some(_), Some(0)) => Some(false), (Some(_), Some(_)) => Some(true), _ => None }
    }
    /// Takes another way to put a part to its joint than the one that was taken when the joint was made.
    pub fn choose(&mut self, id: JointId, fit: &Fit) -> Result<Solved, Refusal> {
        let mut a = self.clone();
        a.edit(id, |j| (j.flip, j.start) = (fit.flip, fit.start))?;
        // what hangs on it comes along, if it hangs only there
        a.bring(id, fit)?;
        let s = a.solve();
        if !s.ok { return Err(a.why_not()); }
        *self = a;
        Ok(s)
    }
    /// Moves a component to its place in the world, with all that hangs together with it when this joint is not counted.
    fn bring(&mut self, id: JointId, fit: &Fit) -> Result<(), Refusal> {
        let i = self.joint_index(id).ok_or_else(|| say(JOINT_GONE))?;
        let mut on = vec![true; self.joints.len() + self.links.len()];
        on[i] = false;
        let m = Mech::new(self, Some(&on));
        let c = self.need(fit.comp)?;
        let by = Rt::from(&fit.place).of(&Rt::from(&self.world(fit.comp)).inverse());
        let Some((body, _)) = m.at(c) else { return Ok(()) };
        // it hangs on the ground or on the other side by other joints: then they decide
        let other = { let j = &self.joints[i]; if j.a.on == fit.comp { j.b.on } else { j.a.on } };
        let stays = self.comp_index(other).and_then(|c| m.at(c)).map_or(0, |(b, _)| m.root[b as usize]);
        if m.root[body as usize] == 0 || m.root[body as usize] == stays { return Ok(()); }
        for p in m.pieces.iter().filter(|p| p.top != NONE && p.body != NONE && m.root[p.body as usize] == m.root[body as usize]) {
            let holder = self.comps[p.top as usize].holder;
            let place = self.into_holder(holder, &Place::from(&by.of(&p.was)));
            self.set_place(self.comps[p.top as usize].id, place)?;
        }
        self.read_values(id);
        Ok(())
    }

    /// The flip and the start angle that ask for the shortest turn, unless they are given.
    pub(crate) fn nearest(&self, ask: &Ask) -> (bool, f64) {
        let at = |c: &Connector| Rt::from(&self.world(c.on)).of(&c.rt());
        let rel = at(&ask.a).inverse().of(&at(&ask.b));
        let flips: &[bool] = match ask.flip { Some(true) => &[true], Some(false) => &[false], None if ask.kind == Kind::Ball => &[false], None => &[false, true] };
        let all = flips.iter().flat_map(|&flip| starts(ask, &rel, flip).into_iter().map(move |s| (flip, s)));
        // the first one wins unless another is clearly better
        all.map(|(flip, start)| (flip, start, seated(ask, &rel, flip, start).of(&rel.inverse()).rotation().norm())).reduce(|a, b| if b.2 < a.2 - 1e-9 { b } else { a }).map_or((false, 0.0), |b| (b.0, b.1))
    }

    /// The joints that are probably meant when somebody picks these two connectors, the likeliest first.
    ///
    /// It goes by what they were taken from: a shaft in a hole turns, bolt circles are bolted together. It is only a proposal: each entry
    /// says why, and there is always one.
    pub fn guess(&self, a: &Connector, b: &Connector) -> Vec<Guess> {
        let mut out = guesses(a, b);
        // a second hinge next to the first one is one more of the same kind
        let same = self.joints.iter().find(|j| j.on && ((j.a.on == a.on && j.b.on == b.on) || (j.a.on == b.on && j.b.on == a.on)));
        if let Some(j) = same && !matches!(j.kind, Kind::Rigid) {
            let f = |c: &Connector| self.connector_frame(c);
            if let (Some(old), Some(new)) = (f(&j.a), f(a)) {
                let along = new.origin() - old.origin();
                if old.z().cross(new.z()).norm() < 1e-6 && along.cross(old.z()).norm() < 1e-6 * (1.0 + along.norm()) {
                    out.insert(0, Guess { ask: j.kind.between(*a, *b), why: format!("It is on one line with {}, which already joins these two.", self.name_of(j)), sure: 0.95 });
                }
            }
        }
        out.sort_by(|a, b| b.sure.total_cmp(&a.sure));
        let mut seen: Vec<std::mem::Discriminant<Kind>> = vec![];
        out.retain(|g| { let d = std::mem::discriminant(&g.ask.kind); let new = !seen.contains(&d); seen.push(d); new });
        out
    }
}

/// The start angles to choose from: only one where the joint can turn, else each quarter, or each hole of a bolt circle.
fn starts(ask: &Ask, rel: &Rt, flip: bool) -> Vec<f64> {
    if let Some(s) = ask.start { return vec![s]; }
    if !matches!(ask.kind, Kind::Rigid | Kind::Sliding) { return vec![0.0]; }
    let n = match (ask.a.from, ask.b.from) { (Taken::Bolts { n, .. }, Taken::Bolts { n: k, .. }) if n == k && (2..=360).contains(&n) => f64::from(n), _ => 4.0 };
    // first the z axes come together on the shortest way, then the x axis tells which is next
    let x = tilt(rel.z, if flip { -Vec3::Z } else { Vec3::Z }).dir(rel.x);
    let near = (x.y.atan2(x.x) * DEG * n / 360.0).round();
    let mut l: Vec<f64> = (0..n as i64).map(|i| { let i = (near as i64 + if i % 2 == 0 { -i / 2 } else { i / 2 + 1 }).rem_euclid(n as i64); let d = i as f64 * 360.0 / n; if d > 180.0 { d - 360.0 } else { d } }).collect();
    l.truncate(8);
    l
}
/// The shortest turn that brings direction `a` onto `b`.
pub(crate) fn tilt(a: Vec3, b: Vec3) -> Rt {
    let (c, s) = (a.dot(b), a.cross(b));
    if c < -1.0 + 1e-12 { let k = a.any_perp().unwrap_or(Vec3::X); return Rt::from_quat([0.0, k.x, k.y, k.z], Vec3::ZERO); }
    Rt::from_quat(crate::pose::unit([1.0 + c, s.x, s.y, s.z]), Vec3::ZERO)
}
/// Where the second connector goes, seen from the first: turned as little as it takes, its origin on the other one.
fn seated(ask: &Ask, rel: &Rt, flip: bool, start: f64) -> Rt {
    let mut j = Joint { id: JointId(0), name: String::new(), kind: ask.kind, a: ask.a, b: ask.b, flip, offset: ask.offset, start, values: ask.values, went: Default::default(), on: true };
    let used = j.kind.free();
    j.values[used..].fill(Value::default());
    let turned = if j.kind == Kind::Ball { *rel } else { tilt(rel.z, if flip { -Vec3::Z } else { Vec3::Z }).of(rel) };
    let e = Rt { t: Vec3::ZERO, ..Rt { t: Vec3::ZERO, ..turned }.of(&j.seat().inverse()) };
    let mut q = j.kind.read(&e, &[0.0; 3]);
    for ((q, v), (unit, _)) in q.iter_mut().zip(j.values()).zip(j.kind.values()) {
        // shifts begin at 0, angles where they are, and what is given is given
        let own = if *unit == Unit::Mm { 0.0 } else { *q * unit.factor() };
        // of an angle also the full turns that bring it within its limits
        let own = if *unit == Unit::Degrees { [own, own + 360.0, own - 360.0].into_iter().find(|o| v.within(*o) == *o).unwrap_or(own) } else { own };
        *q = v.drive.or(v.rest).unwrap_or(v.within(own)) / unit.factor();
    }
    let moved = j.kind.moves(&q, None, &mut Default::default());
    Rt { t: Vec3::new(0.0, 0.0, j.offset), ..Rt::HOME }.of(&moved).of(&j.seat())
}

/// What two connectors are probably for, by what they were taken from.
fn guesses(a: &Connector, b: &Connector) -> Vec<Guess> {
    use Taken::*;
    let g = |ask: Ask, sure: f64, why: String| Guess { ask, why, sure };
    let is = |k: Kind| k.between(*a, *b);
    let turned = |k: Kind| k.between(*b, *a);
    match (a.from, b.from) {
        (Hole { d }, Shaft { d: s }) | (Shaft { d: s }, Hole { d }) => {
            let play = d - s;
            let (hole, shaft) = (small(d), small(s));
            if play < -1e-6 {
                let sure = if -play < 0.03 * d + 0.05 { 0.8 } else { 0.4 };
                vec![g(is(Kind::Rigid), sure, format!("The shaft of {shaft} mm is thicker than the hole of {hole} mm: pressed in, it sits firmly.")), g(is(Kind::Turning), 0.3, "If the hole is made larger it can turn.".into())]
            } else if play <= 0.6f64.max(0.08 * d) {
                vec![
                    g(is(Kind::Turning), 0.9, format!("A shaft of {shaft} mm in a hole of {hole} mm turns in it.")),
                    g(is(Kind::Cylinder), 0.5, "If nothing holds it lengthwise it also slides.".into()),
                    g(is(Kind::Rigid), 0.35, "Pressed or glued in it does not move.".into()),
                ]
            } else {
                vec![g(is(Kind::Turning), 0.5, format!("Both are round, though the shaft of {shaft} mm has much play in the hole of {hole} mm.")), g(is(Kind::Rigid), 0.4, "With something in between it sits firmly.".into())]
            }
        }
        (Bolts { circle, n }, Bolts { circle: c, n: k }) if n == k && (circle - c).abs() <= 0.02 * circle.abs() + 0.2 => vec![g(is(Kind::Rigid), 0.95, format!("Both have {n} holes on a circle of {} mm: they are bolted together.", num(circle)))],
        (Bolts { .. }, _) | (_, Bolts { .. }) => vec![g(is(Kind::Rigid), 0.7, "Holes on a circle are for bolts, and bolts hold firmly.".into()), g(is(Kind::Turning), 0.3, "It could also turn about the middle of the circle.".into())],
        (Hole { d }, Hole { d: e }) if (d - e).abs() <= 0.05 * d.max(e) + 0.05 => vec![
            g(is(Kind::Turning), 0.6, format!("Two holes of {} mm: a pin through both makes a hinge.", small(d.min(e)))),
            g(is(Kind::Rigid), 0.5, "With a tight bolt, or with a second pair of holes, they are held firmly.".into()),
        ],
        (Slot { width, length }, other) | (other, Slot { width, length }) if matches!(other, Shaft { .. } | Hole { .. } | Thread { .. }) => {
            let d = match other { Shaft { d } | Hole { d } | Thread { d, .. } => d, _ => width };
            let ask = if matches!(a.from, Slot { .. }) { is(Kind::Slot) } else { turned(Kind::Slot) };
            let far = (length - d.min(width)).max(0.0) / 2.0;
            let fits = d <= width + 1e-6;
            let firm = if matches!(other, Shaft { .. }) { 0.3 } else { 0.55 };
            vec![
                g(ask.limits(-far, far), if fits { 0.9 } else { 0.4 }, if fits { format!("A pin of {} mm in a slot of {} mm slides {} mm along it and turns.", small(d), small(width), num(2.0 * far)) } else { format!("The pin of {} mm is thicker than the slot of {} mm.", small(d), small(width)) }),
                g(is(Kind::Rigid), firm, "With a tight bolt it stays where it is put.".into()),
            ]
        }
        (Ball { d }, Socket { d: s }) | (Socket { d: s }, Ball { d }) => vec![g(is(Kind::Ball), 0.95, if (d - s).abs() <= 0.1 * d.max(s) { format!("A ball of {} mm in its socket turns every way.", small(d)) } else { format!("A ball turns every way, though {} mm and {} mm do not match well.", small(d), small(s)) })],
        (Ball { .. } | Socket { .. }, _) | (_, Ball { .. } | Socket { .. }) => vec![g(is(Kind::Ball), 0.7, "A ball turns every way about its middle.".into()), g(is(Kind::Rigid), 0.3, "Glued on it does not move.".into())],
        (Thread { d, pitch, inner }, Thread { d: e, pitch: q, inner: i }) if inner != i => {
            let match_ = (d - e).abs() < 0.05 * d.max(e) && (pitch - q).abs() < 0.02 * pitch.abs().max(q.abs());
            vec![
                g(is(Kind::Screw { pitch }), if match_ { 0.8 } else { 0.35 }, if match_ { format!("An outer thread in an inner one, both M{} with {} mm for each turn.", num(d), num(pitch)) } else { "An outer thread in an inner one, but their sizes do not match.".into() }),
                g(is(Kind::Rigid), 0.6, "Screwed tight it does not move any more.".into()),
            ]
        }
        (Thread { .. }, Hole { .. } | Flat | Thread { .. }) | (Hole { .. } | Flat, Thread { .. }) => vec![g(is(Kind::Rigid), 0.7, "A screw holds things firmly.".into()), g(is(Kind::Turning), 0.35, "A screw can also be the axis of a hinge.".into())],
        (Flat, Flat) => vec![g(is(Kind::Rigid), 0.55, "Two flat faces on each other: most parts are fixed that way.".into()), g(is(Kind::Flat), 0.5, "If nothing holds them they slide on each other and turn.".into()), g(is(Kind::Sliding), 0.15, "On a rail it would slide one way only, along the axis of the first one.".into())],
        (Edge, Edge) => vec![g(is(Kind::Turning), 0.6, "Two edges on one line are like a hinge.".into()), g(is(Kind::Sliding), 0.4, "Or one slides along the other.".into()), g(is(Kind::Rigid), 0.3, "Glued together they do not move.".into())],
        (Shaft { .. }, Shaft { .. }) => vec![g(is(Kind::Rigid), 0.6, "Two shafts on one axis: a coupling holds them together.".into()), g(is(Kind::Turning), 0.4, "Or each turns by itself.".into())],
        (Hole { .. }, Hole { .. }) => vec![g(is(Kind::Turning), 0.5, "Two round holes on one axis: something round between them turns.".into()), g(is(Kind::Rigid), 0.45, "Or it is held firmly.".into())],
        (Shaft { .. } | Hole { .. }, Flat) | (Flat, Shaft { .. } | Hole { .. }) => vec![g(is(Kind::Rigid), 0.6, "Something round that stands on a flat face is mostly fixed there.".into()), g(is(Kind::Turning), 0.4, "It could also turn about its axis.".into())],
        (Point, Point) => vec![g(is(Kind::Rigid), 0.45, "Two points on each other, and both parts keep their directions.".into()), g(is(Kind::Ball), 0.4, "Two points on each other alone still let it turn every way.".into())],
        _ => vec![g(is(Kind::Rigid), 0.4, "Nothing tells what is meant, and most parts are fixed.".into()), g(is(Kind::Turning), 0.3, "It could also turn about the axis.".into())],
    }
}
