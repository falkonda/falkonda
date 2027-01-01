//! What each step shows and says: from where it is looked at, how far the new parts stand out, their arrows, and the words beside them.
use crate::art::{Eye, Over, Picture, Rgb, Thing, arrow, draw, seen};
use crate::plan::{Chapter, Put, Way, World};
use kern_math::{Aabb3, Transform, Vec3};
use rayon::prelude::*;
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub const PAPER: Rgb = [255, 255, 255];
pub const OLD: Rgb = [247, 248, 250];
const LINE: Rgb = [30, 34, 40];
const DARK: Rgb = [24, 28, 34];
/// What is new in a step: the part first, then what holds it.
pub const NEW: [Rgb; 6] = [[250, 173, 48], [70, 141, 238], [62, 178, 107], [201, 98, 214], [236, 98, 80], [90, 188, 202]];

/// What is said about equal parts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Kind { pub name: String, /** Such as "Hex key 4 mm". */ pub tool: Option<String>, pub material: String, /** What it is made of, if it comes put together. */ pub ready: Vec<String> }
/// What somebody chose for a step.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Own { pub title: String, pub note: String, /** Turned and lifted by so much, in degrees. */ pub view: Option<(f64, f64)> }

/// Everything it takes to tell how something goes together.
pub struct Story<'a> { pub title: String, pub w: &'a World, pub chapters: &'a [Chapter], pub ways: &'a [Vec<Vec<Way>>], pub kinds: &'a HashMap<u64, Kind>, /** By chapter and step. */ pub own: &'a HashMap<(usize, usize), Own>, /** What is led through it once all parts are there: cables, hoses. */ pub lines: &'a [String] }

/// One line of what is needed for a step, or of the list of all parts.
#[derive(Clone, Debug, PartialEq)]
pub struct Row { pub no: usize, pub count: usize, pub name: String, pub tool: Option<String>, pub colour: Rgb, /** Which one is drawn for it. */ pub put: Put, pub material: String }
/// A step, ready to be looked at.
#[derive(Clone, Debug)]
pub struct Page { pub chapter: usize, pub step: usize, pub no: usize, pub title: String, pub words: Vec<String>, pub rows: Vec<Row>, /** It lies the other way up than before. */ pub turn: bool, pub eye: Eye, /** How high its drawing is, for [`BIG`] width. */ pub high: usize, /** The way it is looked at, turned and lifted. */ pub view: (f64, f64), /** Only a part of the whole is in the picture. */ pub near: bool }
/// Something that is built on its own, and how often.
#[derive(Clone, Debug)]
pub struct Part { pub chapter: usize, /** All that are built just like it, itself too. */ pub alike: Vec<usize>, pub name: String, pub times: usize, pub pages: Vec<Page> }

/// A thing of a step on its way in.
#[derive(Clone, Debug)]
pub struct Moving { pub put: usize, pub unit: usize, pub by: Vec3, pub colour: usize }
/// What stands in a step, what comes in, and how far away it begins.
#[derive(Clone, Debug, Default)]
pub struct Scene { pub there: Vec<usize>, pub new: Vec<Moving>, /** For each thing that is put in its way as it is shown. */ pub ways: Vec<Way>, /** So much air is between it and what it goes to. */ pub gaps: Vec<f64>, pub size: f64 }

fn moved(b: &Aabb3, v: Vec3) -> Aabb3 { Aabb3 { min: b.min + v, max: b.max + v } }
/// The six ways in words, seen from the front.
fn from_where(d: Vec3) -> &'static str { let a = [d.x.abs(), d.y.abs(), d.z.abs()]; if a[2] >= a[0] && a[2] >= a[1] { if d.z > 0.0 { "from above" } else { "from below" } } else if a[0] >= a[1] { if d.x > 0.0 { "from the right" } else { "from the left" } } else if d.y > 0.0 { "from behind" } else { "from the front" } }

/// From where a step may be looked at: turned and lifted, in degrees.
const SIDES: [(f64, f64); 8] = [(-35.0, 28.0), (35.0, 28.0), (145.0, 28.0), (-145.0, 28.0), (-35.0, -28.0), (35.0, -28.0), (145.0, -28.0), (-145.0, -28.0)];

impl Story<'_> {
    pub fn units(&self, p: Put) -> Vec<usize> { World::units_of(self.chapters, p) }
    pub fn box_of(&self, l: &[usize]) -> Aabb3 { l.iter().fold(Aabb3::EMPTY, |b, u| b.union(self.w.boxes[*u])) }
    pub fn key(&self, p: Put) -> u64 { match p { Put::Unit(u) => self.w.units[u].key, Put::Chapter(c) => self.sign(c) } }
    /// The same for two chapters that are built the same way from the same parts.
    fn sign(&self, c: usize) -> u64 { self.chapters[c].steps.iter().fold(0x9e37_79b9_7f4a_7c15, |h, s| { let mut k: Vec<u64> = s.puts.iter().map(|p| self.key(*p)).collect(); k.sort_unstable(); k.iter().fold(h ^ 0x51, |h, k| (h ^ k).wrapping_mul(0x100_0000_01b3).rotate_left(17)) }) }
    pub fn name(&self, p: Put) -> String { match p { Put::Unit(u) => self.kinds.get(&self.w.units[u].key).map_or_else(|| self.w.units[u].name.clone(), |k| k.name.clone()), Put::Chapter(c) => self.chapters[c].name.clone() } }
    fn is_fix(&self, p: Put) -> bool { matches!(p, Put::Unit(u) if self.w.units[u].fix) }

    /// What is on the table when a step begins, and how the new parts stand around it.
    pub fn scene(&self, c: usize, s: usize) -> Scene {
        let ch = &self.chapters[c];
        let there: Vec<usize> = ch.steps[..s].iter().flat_map(|s| &s.puts).flat_map(|p| self.units(*p)).collect();
        let step = &ch.steps[s];
        let all = self.box_of(&there.iter().copied().chain(step.puts.iter().flat_map(|p| self.units(*p))).collect::<Vec<_>>());
        let size = if all.is_empty() { 1.0 } else { all.size().norm().max(1.0) };
        let mut out = Scene { there, size, ..Scene::default() };
        let mut colours: Vec<u64> = vec![];
        // the part itself keeps the first colour, whatever is put in first
        for f in [false, true] { for p in step.puts.iter().filter(|p| self.is_fix(**p) == f) { let k = self.key(*p); if !colours.contains(&k) { colours.push(k); } } }
        let mut stand: Vec<(Aabb3, Vec3)> = vec![];
        for (i, p) in step.puts.iter().enumerate() {
            let units = self.units(*p);
            let own = self.box_of(&units);
            let mut way = self.ways.get(c).and_then(|w| w.get(s)).and_then(|w| w.get(i)).cloned().unwrap_or_default();
            // small things need less room to be told apart from what they go into
            let air = (size * 0.075).min(3.0 * if own.is_empty() { size } else { own.size().norm() }).max(size * 0.03);
            let mut gap = 0.0;
            if let Some(d) = way.last().normalized() {
                let before: Vec3 = way.legs[..way.legs.len() - 1].iter().fold(Vec3::ZERO, |s, l| s + *l);
                let at = moved(&own, before);
                let to_there = out.there.iter().map(|o| crate::plan::clear(&at, &self.w.boxes[*o], d)).fold(0.0, f64::max);
                // what goes in along the same line stands further out
                let to_new = stand.iter().filter(|q| q.1.dot(d) > 0.99).map(|q| crate::plan::clear(&at, &q.0, d) + air * 0.6).fold(0.0, f64::max);
                let long = (to_there + air).max(to_new);
                gap = (long - to_there).max(0.0);
                if let Some(l) = way.legs.last_mut() { *l = d * long; }
                stand.push((moved(&own, way.all()), d));
            }
            let colour = colours.iter().position(|k| *k == self.key(*p)).unwrap_or(0);
            out.new.extend(units.iter().map(|u| Moving { put: i, unit: *u, by: way.all(), colour }));
            out.ways.push(way);
            out.gaps.push(gap);
        }
        out
    }
    /// These where they belong, each in its colour.
    pub fn lit<'b>(&'b self, units: &[usize], colour: impl Fn(usize) -> Rgb) -> Vec<Thing<'b>> { units.iter().flat_map(|u| { let fill = colour(*u); self.w.units[*u].bodies.iter().map(move |b| Thing { mesh: &b.skin.mesh, place: b.place, fill, line: LINE }) }).collect() }
    /// Everything of a scene with the new parts a part of their way in, from 0 to 1, or already there.
    pub fn things<'b>(&'b self, sc: &Scene, x: impl Fn(usize) -> f64) -> Vec<Thing<'b>> {
        let old = |u: &usize| self.w.units[*u].bodies.iter().map(|b| Thing { mesh: &b.skin.mesh, place: b.place, fill: OLD, line: LINE });
        sc.there.iter().flat_map(old).chain(sc.new.iter().flat_map(|m| { let by = Transform::translation(sc.ways[m.put].at(x(m.put))); self.w.units[m.unit].bodies.iter().map(move |b| Thing { mesh: &b.skin.mesh, place: b.place.then(&by), fill: NEW[m.colour % NEW.len()], line: LINE }) })).collect()
    }
    /// How well one sees what is new and where it goes from each side.
    fn sides(&self, sc: &Scene) -> Vec<((f64, f64), f64)> {
        const SIZE: (usize, usize) = (220, 160);
        let (far, home) = (self.things(sc, |_| 0.0), self.things(sc, |_| 1.0));
        let first = self.old(sc);
        let boxes: Vec<Aabb3> = sc.there.iter().map(|u| self.w.boxes[*u]).chain(sc.new.iter().flat_map(|m| [self.w.boxes[m.unit], moved(&self.w.boxes[m.unit], m.by)])).collect();
        let count = |l: &[u32]| l.iter().filter(|i| **i != u32::MAX && **i as usize >= first).count() as f64;
        SIDES.par_iter().map(|&(yaw, pitch)| {
            let e = Eye::from(yaw, pitch).fit_all(&boxes, SIZE, 0.08);
            let share = |t: &[Thing<'_>]| { let alone = count(&seen_shifted(&t[first..], &e, SIZE, first)); if alone > 0.0 { count(&seen(t, &e, SIZE)) / alone } else { 0.0 } };
            // an arrow that comes straight at the eye tells nothing
            let side = sc.ways.iter().filter_map(|w| w.last().normalized()).map(|d| 1.0 - d.dot(e.w).abs()).fold(1.0, f64::min);
            // where it goes to should look at the eye
            let face = sc.ways.iter().filter_map(|w| w.last().normalized()).map(|d| d.dot(e.w)).fold(1.0, f64::min).max(-0.5);
            ((yaw, pitch), share(&far) + 0.9 * share(&home) + 0.4 * side + 0.35 * face + if pitch > 0.0 { 0.25 } else { 0.0 } + if yaw == -35.0 { 0.05 } else { 0.0 })
        }).collect()
    }
    /// From where one looks, without turning round for little.
    fn look(sides: &[((f64, f64), f64)], last: Option<(f64, f64)>) -> (f64, f64) {
        let mut best = (f64::NEG_INFINITY, SIDES[0]);
        for (v, n) in sides { let n = n + if last == Some(*v) { 0.4 } else if last.is_some_and(|l| l.1 == v.1) { 0.1 } else { 0.0 }; if n > best.0 + 1e-9 { best = (n, *v); } }
        best.1
    }
    fn old(&self, sc: &Scene) -> usize { sc.there.iter().map(|u| self.w.units[*u].bodies.len()).sum() }

    /// All parts once, each with its number: it is the same on every page.
    pub fn list(&self) -> Vec<Row> {
        let mut l: Vec<Row> = vec![];
        let mut at: BTreeMap<u64, usize> = BTreeMap::new();
        for u in self.units(Put::Chapter(self.chapters.len().saturating_sub(1))) {
            let k = self.w.units[u].key;
            if let Some(i) = at.get(&k) { l[*i].count += 1; continue; }
            at.insert(k, l.len());
            l.push(Row { no: l.len() + 1, count: 1, name: self.name(Put::Unit(u)), tool: self.kinds.get(&k).and_then(|k| k.tool.clone()), colour: OLD, put: Put::Unit(u), material: self.kinds.get(&k).map_or(String::new(), |k| k.material.clone()) });
        }
        l
    }
    pub fn tools(&self) -> Vec<String> { self.list().into_iter().filter_map(|r| r.tool).collect::<BTreeSet<_>>().into_iter().collect() }

    /// The whole story, without its pictures: each thing that is built, with its steps.
    pub fn parts(&self) -> Vec<Part> {
        let list = self.list();
        let no: HashMap<u64, usize> = list.iter().map(|r| (self.key(r.put), r.no)).collect();
        let mut out: Vec<Part> = vec![];
        let mut signs: Vec<u64> = vec![];
        let all: Vec<(usize, usize)> = self.chapters.iter().enumerate().flat_map(|(c, ch)| (0..ch.steps.len()).map(move |s| (c, s))).filter(|k| self.own.get(k).is_none_or(|o| o.view.is_none())).collect();
        let sides: HashMap<(usize, usize), Vec<((f64, f64), f64)>> = all.into_par_iter().map(|(c, s)| ((c, s), self.sides(&self.scene(c, s)))).collect();
        let mut n = 0;
        for (c, ch) in self.chapters.iter().enumerate() {
            let sign = self.sign(c);
            // the same thing once more: one makes two of it
            if c + 1 < self.chapters.len() && let Some(i) = signs.iter().position(|s| *s == sign) { out[i].times += 1; out[i].alike.push(c); continue; }
            signs.push(sign);
            let mut last: Option<(f64, f64)> = None;
            let mut pages = vec![];
            for s in 0..ch.steps.len() {
                n += 1;
                let sc = self.scene(c, s);
                let own = self.own.get(&(c, s)).cloned().unwrap_or_default();
                let view = own.view.unwrap_or_else(|| Self::look(sides.get(&(c, s)).map_or(&[], |l| l), last));
                let turn = last.is_some_and(|l| (l.1 > 0.0) != (view.1 > 0.0));
                last = Some(view);
                let mut rows: Vec<Row> = vec![];
                let mut order: Vec<(usize, Put)> = sc.new.iter().map(|m| (m.colour, ch.steps[s].puts[m.put])).collect();
                order.sort_unstable();
                order.dedup();
                for (colour, p) in order {
                    let k = self.key(p);
                    match rows.iter_mut().find(|r| self.key(r.put) == k) { Some(r) => r.count += 1, None => rows.push(Row { no: no.get(&k).copied().unwrap_or(0), count: 1, name: self.name(p), tool: self.kinds.get(&k).and_then(|k| k.tool.clone()), colour: NEW[colour % NEW.len()], put: p, material: String::new() }) }
                }
                let (eye, near, high) = self.frame(&sc, view, BIG);
                let title = if own.title.is_empty() { self.heading(&rows, s) } else { own.title.clone() };
                let mut words = self.say(c, s, &sc, &rows);
                if !self.lines.is_empty() && c + 1 == self.chapters.len() && s + 1 == ch.steps.len() { words.push(format!("Then put in {}. The pictures do not show that.", join(&self.lines.iter().take(6).cloned().collect::<Vec<_>>(), if self.lines.len() > 6 { " and more" } else { "" }))); }
                if !own.note.is_empty() { words.push(own.note.clone()); }
                pages.push(Page { chapter: c, step: s, no: n, title, words, rows, turn, eye, high, view, near });
            }
            out.push(Part { chapter: c, alike: vec![c], name: ch.name.clone(), times: 1, pages });
        }
        out
    }
    fn heading(&self, rows: &[Row], s: usize) -> String {
        let real: Vec<&Row> = rows.iter().filter(|r| !self.is_fix(r.put)).collect();
        // four kinds of screws have no name that anybody would read
        if real.is_empty() && rows.len() > 2 { return format!("{} fasteners", rows.iter().map(|r| r.count).sum::<usize>()); }
        let l = if real.is_empty() { rows.iter().collect() } else { real };
        let names: Vec<String> = l.iter().take(3).map(|r| if r.count > 1 { format!("{} × {}", r.count, r.name) } else { r.name.clone() }).collect();
        let n = join(&names, if l.len() > 3 { " and more" } else { "" });
        if s == 0 { format!("Begin with {n}") } else { n }
    }
    /// What is to be done, in short sentences.
    fn say(&self, c: usize, s: usize, sc: &Scene, rows: &[Row]) -> Vec<String> {
        let puts = &self.chapters[c].steps[s].puts;
        let mut out = vec![];
        let there: BTreeSet<usize> = sc.there.iter().copied().collect();
        for r in rows.iter().filter(|r| !self.is_fix(r.put)) {
            let i: Vec<usize> = (0..puts.len()).filter(|i| self.key(puts[*i]) == self.key(r.put)).collect();
            let ways: BTreeSet<&str> = i.iter().filter_map(|i| sc.ways[*i].last().normalized()).map(from_where).collect();
            if i.iter().all(|i| sc.ways[*i].first) { out.push(format!("Lay {} on the table.", named(r))); continue; }
            // what it touches that is there already, the largest first
            let mut on: BTreeMap<String, f64> = BTreeMap::new();
            for u in i.iter().flat_map(|i| self.units(puts[*i])) { for o in self.w.near[u].intersection(&there).filter(|o| !self.w.units[**o].fix) { let b = self.w.boxes[*o].size(); on.insert(self.name(Put::Unit(*o)), b.x * b.y + b.y * b.z + b.x * b.z); } }
            let mut on: Vec<(String, f64)> = on.into_iter().collect();
            on.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
            let inside = i.iter().flat_map(|i| self.units(puts[*i])).all(|u| { let c = self.w.boxes[u].center(); self.w.near[u].intersection(&there).any(|o| on.first().is_some_and(|n| self.name(Put::Unit(*o)) == n.0) && { let b = self.w.boxes[*o]; (0..3).all(|k| { let g = |v: Vec3| [v.x, v.y, v.z][k]; g(b.min) < g(c) && g(c) < g(b.max) }) }) });
            let to = if on.is_empty() { String::new() } else { format!(" {} {}", if inside { "into" } else { "onto" }, join(&on.iter().take(2).map(|o| o.0.clone()).collect::<Vec<_>>(), "")) };
            let from = if ways.len() == 1 { format!(" {}", ways.iter().next().copied().unwrap_or("")) } else { String::new() };
            let bend = if i.iter().any(|i| sc.ways[*i].legs.len() > 1) { " It goes round a corner: follow the arrows." } else { "" };
            out.push(format!("Put {}{to}{from}.{bend}", named(r)));
        }
        let fix: Vec<&Row> = rows.iter().filter(|r| self.is_fix(r.put)).collect();
        // a nut under a plate is not seen in the drawing, so it is said
        let whence = |r: &Row| { let ways: BTreeSet<&str> = (0..puts.len()).filter(|i| self.key(puts[*i]) == self.key(r.put)).filter_map(|i| sc.ways[i].last().normalized()).map(from_where).collect(); if ways.len() == 1 { format!(" {}", ways.iter().next().copied().unwrap_or("")) } else { String::new() } };
        if !fix.is_empty() {
            let tools: BTreeSet<&String> = fix.iter().filter_map(|r| r.tool.as_ref()).collect();
            let with = if tools.is_empty() { String::new() } else { format!(" Tool: {}.", join(&tools.into_iter().cloned().collect::<Vec<_>>(), "")) };
            out.push(format!("Fasten with {}.{with}", join(&fix.iter().map(|r| format!("{} × {}{}", r.count, r.name, whence(r))).collect::<Vec<_>>(), "")));
        }
        for r in rows { if let Some(k) = self.kinds.get(&self.key(r.put)).filter(|k| !k.ready.is_empty()) { out.push(format!("{} comes put together, because no straight way was found for its parts: {}.", r.name, join(&k.ready, ""))); } }
        for (i, w) in sc.ways.iter().enumerate().filter(|w| !w.1.through.is_empty()) { out.push(format!("Careful: {} cannot get there without going through {}.", self.name(puts[i]), join(&w.through.iter().take(3).map(|u| self.name(Put::Unit(*u))).collect::<Vec<_>>(), ""))); }
        out
    }

    /// Where one looks for the picture. Where little happens on something large only that place is shown.
    fn frame(&self, sc: &Scene, view: (f64, f64), size: (usize, usize)) -> (Eye, bool, usize) {
        let new: Vec<Aabb3> = sc.new.iter().flat_map(|m| [self.w.boxes[m.unit], moved(&self.w.boxes[m.unit], m.by)]).collect();
        let all: Vec<Aabb3> = sc.there.iter().map(|u| self.w.boxes[*u]).chain(new.iter().copied()).collect();
        let whole = Eye::from(view.0, view.1).fit_all(&all, size, 0.07);
        let close = Eye::from(view.0, view.1).fit_all(&new, size, 0.55);
        if close.mm < whole.mm * 0.5 { return (close, true, size.1); }
        // flat things need less paper
        let (lo, hi) = all.iter().filter(|b| !b.is_empty()).flat_map(|b| app_stage::corners(*b)).map(|p| p.dot(whole.v)).fold((f64::INFINITY, f64::NEG_INFINITY), |r, y| (r.0.min(y), r.1.max(y)));
        (whole, false, ((((hi - lo).max(0.0) / whole.mm) * 1.08) as usize + 90).clamp(620, size.1))
    }
    /// The drawing of a step.
    pub fn picture(&self, p: &Page, size: (usize, usize)) -> Picture {
        let sc = self.scene(p.chapter, p.step);
        let e = Eye { mm: p.eye.mm * BIG.0 as f64 / size.0 as f64, ..p.eye };
        draw(&self.things(&sc, |_| 0.0), &e, size, &self.arrows(&sc, &e, size), PAPER)
    }
    /// The whole beside it, where the drawing shows only a part.
    pub fn overview(&self, p: &Page, size: (usize, usize)) -> Option<Picture> {
        if !p.near { return None; }
        let sc = self.scene(p.chapter, p.step);
        let t = self.things(&sc, |_| 1.0);
        let boxes: Vec<Aabb3> = sc.there.iter().copied().chain(sc.new.iter().map(|m| m.unit)).map(|u| self.w.boxes[u]).collect();
        Some(draw(&t, &Eye::from(p.view.0, p.view.1).fit_all(&boxes, size, 0.08), size, &[], PAPER))
    }
    /// Something alone, for the list and for what a step needs.
    pub fn alone(&self, p: Put, colour: Rgb, size: (usize, usize)) -> Picture {
        let units = self.units(p);
        let t: Vec<Thing<'_>> = units.iter().flat_map(|u| &self.w.units[*u].bodies).map(|b| Thing { mesh: &b.skin.mesh, place: b.place, fill: colour, line: LINE }).collect();
        let boxes: Vec<Aabb3> = units.iter().map(|u| self.w.boxes[*u]).collect();
        draw(&t, &Eye::from(-35.0, 28.0).fit_all(&boxes, size, 0.1), size, &[], PAPER)
    }
    /// How it looks when all is done.
    pub fn whole(&self, c: usize, size: (usize, usize)) -> Picture { self.alone(Put::Chapter(c), OLD, size) }

    pub fn arrows(&self, sc: &Scene, e: &Eye, size: (usize, usize)) -> Vec<Over> { self.arrows_on(sc, e.w, e.mm, size.0 as f64 / 1600.0, &|p| e.at(p, size)) }
    /// The same for any other picture: `w` is the way to the eye, `mm` how much a dot is, `k` how large they are drawn, and `at` where a place is.
    pub fn arrows_on(&self, sc: &Scene, w: Vec3, mm: f64, k: f64, at: &dyn Fn(Vec3) -> [f64; 2]) -> Vec<Over> {
        let (eye, dot) = (w, at);
        let (mut lines, mut heads) = (vec![], vec![]);
        for (i, w) in sc.ways.iter().enumerate() {
            let units: Vec<&Moving> = sc.new.iter().filter(|m| m.put == i).collect();
            let Some(m) = units.first() else { continue };
            let Some(d) = w.last().normalized() else { continue };
            let own = moved(&self.box_of(&units.iter().map(|m| m.unit).collect::<Vec<_>>()), m.by);
            if own.is_empty() { continue; }
            let (c, h) = (own.center(), own.size() / 2.0);
            let deep = h.x * d.x.abs() + h.y * d.y.abs() + h.z * d.z.abs();
            let back = c - d * deep;
            let gap = sc.gaps[i];
            let small = self.w.units[m.unit].fix && units.len() == 1;
            let across = own.size().norm() / mm;
            if small || across < 90.0 * k {
                let (a, b) = (dot(back), dot(back - d * gap));
                lines.push(Over::Line(a, b, 3.0 * k, NEW[1], true));
                let long = (b[0] - a[0]).hypot(b[1] - a[1]);
                // the head alone, at the end of the line
                if long > 14.0 * k { let f = (1.0 - 30.0 * k / long).max(0.0); heads.extend(arrow([a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f], b, 9.0 * k, DARK, PAPER)); }
                continue;
            }
            // beside the two sides that one sees
            let axes = [(Vec3::X, h.x), (Vec3::Y, h.y), (Vec3::Z, h.z)];
            let mut sides: Vec<Vec3> = axes.iter().filter(|a| a.0.dot(d).abs() < 0.7).map(|a| a.0 * a.1 * if a.0.dot(eye) >= 0.0 { 1.0 } else { -1.0 }).collect();
            if sides.len() > 2 { sides.truncate(2); }
            for s in sides {
                let p = back + s;
                let (mut a, mut b) = (dot(p + d * (0.35 * gap)), dot(p - d * (0.75 * gap)));
                let long = (b[0] - a[0]).hypot(b[1] - a[1]);
                // seen from above a short way looks shorter still
                if long > 1.0 && long < 60.0 * k { let f = 60.0 * k / long; a = [b[0] - (b[0] - a[0]) * f, b[1] - (b[1] - a[1]) * f]; b = [b[0], b[1]]; }
                heads.extend(arrow(a, b, (long * 0.24).clamp(11.0 * k, 30.0 * k), DARK, PAPER));
            }
            // the pieces of the way before
            let mut at = m.by;
            for l in w.legs.iter().rev() { let from = c - m.by + at; let to = from - *l; if w.legs.len() > 1 { lines.push(Over::Line(dot(from), dot(to), 4.0 * k, NEW[1], true)); } at = at - *l; }
        }
        lines.into_iter().chain(heads).collect()
    }
}
/// The size for which [`Page::eye`] is made.
pub const BIG: (usize, usize) = (1600, 1240);
fn seen_shifted(t: &[Thing<'_>], e: &Eye, size: (usize, usize), by: usize) -> Vec<u32> { seen(t, e, size).into_iter().map(|i| if i == u32::MAX { i } else { i + by as u32 }).collect() }
fn named(r: &Row) -> String { if r.count > 1 { format!("{} × {}", r.count, r.name) } else { r.name.clone() } }
/// "A, B and C"
fn join(l: &[String], more: &str) -> String { match l { [] => String::new(), [a] => format!("{a}{more}"), [a @ .., z] if more.is_empty() => format!("{} and {z}", a.join(", ")), _ => format!("{}{more}", l.join(", ")) } }
