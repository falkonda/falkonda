//! A whole drawing of a part, made the way a workshop needs it: as few views as show everything, a section where something is hidden
//! inside, and every size once.

use crate::draw::Arrange;
use crate::features::Features;
use crate::known::Solid;
use crate::needs::axes;
use crate::refs::Ref;
use crate::sheet::{Cutting, Paper, Pass, SCALES, Sheet, ViewId, What};
use crate::solid::Sits;
use crate::solids::{Lay, Solids};
use crate::space::Look;
use crate::stand::usual;
use crate::trace::Rect;
use crate::units::Unit;
use kern_math::{Vec2, Vec3};

/// What a proposal has to keep to. Everything that is left open is chosen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wish { pub paper: Option<Paper>, pub upright: Option<bool>, pub scale: Option<f64>, /** Third angle, as in America. */ pub third: bool, /** Without the picture of the whole part. */ pub flat: bool, /** In what sizes are written. With inches paper is that of America. */ pub unit: Unit, /** The frame and the title block of a company. */ pub template: Option<std::sync::Arc<crate::template::Template>>, /** What it wants to see on it. Fields it asks for take their room. */ pub rules: Option<std::sync::Arc<crate::rules::Rules>> }

impl Wish { fn sheet(&self, paper: Paper, upright: bool) -> Sheet { let mut s = Sheet::new(paper, upright); s.use_unit(self.unit); s.template.clone_from(&self.template); s.rules.clone_from(&self.rules); s } }

/// A parts list with more rows than this gets sheets of its own.
const LISTED: usize = 16;
/// With more different parts than this the numbers stand only where everything is pulled apart, as the other views would drown in them.
pub(crate) const NUMBERED: usize = 25;
/// From so many different parts on an assembly is shown pulled apart as well.
const OPENED: usize = 3;

/// Something that lies inside of a part, in the view a section is taken from: its middle, how far it reaches along the line of a section
/// and across it, and how far off its middle a line may run and still show it well.
struct Inner { at: Vec2, along: f64, across: f64, slack: f64, weight: f64, on: Ref }

/// How large a view is, by its look.
fn extent(all: &Solids, l: &Look) -> Vec2 { let b = all.bounds(); if b.is_empty() { return Vec2::ZERO; } let s = b.size(); let f = |d: Vec3| d.x.abs() * s.x + d.y.abs() * s.y + d.z.abs() * s.z; Vec2::new(f(l.right), f(l.up)) }

fn turned_to(axes: [Vec3; 3], l: &Look) -> Look { let f = |v: Vec3| axes[0] * v.x + axes[1] * v.y + axes[2] * v.z; Look { right: f(l.right), up: f(l.up), to: f(l.to) } }

/// The view from which most of a part is seen from the front.
fn main_look(s: &Solid, f: &Features, axes: [Vec3; 3]) -> Look {
    let mut best = (f64::NEG_INFINITY, Look::FRONT);
    let all: f64 = s.faces.iter().map(|f| f.area).sum::<f64>().max(1e-12);
    for l in [Look::FRONT, Look::ABOVE, Look::RIGHT, Look::BELOW, Look::LEFT, Look::BACK].map(|l| turned_to(axes, &l)) {
        let along = |d: Vec3| d.cross(l.to).norm() < 1e-6;
        let mut kinds: Vec<(f64, bool)> = vec![];
        let mut score = 0.0;
        for h in f.holes.iter().filter(|h| along(h.axis)) { let open = h.axis.dot(l.to) > 0.0; let d = h.steps[0].d; if open || h.through { score += 0.4; if !kinds.contains(&(d, true)) { kinds.push((d, true)); score += 2.0 + if open { 0.4 } else { 0.0 }; } } }
        for r in &f.rounds { if along(f.walls[r.wall].axis) && !matches!(f.walls[r.wall].sits, Sits::Torus { .. }) && !kinds.contains(&(r.r, false)) { kinds.push((r.r, false)); score += 2.0; } }
        for t in f.slots.iter().filter(|t| along(t.axis)) { score += if t.axis.dot(l.to) > 0.0 { 2.0 } else { 1.0 }; }
        // slanted faces are seen edge-on from here, and what faces the eye is seen in full
        score += 1.5 * s.faces.iter().filter(|k| matches!(k.sits, Sits::Plane { n, .. } if n.dot(l.to).abs() < 1e-6 && n.dot(l.right).abs() > 1e-6 && n.dot(l.up).abs() > 1e-6)).count().min(3) as f64;
        score += 2.0 * s.faces.iter().filter(|k| matches!(k.sits, Sits::Plane { n, .. } if n.dot(l.to) > 1.0 - 1e-9)).map(|k| k.area).sum::<f64>() / all;
        if score > best.0 + 1e-6 { best = (score, l); }
    }
    best.1
}

/// What lies inside of the part, for a section of this view seen from a side.
fn inside(s: &Solid, f: &Features, l: &Look, from: Vec2) -> Vec<Inner> {
    let face = |i: usize| Ref::face(s.id, s.faces[i].id, s.faces[i].mid);
    let (d, e) = (from, from.perp());
    let front = |a: Vec3| a.cross(l.to).norm() < 1e-6;
    let mut out: Vec<Inner> = vec![];
    for h in f.holes.iter().filter(|h| front(h.axis)) {
        let r = h.steps.iter().map(|s| 0.5 * s.d.max(s.e)).fold(0.0, f64::max);
        out.push(Inner { at: l.at(h.o), along: r, across: r, slack: 1e-4 * r, weight: if !h.through || h.steps.len() > 1 { 3.0 } else { 0.5 }, on: face(f.walls[h.steps[0].wall].faces[0] as usize) });
    }
    for t in f.slots.iter().filter(|t| front(t.axis) && t.hollow) {
        let [p, q] = t.o.map(|o| l.at(o));
        let w = q - p;
        for (i, o) in [p, q].into_iter().enumerate() { out.push(Inner { at: o, along: t.r + if w.dot(e).abs() > w.dot(d).abs() { 0.5 * w.norm() } else { 0.0 }, across: t.r, slack: 1e-4 * t.r, weight: if t.through { 0.4 } else { 1.5 }, on: face(f.walls[t.walls[i]].faces[0] as usize) }); }
    }
    // floors of pockets: flat faces with walls all around them, where a line anywhere near the middle shows the depth
    for (i, k) in s.faces.iter().enumerate() {
        if !matches!(k.sits, Sits::Plane { n, .. } if n.dot(l.to).abs() > 1.0 - 1e-9) || f.holes.iter().any(|h| front(h.axis) && h.steps.iter().any(|t| (h.o - h.axis * t.to - k.mid).norm() < 1e-3 * (1.0 + t.d))) { continue; }
        let rims: Vec<&crate::known::Line> = k.edges.iter().map(|e| &s.edges[*e as usize]).collect();
        let bend: Vec<f64> = rims.iter().map(|e| crate::features::fold(s, e)).collect();
        if rims.len() < 3 || bend.iter().any(|r| *r < -1e-9) || !bend.iter().any(|r| *r > 1e-9) { continue; }
        let (mut lo, mut hi) = (Vec2::new(f64::INFINITY, f64::INFINITY), Vec2::new(f64::NEG_INFINITY, f64::NEG_INFINITY));
        for t in rims.iter().flat_map(|e| (0..=8).map(|i| e.space.at(f64::from(i) / 8.0))) { let p = l.at(t); let q = Vec2::new(p.dot(e), p.dot(d)); (lo, hi) = (lo.min(q), hi.max(q)); }
        let (m, h) = ((lo + hi) * 0.5, (hi - lo) * 0.5);
        out.push(Inner { at: e * m.x + d * m.y, along: h.x, across: h.y, slack: 0.65 * h.y, weight: 4.0, on: face(i) });
    }
    out
}

/// The same for several bodies: every axis that something turns about or is held on, once.
fn within(all: &Solids, l: &Look, from: Vec2) -> Vec<Inner> {
    let mut out: Vec<Inner> = vec![];
    let size = all.bounds().size().norm();
    let mut add = |n: Inner| match out.iter_mut().find(|o| o.at.dist(n.at) < 1e-5 * size) {
        // several around one axis: the more there are, the more there is to see
        Some(o) => { o.weight += n.weight; o.along = o.along.max(n.along); o.across = o.across.max(n.across); }
        None => out.push(n),
    };
    for (b, s) in all.all.iter().enumerate() {
        let f = all.features(b);
        for mut i in inside(s, f, l, from) { i.weight = i.weight.max(1.5); add(i); }
        // a shaft or a bolt that stands towards the eye
        if let Some((o, d)) = f.turned && d.cross(l.to).norm() < 1e-6 && let Some(w) = f.shafts.iter().find(|h| h.axis.cross(d).norm() < 1e-6).and_then(|h| h.walls.first()) {
            let r = s.at.iter().map(|p| (*p - o).cross(d).norm()).fold(0.0, f64::max);
            let k = &s.faces[f.walls[*w].faces[0] as usize];
            add(Inner { at: l.at(o), along: r, across: r, slack: 1e-4 * r, weight: 1.5, on: Ref::face(s.id, k.id, k.mid) });
        }
    }
    out
}

/// The line through as much as possible, with steps to what would be left out.
fn cutting(l: &[Inner], from: Vec2) -> Option<Cutting> {
    let (d, s) = (from, from.perp());
    let hit = |i: &Inner, y: f64| (i.at.dot(d) - y).abs() <= i.slack.max(1e-6);
    // what is only grazed looks like something it is not
    let graze = |i: &Inner, y: f64| !hit(i, y) && (i.at.dot(d) - y).abs() < i.across * 1.02 + 1e-6;
    let score = |y: f64| l.iter().map(|i| if hit(i, y) { i.weight } else if graze(i, y) { -0.6 } else { 0.0 }).sum::<f64>();
    let best = l.iter().max_by(|a, b| score(a.at.dot(d)).total_cmp(&score(b.at.dot(d))))?;
    let y0 = best.at.dot(d);
    if !l.iter().any(|i| hit(i, y0) && i.weight >= 1.5) { return None; }
    // stretches along the line that are taken, each with the thing it goes through and how deep the line lies there
    let mut on: Vec<(f64, f64, f64, Ref)> = l.iter().filter(|i| hit(i, y0)).map(|i| (i.at.dot(s), i.along, y0, if (i.at.dot(d) - y0).abs() < 1e-6 { i.on } else { best.on })).collect();
    let mut rest: Vec<&Inner> = l.iter().filter(|i| i.weight >= 1.5 && !hit(i, y0)).collect();
    rest.sort_by(|a, b| b.weight.total_cmp(&a.weight));
    for i in rest {
        let x = i.at.dot(s);
        if on.len() >= 5 || on.iter().any(|o| (x - o.0).abs() < o.1 + i.along + 0.5) { continue; }
        on.push((x, i.along, i.at.dot(d), i.on));
    }
    on.sort_by(|a, b| a.0.total_cmp(&b.0));
    // a step stands where nothing is, or there is none
    let mut through: Vec<Pass> = vec![];
    let mut last: Option<(f64, f64, f64)> = None;
    for (x, r, y, r0) in on {
        if let Some((px, pr, py)) = last && (py - y).abs() < 1e-7 { last = Some(if x + r > px + pr { (x, r, y) } else { (px, pr, py) }); continue; }
        through.push(Pass { at: r0, until: None });
        last = Some((x, r, y));
    }
    Some(Cutting { through, ..Cutting::default() })
}

impl Wish {
    /// The papers it may be, the smallest first: what is wanted, else those that the company uses.
    fn papers(&self) -> Vec<Paper> {
        if let Some(p) = self.paper { return vec![p]; }
        let all = Paper::of(self.unit);
        let own: Vec<Paper> = self.rules.as_ref().map_or(vec![], |r| all.iter().copied().filter(|p| r.papers.contains(p)).collect());
        if own.is_empty() { all.to_vec() } else { own }
    }
}

/// How far a part is the same all the way, and how long what is left gets on the paper: the direction, and the scale it can have then.
struct Long { up: bool, scale: f64, size: f64 }
/// A part so long and thin that nobody could read it whole. A piece of it is left out then.
fn long_one(all: &Solids, l: &Look, start: f64) -> Option<Long> {
    let size = extent(all, l);
    let deep = extent(all, &l.beside(Vec2::new(1.0, 0.0))).x;
    let up = size.y > size.x;
    let (long, wide) = (size.x.max(size.y), size.x.min(size.y).max(deep.min(size.x.max(size.y))));
    if long < 6.0 * wide || wide * start >= 12.0 { return None; }
    let list: Vec<f64> = crate::views::plain_stretches(all, if up { l.up } else { l.right }).into_iter().map(|(a, b)| b - a).filter(|x| *x >= crate::views::MOST * long).collect();
    // at every scale only what is longer than its gap needs is left out
    let left = |k: f64| { let keep = crate::views::LEFT.max(crate::views::END * size.x.min(size.y) * k); let gap = 2.0 * keep + 4.0; let out: f64 = list.iter().filter(|x| **x * k > 4.0 * keep).map(|x| x * k - gap).sum(); long * k - out };
    let scale = SCALES.into_iter().find(|k| wide * k <= 60.0 && left(*k) <= 190.0)?;
    (scale >= 2.0 * start * (1.0 - 1e-9)).then(|| Long { up, scale, size: left(scale) / scale })
}

/// The cut through a round part whose holes do not lie in one line: from a hole to the middle, and on to another one, unfolded.
fn around(s: &Solid, f: &Features, l: &Look, from: Vec2) -> Option<Cutting> {
    let (o, d) = f.turned?;
    let (c, side) = (l.at(o), from.perp());
    let face = |w: usize| { let i = f.walls[w].faces[0] as usize; Ref::face(s.id, s.faces[i].id, s.faces[i].mid) };
    // every hole with its direction from the middle, equal ones together
    let holes: Vec<(usize, Vec2)> = (0..f.holes.len()).filter(|h| f.holes[*h].axis.cross(d).norm() < 1e-6).filter_map(|h| Some((h, (l.at(f.holes[h].o) - c).normalized().filter(|_| l.at(f.holes[h].o).dist(c) > 1e-4)?))).collect();
    let mut groups: Vec<Vec<(usize, Vec2)>> = vec![];
    for h in holes { match groups.iter_mut().find(|g| f.alike(g[0].0, h.0)) { Some(g) => g.push(h), None => groups.push(vec![h]) } }
    let hit = |h: &(usize, Vec2)| h.1.dot(from).abs() < 1e-4;
    let lost: Vec<&Vec<(usize, Vec2)>> = groups.iter().filter(|g| !g.iter().any(hit)).collect();
    if lost.is_empty() || lost.len() > 2 { return None; }
    let level = |h: &&(usize, Vec2)| h.1.dot(side).abs();
    let a = lost[0].iter().max_by(|x, y| level(x).total_cmp(&level(y)))?;
    // on the other side of the middle, and not back beside itself
    let far = |h: &&(usize, Vec2)| h.1.dot(a.1) < -0.17;
    let b = match lost.get(1) { Some(g) => Some(g.iter().filter(far).max_by(|x, y| level(x).total_cmp(&level(y)))?), None => groups.iter().flatten().filter(far).max_by(|x, y| level(x).total_cmp(&level(y))) };
    let wall = |h: usize| face(f.core(&f.holes[h]).map_or(f.holes[h].steps[0].wall, |c| c.wall));
    let middle = f.shafts.iter().filter(|k| k.axis.cross(d).norm() < 1e-6).flat_map(|k| &k.walls).chain(f.holes.iter().filter(|h| h.axis.cross(d).norm() < 1e-6 && l.at(h.o).dist(c) < 1e-4).flat_map(|h| h.steps.iter().map(|s| &s.wall))).find(|w| f.walls[**w].full()).map(|w| face(*w))?;
    let end = match b { Some(b) => wall(b.0), None => Ref::place(o - (l.right * side.x + l.up * side.y) * (a.1.dot(side).signum() * 0.5 * s.bounds.size().norm())) };
    Some(Cutting { way: vec![wall(a.0), middle, end], ..Cutting::default() })
}

/// Better a view in which up is up, and better one from above than one from below.
fn nice(main: &Look, from: Vec2, up: Vec3) -> f64 { let l = main.beside(from); 2.0 * l.up.dot(up) + l.to.dot(up) }

/// A view that is to be there: what it shows, and at which side of the main one it stands.
struct Plan { what: Option<Cutting>, from: Vec2 }

impl Sheet {
    /// All sheets of a drawing. For a part that is one. An assembly also gets a sheet on which it is pulled apart, so that every part
    /// shows with its number, and a long parts list gets sheets of its own.
    pub fn propose_all(all: &Solids, wish: &Wish) -> Vec<Sheet> {
        let mut out = vec![Self::propose(all, wish)];
        let n = Self::rows(all).len();
        if n >= OPENED { out.extend(Self::propose_apart(all, wish)); }
        if all.len() > 1 && n > LISTED { out.extend(Self::propose_list(all, wish)); }
        if !all.at(Lay::Flat).guess && (all.at(Lay::Flat).creases.iter().any(|c| !c.at.is_empty()) || !all.at(Lay::Flat).forms.is_empty()) { out.extend(Self::propose_flat(all, wish)); }
        let n = out.len() as u32;
        for (s, i) in out.iter_mut().zip(1..) { (s.title.page, s.title.pages) = (i, n); }
        out
    }
    /// This sheet laid out anew, as what it is: views of the whole, everything pulled apart, or a page of the parts list.
    pub fn again(&self, all: &Solids, wish: &Wish) -> Sheet {
        if self.list > 0 { return Sheet { list: self.list, third: wish.third, ..wish.sheet(wish.paper.unwrap_or(Paper::of(wish.unit)[0]), wish.upright.unwrap_or(true)) }; }
        if !self.views.is_empty() && self.views.iter().all(|v| self.lay(v.id) == Lay::Flat) && let Some(s) = Self::propose_flat(all, wish) { return s; }
        let own = !self.views.is_empty() && self.views.iter().all(|v| self.lay(v.id) == Lay::Apart);
        own.then(|| Self::propose_apart(all, wish)).flatten().unwrap_or_else(|| Self::propose(all, wish))
    }
    /// Whether the parts list is short enough to stand above the title block of this sheet.
    pub fn list_fits(&self, all: &Solids) -> bool { let n = Self::rows(all).len(); n <= LISTED && n <= self.list_room() }
    /// The parts list on sheets of its own.
    pub fn propose_list(all: &Solids, wish: &Wish) -> Vec<Sheet> {
        let page = Sheet { third: wish.third, ..wish.sheet(Paper::of(wish.unit)[0], true) };
        (1..=page.list_pages(all)).map(|list| Sheet { list, ..page.clone() }).collect()
    }
    /// A sheet with everything pulled apart, so large that the numbers of all parts have room around it.
    pub fn propose_apart(all: &Solids, wish: &Wish) -> Option<Sheet> {
        let n = Self::rows(all).len();
        if !all.opens() { return None; }
        let far = all.at(Lay::Apart);
        // from the front, the right and above, unless from another corner more parts are seen
        let mut iso = Look::iso();
        let mut most = far.fronts(&iso).len();
        for turn in [1, 3, 2] {
            if most >= n { break; }
            let l = (0..turn).fold(Look::iso(), |l, _| { let f = |v: Vec3| Vec3::new(-v.y, v.x, v.z); Look { right: f(l.right), up: f(l.up), to: f(l.to) } });
            let k = far.fronts(&l).len();
            if k > most { (most, iso) = (k, l); }
        }
        let b = far.view(&iso, crate::solids::How { hidden: false, crumb: 0.0 }).bounds?;
        let listed = n <= LISTED;
        let papers: Vec<Paper> = wish.papers();
        let mut found = None;
        // as sheets are filed, and the other way round before a larger one is taken
        for (p, up) in papers.into_iter().flat_map(|p| wish.upright.map_or(vec![p.least(), !p.least()], |u| vec![u]).into_iter().map(move |u| (p, u))) {
            let s = wish.sheet(p, up);
            let (r, block) = (s.inner(), s.block());
            let low = r.max.y - block.min.y + if listed { 7.0 * (n + 1) as f64 } else { 0.0 };
            // above the title block or left of it, whichever makes it larger
            let ways = [Rect::new(r.min.x, r.min.y, r.w(), r.h() - low), Rect::new(r.min.x, r.min.y, (block.min.x - r.min.x).min(r.w() - 180.0), r.h())];
            let fits = |a: &Rect| ((a.w() - 2.0 * AROUND) / b.w().max(1e-9)).min((a.h() - 2.0 * AROUND) / b.h().max(1e-9));
            let Some(on) = ways.into_iter().max_by(|x, y| fits(x).total_cmp(&fits(y))) else { continue };
            let k = wish.scale.unwrap_or_else(|| plain(fits(&on).max(1e-5)));
            let room = 2.0 * (b.w() + b.h()) * k + 112.0;
            let good = fits(&on) > 0.0 && room >= 13.0 * 1.25 * n as f64 && b.w().max(b.h()) * k >= 110.0;
            if fits(&on) > 0.0 || found.is_none() { found = Some((p, up, k, on)); }
            if good { break; }
        }
        let (paper, up, scale, on) = found?;
        let mut s = Sheet { third: wish.third, scale, parts: listed, ..wish.sheet(paper, up) };
        let off = (iso.at(far.bounds().center()) - b.mid()) * scale;
        let id = s.add(What::From(iso), on.mid() + Vec2::new(off.x, -off.y));
        if let Some(v) = s.view_mut(id) { (v.apart, v.shade, v.numbers, v.smooth, v.hidden, v.marks) = (true, true, true, false, false, false); }
        Some(s)
    }

    /// A sheet with what a bent part is cut from: laid flat, with its bending lines, its size, and a table of the bends.
    pub fn propose_flat(all: &Solids, wish: &Wish) -> Option<Sheet> {
        if !all.unfolds() { return None; }
        let b = all.at(Lay::Flat).view(&Look::ABOVE, crate::solids::How { hidden: false, crumb: 0.0 }).bounds?;
        let papers: Vec<Paper> = wish.papers();
        let mut found: Option<(usize, Sheet)> = None;
        for (p, up) in papers.into_iter().flat_map(|p| wish.upright.map_or(vec![p.least(), !p.least()], |u| vec![u]).into_iter().map(move |u| (p, u))) {
            let s = wish.sheet(p, up);
            let (r, block) = (s.inner(), s.block());
            // above the title block or left of it, whichever makes it larger
            let ways = [Vec2::new(r.w(), block.min.y - r.min.y), Vec2::new(block.min.x - r.min.x, r.h())];
            let fits = ways.map(|a| ((a.x - 2.0 * AROUND) / b.w().max(1e-9)).min((a.y - 2.0 * AROUND) / b.h().max(1e-9))).into_iter().fold(1e-5, f64::max);
            let scales: Vec<f64> = wish.scale.map_or_else(|| SCALES.into_iter().filter(|k| *k <= fits * (1.0 + 1e-9)).take(2).collect(), |k| vec![k]);
            for scale in scales {
                // rather on larger paper than too small to read
                if found.is_some() && b.w().max(b.h()) * scale < 90.0 && scale < 1.0 { continue; }
                let mut s = Sheet { third: wish.third, scale, ..s.clone() };
                let Ok((_, room)) = s.put_flat(all) else { return None };
                let d = s.draw(all);
                let bad = usize::from(!room) * 100 + d.sizes.iter().filter(|q| q.tight).count() + 10 * d.troubles.len() + 5 * usize::from(b.w().max(b.h()) * scale < 90.0 && scale < 1.0);
                if found.as_ref().is_none_or(|f| bad < f.0) { found = Some((bad, s)); }
                if bad == 0 { return found.map(|f| f.1); }
            }
        }
        found.map(|f| f.1)
    }

    /// A drawing with everything a workshop needs to make the part: views, a section if something is hidden inside, and all sizes.
    /// Of several bodies it shows the whole, with numbers and a list of the parts.
    pub fn propose(all: &Solids, wish: &Wish) -> Sheet {
        let mut sheet = wish.sheet(wish.paper.unwrap_or(Paper::of(wish.unit)[1]), wish.upright.unwrap_or(false));
        sheet.third = wish.third;
        if all.bounds().is_empty() { return sheet; }
        let v = Vec2::new;
        let (main, plans, space) = if let [s] = &all.all[..] {
            let f = all.features(0);
            let axes = axes(s, f);
            match f.turned {
                Some((_, d)) => {
                    // a part from a lathe lies on its side; what one sees along its axis stands beside it, if there is anything to see
                    let round = f.holes.iter().any(|h| h.axis.cross(d).norm() < 1e-6);
                    let more = round || !f.slots.is_empty() || f.holes.iter().any(|h| h.axis.cross(d).norm() > 1e-6) || s.faces.iter().any(|k| matches!(k.sits, Sits::Plane { n, .. } if n.cross(d).norm() > 1e-6));
                    let end = Look::new(d, if d.cross(Vec3::Z).norm() < 1e-6 { Vec3::Y } else { Vec3::Z }).unwrap_or(Look::ABOVE);
                    let from = v(if wish.third { -1.0 } else { 1.0 }, 0.0);
                    if more { let cut = around(s, f, &end, from).or_else(|| cutting(&inside(s, f, &end, from), from)); (end, vec![Plan { what: cut, from }], axes) } else { (end.beside(v(-1.0, 0.0)), vec![], axes) }
                }
                None => {
                    let main = main_look(s, f, axes);
                    // which other sides have something that is only seen from there
                    let mut sides: Vec<(Vec2, f64)> = vec![];
                    let mut need = |d: Vec3, w: f64, both: bool| {
                        let p = v(d.dot(main.right), d.dot(main.up));
                        // what is slanted gets a view of its own
                        if p.norm() < 0.999 || p.x.abs().min(p.y.abs()) > 1e-6 { return; }
                        let mut q = if p.x.abs() > 0.5 { v(p.x.signum(), 0.0) } else { v(0.0, p.y.signum()) };
                        // what looks the same from both ends is shown where it stands upright, and at the right side of the sheet
                        if both { q = if q.x != 0.0 { v(if wish.third { 1.0 } else { -1.0 }, 0.0) } else if nice(&main, -q, axes[2]) > nice(&main, q, axes[2]) + 1e-6 { -q } else { q }; }
                        match sides.iter_mut().find(|x| x.0 == q || (both && x.0 == -q)) { Some(x) => x.1 += w, None => sides.push((q, w)) }
                    };
                    for h in &f.holes { need(h.axis, 2.0, h.through); }
                    for t in &f.slots { need(t.axis, 2.0, t.through); }
                    for r in &f.rounds { if !matches!(f.walls[r.wall].sits, Sits::Torus { .. }) { need(f.walls[r.wall].axis, 1.0, true); } }
                    // the same side is not shown from both ends for something that goes through
                    let size = extent(all, &main);
                    let base = if size.x >= size.y { if nice(&main, v(0.0, 1.0), axes[2]) > nice(&main, v(0.0, -1.0), axes[2]) { v(0.0, 1.0) } else { v(0.0, -1.0) } } else { v(if wish.third { 1.0 } else { -1.0 }, 0.0) };
                    let cut = |from: Vec2| cutting(&inside(s, f, &main, from), from);
                    let mut plans: Vec<Plan> = vec![];
                    let c = cut(base);
                    if c.is_some() { plans.push(Plan { what: c, from: base }); } else if sides.is_empty() { plans.push(Plan { what: None, from: base }); }
                    for (q, _) in sides { if !plans.iter().any(|p| p.what.is_none() && p.from == q) { plans.push(Plan { what: None, from: q }); } }
                    plans.truncate(4);
                    (main, plans, axes)
                }
            }
        } else {
            let space = [Vec3::X, Vec3::Y, Vec3::Z];
            // an assembly is cut open where most of it is seen: along the line that runs through the most holes and shafts
            let best = [(Look::ABOVE, v(0.0, -1.0)), (Look::FRONT, v(0.0, 1.0)), (Look::RIGHT, v(-1.0, 0.0)), (Look::ABOVE, v(1.0, 0.0)), (Look::FRONT, v(1.0, 0.0))].into_iter().filter_map(|(l, from)| {
                let list = within(all, &l, from);
                let cut = cutting(&list, from)?;
                let y = cut.through.first().and_then(|p| all.find(&p.at)).map(|f| l.at(all.middle(f)).dot(from))?;
                Some((list.iter().filter(|i| (i.at.dot(from) - y).abs() <= i.slack.max(1e-6)).map(|i| i.weight).sum::<f64>(), l, from, cut))
            }).fold(None, |a: Option<(f64, Look, Vec2, Cutting)>, b| if a.as_ref().is_none_or(|a| b.0 > a.0 * 1.2) { Some(b) } else { a });
            match best {
                Some((_, l, from, cut)) => (l, vec![Plan { what: Some(cut), from }], space),
                // else from the front, from above, and from the side
                None => (Look::FRONT, vec![Plan { what: None, from: v(0.0, 1.0) }, Plan { what: None, from: v(1.0, 0.0) }], space),
            }
        };
        let many = all.len() > 1;
        let iso = turned_to(space, &Look::iso());
        let looks: Vec<Look> = plans.iter().map(|p| main.beside(p.from)).collect();
        let mut sizes: Vec<Vec2> = std::iter::once(&main).chain(&looks).map(|l| extent(all, l)).collect();
        let sides: Vec<Vec2> = plans.iter().map(|p| if wish.third { p.from } else { -p.from }).collect();

        // the largest usual scale at which the views fit on the smallest sheet
        let longest = sizes.iter().map(|s| s.x.max(s.y)).fold(1e-9, f64::max);
        let mut start = usual(190.0 / longest).max(1e-5);
        let long = if many || wish.scale.is_some() { None } else { long_one(all, &main, start) };
        if let Some(l) = &long {
            start = l.scale;
            if l.up { sizes[0].y = l.size; } else { sizes[0].x = l.size; }
            for (z, p) in sizes[1..].iter_mut().zip(&plans) { if l.up && p.from.y.abs() < 1e-9 { z.y = l.size; } else if !l.up && p.from.x.abs() < 1e-9 { z.x = l.size; } }
        }
        let from = SCALES.iter().position(|s| *s <= start).unwrap_or(0);
        let count = Self::rows(all).len();
        let listed = many && count <= LISTED;
        let rows = if listed { count as f64 * 7.0 + 7.0 } else { 0.0 };
        let mut ways: Vec<(Paper, bool, f64, Vec<Vec2>)> = vec![];
        let papers: Vec<Paper> = wish.papers();
        for papers in [papers.iter().copied().filter(|p| *p <= p.kind()[1] || papers.len() == 1).collect::<Vec<_>>(), papers.clone()] {
            for step in 0..SCALES.len() {
                let Some(scale) = wish.scale.or_else(|| SCALES.get(from + step).copied()) else { break };
                for p in &papers {
                    for up in wish.upright.map_or(vec![false, true], |u| vec![u]) {
                        // small sheets stand, large ones lie, as they are filed
                        if wish.upright.is_none() && wish.paper.is_none() && up != p.least() { continue; }
                        if let Some(at) = spread_out(&wish.sheet(*p, up), &sizes, &sides, scale, rows) { ways.push((*p, up, scale, at)); }
                    }
                }
                if wish.scale.is_some() || (step >= 2 && wish.paper.is_none()) { break; }
            }
            if !ways.is_empty() { break; }
        }
        if ways.is_empty() { let p = papers.last().copied().unwrap_or_default(); let up = wish.upright.unwrap_or(false); let s = wish.scale.unwrap_or(start); ways.push((p, up, s, squeeze(p.size(up), &sizes, &sides, s))); }
        // the first one on which every size finds a free place
        let mut best: Option<(usize, Sheet)> = None;
        let filled = |(paper, upright, scale, at): (Paper, bool, f64, Vec<Vec2>)| {
            let mut s = sheet.clone();
            (s.paper, s.upright, s.scale, s.parts) = (paper, upright, scale, many);
            let lost = s.fill(all, main, &plans, &at, long.is_some());
            s.parts = listed;
            (s.draw(all).sizes.iter().filter(|q| q.tight).count() + 5 * lost, s)
        };
        for w in ways.iter().take(4) {
            let (tight, s) = filled(w.clone());
            if best.as_ref().is_none_or(|b| tight < b.0) { best = Some((tight, s)); }
            if tight == 0 { break; }
        }
        let Some((_, mut sheet)) = best else { return sheet };
        if wish.flat || sheet.picture(all, iso) { return sheet; }
        // no room for the picture of the whole: a little smaller there may be
        for w in ways.iter().filter(|w| w.0 == sheet.paper && w.2 < sheet.scale).take(2) {
            let (tight, mut s) = filled(w.clone());
            if tight == 0 && s.picture(all, iso) { return s; }
        }
        sheet
    }

    /// The views in their places with all sizes the part needs.
    /// Tells for how many views there was no room.
    fn fill(&mut self, all: &Solids, main: Look, plans: &[Plan], at: &[Vec2], long: bool) -> usize {
        let first = self.add(What::From(main), at[0]);
        for (p, at) in plans.iter().zip(&at[1..]) {
            self.add(match &p.what { Some(cut) => What::Section { of: first, from: p.from, cut: cut.clone() }, None => What::Beside { of: first, from: p.from, onto: None } }, *at);
        }
        let numbered = Self::rows(all).len() <= NUMBERED;
        // a section explains what is inside, so that the other views stay clean
        if self.views.iter().any(|v| matches!(v.what, What::Section { .. })) { for v in &mut self.views { v.hidden = false; } }
        if self.parts { for v in &mut self.views { v.hidden = false; v.numbers = numbered && (v.id == first || matches!(v.what, What::Section { .. })); } }
        if self.parts && numbered { self.number_rest(all); }
        // where nothing can be left out at this scale all of it is shown
        if long { let _ = self.shorten(all, first); }
        let mut lost = 0;
        if let [s] = &all.all[..] {
            let f = all.features(0);
            for (n, r) in crate::needs::slanted(s, f, axes(s, f)).into_iter().take(3) {
                if self.stands(all).iter().any(|v| v.look.to.cross(n).norm() < 1e-6) { continue; }
                if let Ok((_, room)) = self.straight(all, first, &r, true) { lost += usize::from(!room); }
            }
        }
        for _ in 0..3 {
            let l = self.missing(all);
            let mut any = false;
            for k in &l { any |= self.cure(k).is_some(); }
            if !any { break; }
        }
        // what no line shows cannot be told: then hidden lines are needed after all
        if !self.parts && self.missing(all).iter().any(|l| l.fix.is_none()) && self.views.iter().any(|v| !v.hidden) {
            for v in &mut self.views { if !matches!(v.what, What::Section { .. }) { v.hidden = true; } }
            for k in self.missing(all) { self.cure(&k); }
        }
        self.arrange(all, Arrange::All);
        lost
    }

    /// Parts that no view with numbers shows get theirs in the view that shows most of them. No part has its number twice.
    pub fn number_rest(&mut self, all: &Solids) {
        let stands = self.stands(all);
        let shows: Vec<(ViewId, Vec<usize>)> = stands.iter().filter_map(|s| Some((self.views.get(s.no)?.id, self.spots_of(all, s).into_iter().map(|p| p.0).collect()))).collect();
        let mut left: Vec<usize> = (0..Self::rows(all).len()).filter(|n| !shows.iter().any(|(v, l)| self.view(*v).is_some_and(|v| v.numbers) && l.contains(n))).collect();
        while !left.is_empty() {
            let new = |l: &[usize]| l.iter().filter(|n| left.contains(n)).count();
            // the first of those that show as many
            let Some((v, l)) = shows.iter().rev().max_by_key(|x| new(&x.1)).filter(|x| new(&x.1) > 0) else { return };
            left.retain(|n| !l.contains(n));
            if let Some(v) = self.view_mut(*v) { v.numbers = true; }
        }
    }

    /// The whole part in a corner that is free, seen from the front, the right and above, half as large. Where there is no such corner all
    /// other views move together to one side first.
    /// Says whether it is there.
    fn picture(&mut self, all: &Solids, iso: Look) -> bool {
        let scale = self.scale;
        let Some(first) = SCALES.iter().position(|s| *s <= 0.5 * scale * (1.0 + 1e-9)) else { return false };
        let Some(b) = all.view(&iso, crate::solids::How { hidden: false, crumb: 0.0 }).bounds else { return false };
        let [views, rest] = self.taken(all);
        let on = views.iter().fold(Rect::EMPTY, |a, r| a.with(r));
        let inner = self.inner().grown(-8.0);
        // as far as they may go down and to the right, with the title block and the tables there
        let low = rest.iter().filter(|r| r.min.x < on.max.x + 8.0 && r.max.x > on.min.x - 8.0).map(|r| r.min.y - 8.0).fold(inner.max.y, f64::min);
        let right = rest.iter().filter(|r| r.min.y < on.max.y + 8.0).map(|r| r.min.x - 8.0).fold(inner.max.x, f64::min);
        let ways = [Vec2::new(0.0, (low - on.max.y).max(0.0)), Vec2::new(0.0, (inner.min.y - on.min.y).min(0.0)), Vec2::new((right - on.max.x).max(0.0), 0.0), Vec2::new((inner.min.x - on.min.x).min(0.0), 0.0)];
        let taken = [&views, &rest].map(|l| Squares::new(self.size(), l));
        let still = Vec2::ZERO;
        // no further than it has to be
        let mut moves = std::iter::once(still).chain(ways.into_iter().flat_map(|d| [0.4, 0.7, 1.0].map(|k| d * k)).filter(|d| d.norm() >= 4.0));
        let found = moves.find_map(|d| Some((d, self.corner(&b, &[SCALES[first]], &taken, d)?))).or_else(|| Some((still, self.corner(&b, &SCALES[first..], &taken, still)?)));
        let Some((d, (scale, r))) = found else { return false };
        for v in &mut self.views { v.at = v.at + d; }
        let off = (iso.at(all.bounds().center()) - b.mid()) * scale;
        let id = self.add(What::From(iso), r.mid() + Vec2::new(off.x, -off.y));
        if let Some(v) = self.view_mut(id) { v.scale = Some(scale); v.shade = true; v.smooth = false; }
        true
    }

    /// The boxes around everything on the sheet: first what belongs to the views, then the title block and the tables.
    fn taken(&self, all: &Solids) -> [Vec<Rect>; 2] {
        let d = self.draw(all);
        let inner = self.inner();
        let (table, view): (Vec<Rect>, Vec<Rect>) = { let (t, v): (Vec<_>, Vec<_>) = d.items.iter().partition(|i| i.layer == crate::drawing::Layer::Frame); (t.into_iter().map(|i| i.bounds()).collect(), v.into_iter().map(|i| i.bounds()).collect()) };
        // also the empty middle of a view belongs to it: a plain plate is nothing but a rim
        let view = view.into_iter().chain(d.views.iter().map(|v| v.on)).collect();
        [view, table.into_iter().filter(|r| r.min.y > inner.min.y + 1.0 && inner.grown(-1.0).has(r.mid())).chain(self.blocks()).collect()]
    }

    /// The first corner that is free for something as large as `b`, at the largest of some scales, when all views move by `d`.
    fn corner(&self, b: &Rect, scales: &[f64], taken: &[Squares; 2], d: Vec2) -> Option<(f64, Rect)> {
        let inner = self.inner().grown(-6.0);
        // its scale stands below it
        let low = 12.0 * self.k();
        for s in scales {
            let (w, h) = (b.w() * s, b.h() * s);
            if w.max(h) < 26.0 { return None; }
            if w > 0.45 * inner.w() || h > 0.5 * inner.h() { continue; }
            // from the upper right corner on, along the right side first
            let (nx, ny) = (((inner.w() - w) / 8.0).max(0.0) as usize, ((inner.h() - h - low) / 8.0).max(0.0) as usize);
            for i in 0..=nx { for j in 0..=ny {
                let r = Rect::new(inner.max.x - w - 8.0 * i as f64, inner.min.y + 8.0 * j as f64, w, h);
                let whole = Rect::new(r.min.x, r.min.y, w, h + low).grown(5.0);
                if r.min.x >= inner.min.x && r.max.y + low <= inner.max.y && taken[0].free(&whole.moved(-d)) && taken[1].free(&whole) { return Some((*s, r)); }
            } }
        }
        None
    }
}

/// Which small squares of a sheet are taken, summed up from its upper left corner on: so asking about a box costs the same however much
/// there is on the sheet.
struct Squares { nx: usize, ny: usize, sum: Vec<i32> }

impl Squares {
    const SIDE: f64 = 2.0;
    fn new(size: Vec2, taken: &[Rect]) -> Self {
        let n = |v: f64| (v / Self::SIDE).ceil().clamp(1.0, 4000.0) as usize;
        let mut s = Self { nx: n(size.x), ny: n(size.y), sum: vec![] };
        let mut l = vec![0; (s.nx + 1) * (s.ny + 1)];
        for r in taken { let [a, b, c, d] = s.corners(r); l[a] += 1; l[b] -= 1; l[c] -= 1; l[d] += 1; }
        // once over the borders of the boxes: how many of them lie on a square; and over that again: how many squares are taken
        s.add_up(&mut l);
        for v in &mut l { *v = i32::from(*v > 0); }
        s.add_up(&mut l);
        // from here on a sum ends before its square
        s.sum = vec![0; l.len()];
        for y in 0..s.ny { for x in 0..s.nx { s.sum[(y + 1) * (s.nx + 1) + x + 1] = l[y * (s.nx + 1) + x]; } }
        s
    }
    fn add_up(&self, l: &mut [i32]) {
        let w = self.nx + 1;
        for i in 0..l.len() { if i % w > 0 { l[i] += l[i - 1]; } }
        for i in w..l.len() { l[i] += l[i - w]; }
    }
    /// Where a box begins and where it is over, as places in the sums: upper left, upper right, lower left, lower right.
    fn corners(&self, r: &Rect) -> [usize; 4] {
        let f = |v: f64, n: usize| (v / Self::SIDE).floor().clamp(0.0, n as f64) as usize;
        let (x0, x1, y0, y1) = (f(r.min.x, self.nx), f(r.max.x + Self::SIDE, self.nx), f(r.min.y, self.ny), f(r.max.y + Self::SIDE, self.ny));
        [(x0, y0), (x1, y0), (x0, y1), (x1, y1)].map(|(x, y)| y * (self.nx + 1) + x)
    }
    /// Whether nothing is in a box.
    fn free(&self, r: &Rect) -> bool { let [a, b, c, d] = self.corners(r).map(|i| self.sum[i]); a + d == b + c }
}

/// How much room the numbers take around a view that is pulled apart.
const AROUND: f64 = 28.0;
/// The next smaller scale that is written with whole numbers. A picture needs no scale of the standard, but size.
fn plain(s: f64) -> f64 {
    if s >= 1.0 { return s.floor(); }
    let n = 1.0 / s;
    let step = 10f64.powf((n.log10() - 1.0).floor().max(0.0));
    1.0 / ((n / step - 1e-9).ceil() * step)
}

/// How much room there is between views, and between them and the frame, for the sizes.
const ROOM: f64 = 34.0;
const EDGE: f64 = 27.0;

/// Where the views go on a sheet: the first one in the middle and the others at their sides. Nothing if they do not fit.
fn spread_out(sheet: &Sheet, sizes: &[Vec2], sides: &[Vec2], scale: f64, rows: f64) -> Option<Vec<Vec2>> {
    let (inner, block, blocks) = (sheet.inner(), sheet.block(), sheet.blocks());
    let main = sizes[0] * scale;
    // how far everything reaches from the middle of the first view
    let (mut lo, mut hi) = (main * -0.5, main * 0.5);
    let mut off = vec![Vec2::ZERO];
    for (s, d) in sizes[1..].iter().zip(sides) {
        let d = Vec2::new(d.x, -d.y);
        let s = *s * scale;
        let base = Vec2::new(d.x * (0.5 * (main.x + s.x) + ROOM), d.y * (0.5 * (main.y + s.y) + ROOM));
        // two views at one side stand behind each other
        let mut at = base;
        for (o, t) in off.iter().zip(sizes).skip(1) { let t = *t * scale; if (at.x - o.x).abs() < 0.5 * (s.x + t.x) + 5.0 && (at.y - o.y).abs() < 0.5 * (s.y + t.y) + 5.0 { at = *o + Vec2::new(d.x * (0.5 * (t.x + s.x) + ROOM), d.y * (0.5 * (t.y + s.y) + ROOM)); } }
        lo = lo.min(at - s * 0.5);
        hi = hi.max(at + s * 0.5);
        off.push(at);
    }
    let need = hi - lo + Vec2::new(2.0 * EDGE, 2.0 * EDGE - 6.0);
    let low = inner.max.y - block.min.y + rows + 4.0;
    // on a frame somebody drew other things may stand anywhere
    let free = |a: &Rect| sheet.page().is_none() || { let mid = a.mid() - (lo + hi) * 0.5; off.iter().zip(sizes).all(|(o, s)| { let r = Rect::of([mid + *o - *s * (0.5 * scale), mid + *o + *s * (0.5 * scale)]).grown(8.0); !blocks.iter().any(|b| b.meets(&r)) }) };
    // above the title block, or left of it
    let above = Rect::new(inner.min.x, inner.min.y, inner.w(), inner.h() - low);
    let left = Rect::new(inner.min.x, inner.min.y, (block.min.x - inner.min.x).min(inner.w() - 180.0), inner.h());
    let area = [above, left].into_iter().find(|a| need.x <= a.w() && need.y <= a.h() && free(a));
    let area = area.or_else(|| {
        // only the first views reach down beside the block
        let r = Rect::new(inner.min.x, inner.min.y, inner.w(), inner.h());
        (need.x <= r.w() && need.y <= r.h() && free(&r) && {
            let mid = r.mid() - (lo + hi) * 0.5;
            let block = Rect::new(r.max.x - 180.0, r.max.y - low, 180.0, low);
            off.iter().zip(sizes).all(|(o, s)| !Rect::of([mid + *o - *s * (0.5 * scale), mid + *o + *s * (0.5 * scale)]).grown(20.0).meets(&block))
        }).then_some(r)
    })?;
    let mid = area.mid() - (lo + hi) * 0.5;
    Some(off.into_iter().map(|o| mid + o).collect())
}

/// The same without asking whether it fits.
fn squeeze(paper: Vec2, sizes: &[Vec2], sides: &[Vec2], scale: f64) -> Vec<Vec2> {
    let main = sizes[0] * scale;
    let mid = Vec2::new(0.5 * paper.x, 0.45 * paper.y);
    std::iter::once(mid).chain(sizes[1..].iter().zip(sides).map(|(s, d)| { let s = *s * scale; mid + Vec2::new(d.x * (0.5 * (main.x + s.x) + ROOM), -d.y * (0.5 * (main.y + s.y) + ROOM)) })).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::Rnd;

    #[test]
    fn a_free_corner_is_found_the_quick_way_too() {
        let mut rnd = Rnd(5);
        let size = Vec2::new(210.0, 297.0);
        let mut free = 0;
        for n in [0, 1, 3, 12] { for _ in 0..30 {
            // some of them reach out of the sheet or lie wholly outside of it
            let mut a_box = |most: f64| Rect::new(rnd.between(-60.0, 230.0), rnd.between(-60.0, 320.0), rnd.between(0.0, most), rnd.between(0.0, most));
            let taken: Vec<Rect> = (0..n).map(|_| a_box(70.0)).collect();
            let s = Squares::new(size, &taken);
            let sheet = Rect::of([Vec2::ZERO, size]);
            for _ in 0..40 {
                let q = a_box(50.0);
                // boxes that share a square count as touching, so only what is clearly free or clearly taken has to agree
                let on = |d: f64| taken.iter().any(|t| { let (t, q) = (t.grown(d), q.grown(d)); t.meets(&q) && Rect { min: t.min.max(q.min), max: t.max.min(q.max) }.meets(&sheet) });
                if on(0.0) { assert!(!s.free(&q), "{q:?}"); }
                if !on(Squares::SIDE) { assert!(s.free(&q), "{q:?}"); free += 1; }
            }
        } }
        assert!(free > 1000, "{free}");
    }
}
