//! Puts a motion into words: what kind it is, who moves, and what goes along.

use crate::equations::{Limit, Thing};
use crate::geom::{left_of, rank};
use crate::model::{Drawn, Entity, EntityId, PointId};
use crate::names::toward;
use crate::ways::{Motion, Moves, Scene, Way};
use ecad_say::{Said, say};
use kern_math::{Point2, Vec2};
use std::cmp::Reverse;
use std::collections::HashSet;

/// Something that moves as a whole and could give the sentence its name.
struct Who {
    name: Said,
    size: f64,
    at: Point2,
    /// A single thing, by its place in the list, and the row of things it is part of. A closed row can also stand for itself.
    one: Option<usize>,
    row: Option<usize>,
    /// A closed row or a circle, not only a part of a shape.
    whole: bool,
}

impl Scene {
    /// What kind of motion it is, whatever it was looked for as, and whether it bends.
    fn kind(&mut self, m: &Moves) -> (Motion, bool) {
        let n = m.pts.len() as f64;
        if m.pts.is_empty() { return (Motion::Size, false); }
        let mean = |f: &dyn Fn(PointId) -> Vec2| m.pts.iter().fold(Vec2::ZERO, |s, &p| s + f(p)) / n;
        let (mid, dir) = (mean(&|p| self.place(p)), mean(&|p| m.go(p)));
        // what is left once the common part is out: does it turn, does it grow?
        let rest: Vec<(Vec2, Vec2)> = m.pts.iter().map(|&p| (self.place(p) - mid, m.go(p) - dir)).collect();
        let l: f64 = rest.iter().map(|r| r.0.norm2()).sum();
        let part = |f: fn(Vec2, Vec2) -> f64| if l > 0.0 { rest.iter().map(|r| f(r.0, r.1)).sum::<f64>() / l } else { 0.0 };
        let (turn, grow) = (part(Vec2::cross), part(Vec2::dot));
        let off = |w: f64, k: f64| rest.iter().map(|(a, d)| *d - a.perp() * w - *a * k).map(|e| e.x.abs() + e.y.abs()).fold(0.0, f64::max);
        let still = |k: f64| mid - dir / k;
        if let Some(&i) = m.rates.first() {
            let (r, v) = (|i: usize| self.x0[self.s.r0 + i], |i: usize| m.v[2 * self.s.np + i]);
            let k = v(i) / r(i);
            let kind = if m.rates.iter().all(|&i| (v(i) - k * r(i)).abs() < 1e-5) && off(0.0, k) < 1e-5 { Motion::Grow { about: still(k) } } else { Motion::Size };
            return (kind, !self.runs(m, None));
        }
        let straight = self.runs(m, None);
        if off(0.0, 0.0) < 1e-6 {
            if straight { return (Motion::Slide { dir }, false); }
            // it only seems to slide: the end of a line that turns about the other one
            let arms: Vec<[PointId; 2]> = self.sk.ents.iter().flat_map(|e| match e.what { Entity::Line { a, b } => [Some([a, b]), Some([b, a])], Entity::Arc { c, a, b } => [Some([a, c]), Some([b, c])], _ => [None; 2] }).flatten().collect();
            for [a, b] in arms {
                let about = self.place(b);
                if m.goes(a) && !m.goes(b) && self.runs(m, Some(about)) { return (Motion::Turn { about }, false); }
            }
            return (Motion::Slide { dir }, true);
        }
        if off(turn, 0.0) < 1e-5 {
            let about = mid + dir.perp() / turn;
            if self.runs(m, Some(about)) { return (Motion::Turn { about }, false); }
        } else if straight && off(0.0, grow) < 1e-5 { return (Motion::Grow { about: still(grow) }, false); }
        (Motion::Other, !straight)
    }

    /// Says what a motion does, and how far a good wiggle goes.
    pub fn tell(&mut self, mut m: Moves) -> Way {
        let (mut kind, bends) = self.kind(&m);
        let (np, size) = (self.s.np, self.s.size);
        let about = if let Motion::Turn { about } = kind { Some(about) } else { None };
        let pin = |p: PointId| about.is_some_and(|c| self.place(p).dist(c) < 1e-6 * size);
        let hit: HashSet<EntityId> = m.ents.iter().copied().collect();
        let ends = |e: &Entity| e.ends().map(|l| l.map(|p| self.place(p)));
        let drawn = || self.sk.ents.iter().filter(|e| !e.help);

        // who moves as a whole: closed shapes, circles, then single lines and arcs. The biggest one gives the name
        let stiff = |e: &Entity| match *e { Entity::Circle { c, .. } => m.goes(c), _ => e.points().all(|p| m.goes(p) || pin(p)) && e.points().any(|p| m.goes(p)) };
        let ids: HashSet<EntityId> = self.sk.ents.iter().filter(|e| hit.contains(&e.id) && (matches!(kind, Motion::Grow { .. }) || stiff(&e.what))).map(|e| e.id).collect();
        let dir = m.pts.iter().fold(Vec2::ZERO, |s, &p| s + m.go(p)) / m.pts.len().max(1) as f64;
        let mut list: Vec<Who> = vec![];
        let mut seen: HashSet<EntityId> = HashSet::new();
        for (i, r) in self.names.rows.iter().enumerate().filter(|(_, r)| r.closed && r.ids.iter().all(|e| ids.contains(e))) {
            list.push(Who { name: r.name.clone(), size: r.size, at: r.mid, one: None, row: Some(i), whole: true });
            seen.extend(&r.ids);
        }
        for (i, e) in self.sk.ents.iter().enumerate().filter(|(_, e)| ids.contains(&e.id) && !seen.contains(&e.id) && !e.help) {
            let (name, row) = (self.names.of(e.id), self.names.row.get(&e.id).copied());
            list.push(match (&e.what, ends(&e.what)) {
                (_, Some([a, b])) => {
                    // a line that slides sideways to itself shows it best
                    let l = a.dist(b);
                    let across = |l: f64| if l == 0.0 { 0.0 } else { dir.cross(b - a).abs() / l };
                    let shows = if e.what.is_line() && matches!(kind, Motion::Slide { .. }) { 0.3 + 0.7 * across(l * dir.norm()) } else { 0.8 };
                    let held = if e.what.ends().is_some_and(|l| l.into_iter().any(pin)) { 50.0 } else { 1.0 };
                    Who { name, size: l * shows * held, at: a.lerp(b, 0.5), one: Some(i), row, whole: false }
                }
                (&Entity::Circle { c, r }, _) => Who { name, size: 1.6 * r, at: self.place(c), one: Some(i), row, whole: true },
                (Entity::Ellipse { .. } | Entity::Spline(_) | Entity::Beside(_), _) => {
                    let Some((lo, hi)) = self.sk.piece_of(&e.what).map(|g| g.bounds()) else { continue };
                    Who { name, size: 0.8 * lo.dist(hi), at: lo.lerp(hi, 0.5), one: Some(i), row, whole: true }
                }
                _ => continue,
            });
        }
        list.sort_by_key(|o| Reverse(rank(o.size, 1e-9 * size)));
        let covered = |e: &Drawn| list.iter().any(|o| o.whole && match (o.one, o.row) { (Some(i), _) => self.sk.ents[i].id == e.id, (None, Some(r)) => self.names.rows[r].ids.contains(&e.id), _ => false });
        let mut near = (list.iter().filter(|o| o.whole).count() + drawn().filter(|e| hit.contains(&e.id) && !covered(e)).count()).max(1);

        // its name, and who goes along
        let main = list.first();
        let mut at = main.map(|o| o.at);
        let mut who = main.map_or(Said::default(), |o| say!("the {}", o.name));
        let mut also = Said::default();
        if let Some(main) = main {
            let rest: Vec<Said> = list[1..].iter().filter(|o| o.whole || o.row.is_none_or(|r| o.row != main.row || !self.names.rows[r].closed)).map(|o| say!("the {}", o.name)).collect();
            if list.len() > 1 && drawn().all(|e| ids.contains(&e.id) || matches!(e.what, Entity::Circle { c, .. } if pin(c))) { who = say!("everything"); }
            else { also = match &rest[..] { [] => also, [a] => say!("{a} goes along").large(), [a, b] => say!("{a} and {b} go along").large(), _ => say!("{} other things go along", rest.len()) }; }
        } else if let Some(p) = m.pts.iter().copied().find(|&p| drawn().any(|e| e.what.points().any(|q| q == p))).or_else(|| m.pts.iter().copied().find(|p| self.used.contains(p))).or(m.pts.first().copied()) {
            who = say!("the {}", self.names.at(p));
            at = Some(self.place(p));
        }

        let along = |e: &Entity| ends(e).is_some_and(|[a, b]| e.is_line() && dir.cross(b - a).abs() < 1e-5 * a.dist(b));
        let end = |d: Vec2| say!("{} end", toward(if d.x.abs() > d.y.abs() { Vec2::new(d.x, 0.0) } else { Vec2::new(0.0, d.y) }));
        let lines = || self.sk.ents.iter().filter(|e| e.what.is_line());
        let mut say = Said::default();
        match kind {
            Motion::Slide { .. } => {
                let slot = main.and_then(|o| Some((o, &self.names.rows[o.row?]))).filter(|(_, r)| r.kind == "slot" && r.ids.iter().any(|&i| self.sk.entity(i).is_some_and(|e| along(&e))));
                if let Some((_, r)) = slot.filter(|s| !s.0.whole) { say = say!("the {} can get longer", r.name); also = Said::default(); }
                else {
                    let tiny = 1e-6 * size;
                    say = if dir.y.abs() < 1e-5 { say!("{who} can slide sideways") } else if dir.x.abs() < 1e-5 { say!("{who} can slide up and down") } else if slot.is_some() { say!("{who} can slide along its length") } else {
                        // along a line it stays on, or one it keeps touching
                        let meets = |e: &Drawn| ends(&e.what).is_some_and(|[a, b]| m.pts.iter().any(|&p| e.what.points().any(|q| q == p) || left_of(self.place(p), a, b).abs() < tiny));
                        let round = main.and_then(|o| o.one).map(|i| self.sk.ents[i].what.clone()).and_then(|e| Some((self.place(e.centre()?), self.sk.radius_of(&e))));
                        let touches = |e: &Drawn| ends(&e.what).zip(round).is_some_and(|([a, b], (c, r))| (left_of(c, a, b).abs() - r).abs() < tiny);
                        lines().find(|e| along(&e.what) && !stiff(&e.what) && meets(e)).or_else(|| lines().find(|e| along(&e.what) && !hit.contains(&e.id) && touches(e)))
                            .map_or_else(|| say!("{who} can slide at an angle"), |e| say!("{who} can slide along the {}", self.names.of(e.id)))
                    };
                }
            }
            Motion::Turn { .. } => {
                let hub: Vec<PointId> = self.used.iter().copied().filter(|&p| pin(p)).collect();
                let on_hub = |e: &&Drawn| e.what.centre().is_some_and(|c| hub.contains(&c));
                let arc = |e: &&Drawn| on_hub(e) && matches!(e.what, Entity::Arc { .. });
                let rim = self.sk.ents.iter().filter(arc).find(|e| e.what.ends().into_iter().flatten().any(|p| m.goes(p))).filter(|_| list.is_empty());
                let own = main.and_then(|o| o.one).map(|i| self.sk.ents[i].what.clone()).filter(Entity::is_line).and_then(|e| e.ends()).and_then(|[a, b]| hub.iter().find_map(|&p| if p == a { Some([a, b]) } else if p == b { Some([b, a]) } else { None }));
                say = if let Some(e) = rim { say!("{who} can slide along the {}", self.names.of(e.id)) }
                else if hub.contains(&PointId::ORIGIN) { say!("{who} can turn about the origin") }
                else if let Some([a, b]) = own { say!("{who} can turn about its {}", end(self.place(a) - self.place(b))) }
                else if let Some(e) = drawn().filter(on_hub).find(|e| matches!(e.what, Entity::Circle { .. })) { say!("{who} can turn about the {}", self.names.of(e.id)) }
                else if let Some(e) = self.sk.ents.iter().filter(arc).find(|e| main.is_some_and(|o| o.row.is_some() && self.names.row.get(&e.id) == o.row.as_ref())) { say!("{who} can turn about its {}", self.names.part(e.id)) }
                else if self.sk.ents.iter().filter(on_hub).any(|e| e.help) { say!("{who} can turn about its middle") }
                else if let Some(&p) = hub.first() { say!("{who} can turn about the {}", self.names.at(p)) }
                else { say!("{who} can turn") };
            }
            Motion::Grow { .. } => if list.is_empty() { kind = Motion::Other; } else { say = say!("{who} can change size"); },
            Motion::Size => {
                let real: Vec<usize> = m.rates.iter().copied().filter(|&i| !self.sk.ents[i].help).collect();
                if let Some(&i) = real.first().or(m.rates.first()) {
                    let (ents, names) = (&self.sk.ents, &self.names);
                    let (f, n) = (&ents[i], real.len());
                    let name = |i: usize| names.of(ents[i].id);
                    let row = |i: usize| names.row.get(&ents[i].id).map(|&r| &names.rows[r]);
                    let hole = |id: EntityId| names.of(id).ends_with("hole");
                    let rounds: Vec<EntityId> = row(i).filter(|r| r.closed).map_or(vec![], |r| r.ids.iter().copied().filter(|&e| names.of(e).contains(" round")).collect());
                    let like: Vec<EntityId> = drawn().filter(|e| matches!(e.what, Entity::Circle { .. }) && hole(e.id) == hole(f.id)).map(|e| e.id).collect();
                    also = Said::default();
                    if let Some(r) = row(i).filter(|r| r.kind == "slot" && n > 0 && real.iter().all(|&j| r.ids.contains(&ents[j].id))) { say = say!("the {} can get wider", r.name); }
                    else if n > 1 && real.iter().all(|&j| rounds.contains(&ents[j].id)) {
                        let shape = (names.part(f.id) != name(i)).then(|| row(i)).flatten().map(|r| r.name.clone());
                        say = match (n == rounds.len(), shape) {
                            (true, Some(s)) => say!("the fillets of the {s} can change size"), (true, None) => say!("the fillets can change size"),
                            (false, Some(s)) => say!("{n} fillets of the {s} can change size"), (false, None) => say!("{n} fillets can change size"),
                        };
                    } else if n > 1 && real.iter().all(|&j| like.contains(&ents[j].id)) {
                        say = match (n == like.len(), hole(f.id)) {
                            (true, true) => say!("the holes can change size"), (true, false) => say!("the circles can change size"),
                            (false, true) => say!("{n} holes can change size"), (false, false) => say!("{n} circles can change size"),
                        };
                    } else {
                        say = say!("the {} can change size", name(i));
                        if n > 1 { also = say!("{} other changes with it|{} others change with it", n - 1); }
                    }
                    near = self.sized(&m.rates).max(1);
                    at = Some(match f.what.centre() { Some(c) if matches!(f.what, Entity::Circle { .. }) => self.place(c), _ => self.sk.piece_of(&f.what).map_or(Point2::ZERO, |g| g.at(0.5).0) });
                }
            }
            Motion::Other => {}
        }
        if kind == Motion::Other { // parts that move differently: a bar with one end at rest says it best
            let mut bar: Option<(EntityId, Vec2, Point2)> = None;
            for e in lines().filter(|e| !e.help) {
                let Some([a, b]) = e.what.ends() else { continue };
                for (a, b) in [(a, b), (b, a)].into_iter().filter(|&(a, b)| m.goes(a) && !m.goes(b)) {
                    let (d, v) = (self.place(b) - self.place(a), m.go(a));
                    if d.norm() > bar.map_or(0.0, |b| b.1.norm()) && d.dot(v).abs() < 1e-5 * d.norm() * v.norm() { bar = Some((e.id, d, self.place(a))); }
                }
            }
            if let Some((e, d, a)) = bar {
                say = say!("the {} can turn about its {}", self.names.of(e), end(d));
                also = say!("The rest follows");
                at = Some(a);
            } else {
                say = say!("{who} can still move");
                if also.is_empty() && near > 1 { also = say!("What it is tied to goes along"); }
            }
        }

        // a wiggle that shows it well and stays clear of every limit
        let wide = about.map(|c| m.pts.iter().map(|&p| self.place(p).dist(c)).fold(0.0, f64::max));
        let mut amp = wide.map_or(0.05 * size, |w| (0.075 * size).min(0.22 * w));
        let dv = &mut self.s.red.dv;
        dv[..2 * np].copy_from_slice(&m.v[..2 * np]);
        dv[2 * np..self.s.r0].fill(0.0);
        dv[self.s.r0..].copy_from_slice(&m.v[2 * np..]);
        for (i, _) in self.sk.ents.iter().enumerate().filter(|(_, e)| hit.contains(&e.id)) {
            let limits: &[Limit] = match self.s.things[i] {
                Thing::Line { .. } => &[Limit::Line],
                Thing::Arc { a, b, .. } if a != b => &[Limit::Round, Limit::Thin, Limit::Full],
                Thing::Circle { .. } | Thing::Arc { .. } => &[Limit::Round],
                Thing::Dot { .. } | Thing::Curve { .. } => &[],
            };
            for &l in limits {
                let r = self.s.rate(l, i as u32).abs();
                if r > 1e-9 { amp = amp.min(0.35 * self.s.value(l, i as u32, &self.x0) / r); }
            }
        }
        // turns go counter-clockwise
        if let (Some(c), Some(&p)) = (about, m.pts.first()) && (self.place(p) - c).cross(m.go(p)) < 0.0 { for v in &mut m.v { *v = 0.0 - *v; } }
        let go: Vec<Vec2> = m.v[..2 * np].chunks(2).map(|p| Vec2::new(p[0], p[1])).collect();
        let mid = m.pts.iter().fold(Vec2::ZERO, |s, &p| s + self.place(p)) / m.pts.len().max(1) as f64;
        Way { say: say.large(), also, kind, go, swell: m.v[2 * np..].to_vec(), ents: m.ents, pts: m.pts, amp: amp.max(1e-3 * size), at: at.unwrap_or(mid), bends, near }
    }
}
