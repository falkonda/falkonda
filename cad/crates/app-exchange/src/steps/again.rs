//! Patterns. In the part a pattern starts at the first one and goes one way. Fusion also spreads copies to both sides and
//! leaves single ones out; such a pattern becomes several plain ones that together have every copy once.
use super::*;
use cadmpeg_ir::design::ops::body::{InstanceChange, PatternInstances};
use cadmpeg_ir::design::ops::shared::{LinearRun, RunSides};
use cadmpeg_ir::design::options::NativeOption;
use cadmpeg_ir::design::parameter::ParameterOwner;

/// Copies along one way: at which multiples of `gap` they are. `whole` is how the file says the count, if they simply go on.
#[derive(Clone)]
struct Row { at: Vec<i32>, gap: Said, whole: Option<Said> }
type Cell = (i32, i32);
/// Every `step`-th place, so many of them, first one included, for both ways.
type Piece = [(i32, i32); 2];

/// The same places with up to three of them left out, the fewest first.
fn fewer(all: &BTreeSet<Cell>) -> Vec<BTreeSet<Cell>> {
    let l: Vec<Cell> = all.iter().copied().filter(|c| *c != (0, 0)).collect();
    if l.len() < 2 || l.len() > 8 { return vec![]; }
    let mut m: Vec<u32> = (1..1u32 << l.len()).filter(|m| m.count_ones() <= 3 && (m.count_ones() as usize) < l.len()).collect();
    m.sort_by_key(|m| m.count_ones());
    m.into_iter().map(|m| all.iter().copied().filter(|c| !l.iter().enumerate().any(|(i, k)| m >> i & 1 == 1 && k == c)).collect()).collect()
}

/// Splits a set of places into plain patterns that begin at the first one, and single places that none of them can reach. With
/// `once` no copy comes twice.
fn cover(want: &BTreeSet<Cell>, once: bool) -> Option<(Vec<Piece>, Vec<Cell>)> {
    let mut left: BTreeSet<Cell> = want.iter().copied().filter(|c| *c != (0, 0)).collect();
    let far = |k: fn(&Cell) -> i32| want.iter().map(|c| k(c).abs()).max().unwrap_or(0);
    let (fi, fj) = (far(|c| c.0), far(|c| c.1));
    if want.len() > 2500 { return None; }
    let steps = |f: i32| (1..=f.min(40)).flat_map(|s| [s, -s]).collect::<Vec<_>>();
    let mut out = vec![];
    while !left.is_empty() {
        if out.len() >= 12 { return None; }
        let mut best: Option<(usize, Piece)> = None;
        for si in steps(fi).into_iter().chain((fi == 0).then_some(1)) { for sj in steps(fj).into_iter().chain((fj == 0).then_some(1)) {
            let good = |i: i32, j: i32| { let c = (i * si, j * sj); want.contains(&c) && (!once || c == (0, 0) || left.contains(&c)) };
            let mut wide = i32::MAX;
            for j in 0..=fj {
                let w = (0..=fi.min(wide - 1)).take_while(|i| good(*i, j)).count() as i32;
                if w == 0 { break; }
                wide = w;
                let new = (0..=j).flat_map(|b| (0..wide).map(move |a| (a * si, b * sj))).filter(|c| left.contains(c)).count();
                if new > 0 && best.as_ref().is_none_or(|b| new > b.0) { best = Some((new, [(si, wide), (sj, j + 1)])); }
            }
        } }
        let Some((_, [(si, n), (sj, m)])) = best else { return (left.len() <= 6).then(|| (out, left.into_iter().collect())) };
        for a in 0..n { for b in 0..m { left.remove(&(a * si, b * sj)); } }
        out.push([(si, n), (sj, m)]);
    }
    Some((out, vec![]))
}

impl Maker<'_> {
    /// Numbers that belong to a step, for when the step itself does not say what they are for.
    pub(super) fn own(&self, f: &FeatureId) -> (Vec<Said>, Vec<Said>, Vec<Said>) {
        let (mut counts, mut lengths, mut angles) = (vec![], vec![], vec![]);
        let mut all: Vec<_> = self.ir.design.parameters.iter().filter(|p| matches!(&p.owner, Some(ParameterOwner::Feature(o)) if o == f)).collect();
        all.sort_by_key(|p| p.position);
        for p in all { if let Some((s, unit)) = self.sums.with_unit(&p.id) { match unit { 0 => counts.push(s), 1 => lengths.push(s), _ => angles.push(s) } } }
        (counts, lengths, angles)
    }
    /// All readings of a row of copies, the likeliest first.
    fn rows<Q>(&self, r: &PatternRun<Q>, size: impl Fn(&cadmpeg_ir::design::dimension::Dimension<Q>) -> Option<Said>, spare: (Option<Said>, Option<Said>), ring: bool) -> Vec<Row> {
        let (n, d, span) = match &r.spacing {
            Spacing::Pitch { count, pitch } => (count.as_ref().and_then(|c| self.sums.count(c)), pitch.as_ref().and_then(&size), Some(false)),
            Spacing::Span { count, span } => (count.as_ref().and_then(|c| self.sums.count(c)), span.as_ref().and_then(&size), Some(true)),
            Spacing::Fit { count } => (count.as_ref().and_then(|c| self.sums.count(c)), Some(Said::plain(360.0)), Some(true)),
            _ => (None, None, None),
        };
        let (Some(n), Some(d)) = (n.or(spare.0), d.or(spare.1)) else { return vec![] };
        let k = n.v.round() as i32;
        if !(1..=1000).contains(&k) { return vec![]; }
        let line = |a: i32, b: i32| (a..=b).collect::<Vec<_>>();
        if k == 1 { return vec![Row { at: vec![0], gap: d, whole: Some(n) }]; }
        // Copies without a distance between them are all the same one.
        if d.v.abs() < 1e-9 { return vec![Row { at: vec![0], gap: Said::plain(20.0), whole: None }]; }
        let full = ring && (d.v.abs() - 360.0).abs() < 1e-9;
        let mut out = vec![];
        for by_span in match span { Some(s) => vec![s], None => vec![true, false] } {
            if let Some(RunSides::Symmetric { .. }) = r.sides {
                // With an even count the odd one is on the far side.
                let (lo, hi) = (-((k - 1) / 2), k / 2);
                for by in if !by_span { vec![1.0] } else if full { vec![f64::from(k)] } else { vec![f64::from(k / 2), f64::from(k - 1), f64::from(k) / 2.0] } { out.push(Row { at: line(lo, hi), gap: if by == 1.0 { d.clone() } else { d.times(1.0 / by) }, whole: None }); }
            } else {
                let by = if !by_span { 1.0 } else if full { f64::from(k) } else { f64::from(k - 1) };
                let gap = if by == 1.0 { d.clone() } else { d.times(1.0 / by) };
                let gap = if matches!(r.sides, Some(RunSides::Against)) { gap.minus() } else { gap };
                let more = if let Some(RunSides::Reverse(s)) = &r.sides { match &**s { Spacing::Pitch { count: Some(c), .. } | Spacing::Span { count: Some(c), .. } => self.sums.count(c).map_or(0, |c| c.v.round() as i32 - 1), _ => 0 } } else { 0 };
                out.push(Row { at: line(-more, k - 1), gap, whole: (more == 0).then(|| n.clone()) });
            }
        }
        out
    }
    /// All that [`Self::cells`] gives, and after it guesses at places that are left out without the file saying so. This happens
    /// where a copy lies beside the part, too.
    fn all_cells(a: &Row, b: &Row, gone: &[Vec<i32>]) -> Vec<(bool, BTreeSet<Cell>)> {
        let sure = Self::cells(a, b, gone);
        let more = if gone.is_empty() { sure.first().map(fewer).unwrap_or_default() } else { vec![] };
        sure.into_iter().map(|s| (true, s)).chain(more.into_iter().map(|s| (false, s))).collect()
    }
    /// The places of two rows without the ones that were left out, for each way the file could have counted them.
    fn cells(a: &Row, b: &Row, gone: &[Vec<i32>]) -> Vec<BTreeSet<Cell>> {
        let all: BTreeSet<Cell> = a.at.iter().flat_map(|i| b.at.iter().map(move |j| (*i, *j))).collect();
        if gone.is_empty() { return vec![all]; }
        let mut out: Vec<BTreeSet<Cell>> = vec![];
        // By their place from the first one, by their number in the row, or away from the first one, one side after the other.
        let turns = |r: &Row, i: i32| { let mut l = r.at.clone(); l.sort_by_key(|k| (k.abs(), -k)); l.get(i as usize).copied() };
        let up = |r: &Row, i: i32| { let mut l = r.at.clone(); l.sort_by_key(|k| (*k < 0, k.abs())); l.get(i as usize).copied() };
        let read: [&dyn Fn(&Row, i32) -> Option<i32>; 4] = [&|_, i| Some(i), &|r, i| r.at.get(i as usize).copied(), &turns, &up];
        for f in read {
            let l: Option<Vec<Cell>> = gone.iter().map(|g| Some(match g[..] { [i] => if a.at.len() > 1 { (f(a, i)?, 0) } else { (0, f(b, i)?) }, [i, j] => (f(a, i)?, f(b, j)?), _ => return None })).collect();
            let Some(l) = l else { continue };
            if l.iter().any(|c| !all.contains(c) || *c == (0, 0)) { continue; }
            let s: BTreeSet<Cell> = all.iter().copied().filter(|c| !l.contains(c)).collect();
            if !out.contains(&s) { out.push(s); }
        }
        out
    }

    pub(super) fn pattern(&mut self, p: &Pattern, id: &FeatureId) -> Vec<Way> {
        let (what, bodies, join) = match &p.seeds {
            PatternSeeds::Features { features, .. } if target(features).iter().all(|q| !matches!(q.target, PickTarget::Feature(_) | PickTarget::FeatureResult(_))) => {
                // It does not say which step: the last one that changed the solid is the likeliest.
                let last = self.part.steps.iter().rev().find(|s| !s.off && !matches!(s.does, Does::Sketch(_) | Does::Plane(_) | Does::Curve(_) | Does::Meet(_) | Does::Bridge(_)) && self.made.values().flatten().any(|m| *m == s.id)).map(|s| s.id);
                let Some(last) = last else { return vec![] };
                (self.made.values().find(|m| m.contains(&last)).cloned().unwrap_or_default(), vec![], None)
            }
            PatternSeeds::Features { features, .. } => {
                let mut l = vec![];
                for q in target(features) {
                    let id = match &q.target { PickTarget::Feature(f) | PickTarget::FeatureResult(f) => f, _ => return vec![] };
                    let Some(m) = self.made.get(id) else { return vec![] };
                    if m.iter().any(|s| self.part.step(*s).is_none_or(|s| s.off)) { return vec![]; }
                    for s in m { if !l.contains(s) { l.push(*s); } }
                }
                (l, vec![], None)
            }
            PatternSeeds::Bodies { bodies, join } => (vec![], self.named(target(bodies)), *join),
            PatternSeeds::Faces(_) => return vec![],
        };
        // A pattern of bodies whose names are lost can only be about the ones that are there.
        let sets: Vec<Vec<Name>> = if !what.is_empty() || !bodies.is_empty() { vec![bodies] } else { let all: Vec<Name> = self.bodies().iter().map(|b| b.id).collect(); let mut v: Vec<Vec<Name>> = if all.len() <= 4 { all.iter().map(|b| vec![*b]).collect() } else { vec![] }; if all.len() > 1 { v.push(all); } v };
        let gone: Vec<Vec<i32>> = match &p.instances { PatternInstances::Implicit(l) => l.iter().filter(|o| matches!(o.change, InstanceChange::Skipped)).map(|o| o.index.0.clone()).collect(), PatternInstances::Members(_) => vec![] };
        sets.into_iter().flat_map(|b| self.spread(p, id, &what, &b, join, &gone)).collect()
    }
    /// Where a mirror may stand when the file does not say it: the planes that every part has, those drawn, and then flat faces.
    fn mirrors(&self) -> Vec<(Vec3, Vec3)> {
        let mut v = vec![];
        let mut put = |o: Vec3, n: Vec3| if !v.iter().any(|q: &(Vec3, Vec3)| q.1.cross(n).norm() < 1e-7 && (q.0 - o).dot(n).abs() < 1e-6) { v.push((o, n)); };
        for p in self.planes.values() { put(p.1, p.2); }
        for n in [Vec3::X, Vec3::Y, Vec3::Z] { put(Vec3::ZERO, n); }
        for b in &self.built.bodies { for l in lies(&b.body).unwrap_or_default() { if let Sits::Plane { o, n } = l.sits { put(o, n); } } }
        v.truncate(24);
        v
    }
    pub(super) fn mirrored(&mut self) -> Vec<Way> {
        let all: Vec<Name> = self.bodies().iter().map(|b| b.id).collect();
        let sets: Vec<Vec<Name>> = if all.len() > 1 && all.len() <= 3 { std::iter::once(all.clone()).chain(all.iter().map(|b| vec![*b])).collect() } else { vec![all] };
        let abouts: Vec<On> = self.mirrors().into_iter().take(12).filter_map(|(o, n)| self.on(o, n)).map(|a| a.0).collect();
        let mut ways = vec![];
        for bodies in sets { for join in [true, false] { for about in &abouts { ways.push(vec![Does::Mirror(st::Mirror { what: vec![], bodies: bodies.clone(), about: about.clone(), join })]); } } }
        ways
    }
    fn spread(&mut self, p: &Pattern, id: &FeatureId, what: &[u32], bodies: &[Name], join: Option<bool>, gone: &[Vec<i32>]) -> Vec<Way> {
        let once = !bodies.is_empty();
        let make = |how: Array| Does::Pattern(st::Pattern { what: what.to_vec(), bodies: bodies.to_vec(), how, skip: vec![], other: vec![] });
        let count = |n: i32| Num::from(f64::from(n));
        let (counts, lengths, angles) = self.own(id);
        let one = Row { at: vec![0], gap: Said::plain(20.0), whole: None };
        match &p.layout {
            PatternLayout::Mirror(m) => {
                let all: Vec<(Vec3, Vec3)> = match self.flat_of(&m.plane) { Some(l) => vec![l], None => self.mirrors() };
                let abouts: Vec<On> = all.into_iter().filter_map(|(o, n)| self.on(o, n)).map(|a| a.0).collect();
                [join.unwrap_or(true), !join.unwrap_or(true)].into_iter().flat_map(|join| abouts.iter().map(move |about| vec![Does::Mirror(st::Mirror { what: what.to_vec(), bodies: bodies.to_vec(), about: about.clone(), join })])).collect()
            }
            PatternLayout::Circular(c) => {
                let lines = match self.axis_of(&c.axis) { Some(l) => vec![l], None => self.axes.values().copied().chain(self.turners()).collect() };
                let mut late = vec![];
                let rows = self.rows(&c.angular, |d| self.sums.angle(d), (counts.first().cloned(), angles.first().cloned()), true);
                let mut ways = vec![];
                for (o, d) in lines.into_iter().take(10) {
                    let Some((axis, look)) = self.turner(o, d, false) else { continue };
                    for r in &rows { for (sure, set) in Self::all_cells(r, &one, gone) {
                        let k = r.at.len() as i32;
                        let closed = (r.gap.v.abs() * f64::from(k) - 360.0).abs() < 1e-7;
                        let whole = r.whole.as_ref().filter(|_| set.len() == r.at.len());
                        let pieces = if whole.is_some() || closed && set.len() == r.at.len() { vec![[(1, k), (1, 1)]] } else { match cover(&set, once) { Some((p, l)) if l.is_empty() => p, _ => continue } };
                        for sign in if closed && set.len() == r.at.len() { vec![look] } else { vec![look, -look] } {
                            let gap = if sign < 0.0 { r.gap.minus() } else { r.gap.clone() };
                            if sure { &mut ways } else { &mut late }.push(pieces.iter().map(|[(s, n), _]| {
                                let turn = if closed && set.len() == r.at.len() { Said::plain(360.0) } else { gap.times(f64::from(s * (n - 1))) };
                                make(Array::Ring(st::Ring { axis: axis.clone(), n: whole.map_or(count(*n), Said::num), turn: turn.num() }))
                            }).collect());
                        }
                    } }
                }
                ways.extend(late);
                ways
            }
            PatternLayout::Path { path, .. } => {
                // Along a straight line it is a pattern like others. Where on the line it starts only says how many copies go back.
                let Some((_, d)) = target(path).iter().find_map(|p| self.line_pick(p)) else { return vec![] };
                let said = |k: &str| p.native_options.iter().find(|o| o.0.as_str().ends_with(k)).map(|o| o.1);
                let n = match said("path_count") { Some(NativeOption::Integer(n)) => self.sums.take_count(n), _ => counts.first().cloned() };
                let far = match said("path_distance") { Some(NativeOption::Length(d)) => self.sums.len(d), _ => lengths.first().cloned() };
                let (Some(n), Some(far)) = (n, far) else { return vec![] };
                let k = n.v.round() as i32;
                if !(2..=200).contains(&k) || far.v.abs() < 1e-9 { return vec![]; }
                let Some((axis, look)) = self.turner(Vec3::ZERO, d, true) else { return vec![] };
                let other = if d.cross(Vec3::X).norm() < 0.5 { Axis::Y } else { Axis::X };
                let mut ways = vec![];
                for back in 0..k.min(12) { for by in [1.0, 1.0 / f64::from(k - 1)] { for sign in [look, -look] {
                    let gap = if by == 1.0 { far.clone() } else { far.times(by) };
                    let run = |n: Num, sign: f64| make(Array::Grid(st::Grid { a: axis.clone(), n, gap: if sign < 0.0 { gap.minus() } else { gap.clone() }.num(), b: other.clone(), m: count(1), gap2: Num::from(20.0) }));
                    ways.push(if back == 0 { vec![run(n.num(), sign)] } else { let ahead = k - 1 - back; let mut w = vec![run(count(back + 1), -sign)]; if ahead > 0 { w.push(run(count(ahead + 1), sign)); } w });
                } } }
                ways
            }
            PatternLayout::Linear(l) => {
                let first = self.rows(&l.first.run, |d| self.sums.len(d), (counts.first().cloned(), lengths.first().cloned()), false);
                let second = match &l.second { None => vec![one], Some(s) => self.rows(&s.run, |d| self.sums.len(d), (counts.get(1).cloned(), lengths.get(1).cloned()), false) };
                let ways_of = |m: &Self, r: &LinearRun, not: Option<Vec3>| match m.way_of(&r.direction) { Some(d) => vec![d], None => [Vec3::X, Vec3::Y, Vec3::Z].into_iter().filter(|d| not.is_none_or(|n| n.cross(*d).norm() > 0.5)).collect() };
                let (mut ways, mut late) = (vec![], vec![]);
                for a in &first { for b in &second {
                    let (single, flat) = (a.at.len() == 1, b.at.len() == 1);
                    if single && flat { continue; }
                    let us: Vec<Vec3> = if single { vec![Vec3::ZERO] } else { ways_of(self, &l.first, None) };
                    for u in us {
                        let vs: Vec<Vec3> = match &l.second { Some(s) if !flat => ways_of(self, s, (!single).then_some(u)), _ => vec![Vec3::ZERO] };
                        for v in vs {
                            // A way that is not used still has to be one of the three.
                            let spare = |d: Vec3| if d.cross(Vec3::X).norm() < 0.5 { Axis::Y } else { Axis::X };
                            let along = |m: &mut Self, d: Vec3, other: Vec3| if d == Vec3::ZERO { Some((spare(other), 1.0)) } else { m.turner(Vec3::ZERO, d, true) };
                            let (Some((x, sx)), Some((y, sy))) = (along(self, u, v), along(self, v, u)) else { continue };
                            for (sure, set) in Self::all_cells(a, b, gone) {
                                let all = set.len() == a.at.len() * b.at.len();
                                let whole = |r: &Row| r.whole.clone().filter(|_| all);
                                let (pieces, lone) = if (single || whole(a).is_some()) && (flat || whole(b).is_some()) { (vec![[(1, a.at.len() as i32), (1, b.at.len() as i32)]], vec![]) } else { match cover(&set, once) { Some(p) if sure || p.1.is_empty() => p, _ => continue } };
                                for (ka, kb) in [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
                                    if single && ka < 0.0 || flat && kb < 0.0 { continue; }
                                    let gap = |r: &Row, k: f64, s: i32| { let g = if s.abs() == 1 { r.gap.clone() } else { r.gap.times(f64::from(s.abs())) }; if k * f64::from(s) < 0.0 { g.minus() } else { g }.num() };
                                    let mut w: Way = pieces.iter().map(|[(si, n), (sj, m)]| make(Array::Grid(st::Grid {
                                        a: x.clone(), n: if pieces.len() == 1 { whole(a) } else { None }.map_or(count(*n), |w| w.num()), gap: if single { Num::from(20.0) } else { gap(a, ka * sx, *si) },
                                        b: y.clone(), m: if pieces.len() == 1 { whole(b) } else { None }.map_or(count(*m), |w| w.num()), gap2: if flat { Num::from(20.0) } else { gap(b, kb * sy, *sj) },
                                    }))).collect();
                                    // Places that lie across get a way of their own.
                                    for (i, j) in &lone {
                                        let to = u * (ka * a.gap.v * f64::from(*i)) + v * (kb * b.gap.v * f64::from(*j));
                                        let Some((x, s)) = self.turner(Vec3::ZERO, to, true) else { continue };
                                        w.push(make(Array::Grid(st::Grid { a: x, n: count(2), gap: Num::from(to.norm() * s), b: spare(to.normalized().unwrap_or(Vec3::X)), m: count(1), gap2: Num::from(20.0) })));
                                    }
                                    if w.len() == pieces.len() + lone.len() { if sure { &mut ways } else { &mut late }.push(w); }
                                }
                            }
                        }
                    }
                } }
                ways.extend(late);
                ways
            }
            _ => vec![],
        }
    }

    /// Bodies put in once more in the same place.
    pub(super) fn double(&mut self, l: &[Picked], want: Option<&[Solid]>) -> Vec<Way> {
        // Where they went is seen in what came out: the same shape as an old body, somewhere else.
        let mut new: Vec<Measure> = want.unwrap_or_default().iter().filter_map(|w| Measure::of(&w.body).ok()).collect();
        let old: Vec<(Name, Measure)> = self.bodies().to_vec().iter().filter_map(|b| Some((b.id, self.measure(b)?))).collect();
        for (_, m) in &old { if let Some(i) = new.iter().position(|n| n.same(m)) { new.swap_remove(i); } }
        let mut moved: Vec<([f64; 3], Vec<Name>)> = vec![];
        let mut found = !new.is_empty();
        for n in &new {
            let d = |m: &Measure| std::array::from_fn::<f64, 3, _>(|i| n.center[i] - m.center[i]);
            let like = |m: &Measure| { let d = d(m); Measure { center: std::array::from_fn(|i| m.center[i] + d[i]), low: std::array::from_fn(|i| m.low[i] + d[i]), high: std::array::from_fn(|i| m.high[i] + d[i]), ..*m }.same(n) };
            let Some((id, m)) = old.iter().filter(|o| like(&o.1)).min_by_key(|o| moved.iter().any(|g| g.1.contains(&o.0))) else { found = false; break };
            let to = d(m).map(|v| (v * 1e7).round() / 1e7 + 0.0);
            match moved.iter_mut().find(|g| g.0 == to && !g.1.contains(id)) { Some(g) => g.1.push(*id), None => moved.push((to, vec![*id])) }
        }
        let shown: Option<Way> = found.then(|| moved.into_iter().map(|(d, bodies)| Does::Move(st::Move { bodies, x: d[0].into(), y: d[1].into(), z: d[2].into(), copy: true, ..Default::default() })).collect());
        let told = self.named(l);
        let all: Vec<Name> = self.bodies().iter().map(|b| b.id).collect();
        let mut sets: Vec<Vec<Name>> = if told.is_empty() { all.iter().take(8).map(|b| vec![*b]).collect() } else { vec![told] };
        if all.len() > 1 { for k in 2..=all.len().min(6) { sets.push(all[..k].to_vec()); sets.push(all[all.len() - k..].to_vec()); } }
        shown.into_iter().chain(sets.into_iter().map(|bodies| vec![Does::Move(st::Move { bodies, copy: true, ..Default::default() })])).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn check(l: &[Cell], once: bool, most: usize) {
        let want: BTreeSet<Cell> = l.iter().copied().collect();
        let (p, l) = cover(&want, once).expect("it can be split");
        assert!(p.len() <= most && l.is_empty(), "{} pieces, {l:?} left", p.len());
        let mut got: Vec<Cell> = p.iter().flat_map(|[(si, n), (sj, m)]| (0..*n).flat_map(move |a| (0..*m).map(move |b| (a * si, b * sj)))).filter(|c| *c != (0, 0)).collect();
        got.sort_unstable();
        if once { let n = got.len(); got.dedup(); assert_eq!(n, got.len(), "a copy came twice"); }
        assert_eq!(got.into_iter().chain([(0, 0)]).collect::<BTreeSet<_>>(), want);
    }
    #[test]
    fn both_sides() { check(&[(-1, 0), (0, 0), (1, 0), (2, 0)], true, 2); }
    #[test]
    fn four_corners() { let l: Vec<Cell> = (-1..=1).flat_map(|i| (-2..=2).map(move |j| (i, j))).collect(); check(&l, false, 4); }
    #[test]
    fn middle_left_out() { let l: Vec<Cell> = (0..3).flat_map(|i| (0..3).map(move |j| (i, j))).filter(|c| *c != (1, 1)).collect(); check(&l, false, 5); }
    #[test]
    fn lying_across() { let (_, l) = cover(&[(0, 0), (1, 1)].into(), false).unwrap(); assert_eq!(l, [(1, 1)]); }
    #[test]
    fn some_left_out() { let l = fewer(&(0..4).map(|i| (i, 0)).collect()); assert_eq!(l.len(), 6); assert!(l.iter().all(|s| s.contains(&(0, 0)) && s.len() > 1)); }
    #[test]
    fn every_second() { check(&[(0, 0), (2, 0), (4, 0)], true, 1); }
}
