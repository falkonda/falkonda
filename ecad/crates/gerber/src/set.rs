//! All files that belong to one board.

use ecad_say::{Said, say};
use crate::drill::{self, Drills, Hole};
use crate::model::{Path, Plot, Shape, Step, What};
use crate::names::{self, Level, Role};
use crate::points::{self, Point};
use crate::{job, plot};
use ecad_geom::{Pt, Rect, Vec2, pt};
use rayon::prelude::*;
use std::collections::{BTreeSet, HashMap};

/// Holes and pads lie on each other if they are this near. Old files have only so many digits.
pub const NEAR: i64 = 26_000;

/// One layer as it was read.
#[derive(Clone, Debug)]
pub struct Sheet {
    pub file: String,
    pub role: Option<Role>,
    pub plot: Plot,
}

#[derive(Clone, Debug)]
pub struct Bore {
    pub file: String,
    pub drills: Drills,
}

#[derive(Clone, Debug, Default)]
pub struct Set {
    pub name: String,
    /// Copper comes first, from the front to the back.
    pub sheets: Vec<Sheet>,
    pub bores: Vec<Bore>,
    pub points: Vec<Point>,
    pub job: Option<job::Job>,
    /// What people should know, with the files it is about.
    pub remarks: Vec<(Remark, Said)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Remark {
    /// A file that could not be read.
    Broken,
    /// Something in it was not understood.
    Odd,
    /// The order of the inner layers is a guess.
    Order,
    /// Numbers were read in another way than the file says, as the holes miss their pads otherwise.
    Form,
    /// It was moved to where the pads are.
    Moved,
    /// Its holes miss the pads.
    Astray,
    Unknown,
    /// The board itself is among the files.
    Itself,
}

enum Read {
    Plot(Plot),
    Drills(Drills),
    Points(Vec<Point>),
    Job(job::Job),
    Broken(Said),
    Nothing,
}

/// Whether a file can be a part of such a set.
pub fn is_part(head: &[u8]) -> bool {
    plot::is_one(head) || drill::is_one(head) || points::is_one(head) || job::is_one(head)
}

fn read_one(name: &str, data: &[u8]) -> Read {
    let or_broken = |r: Result<Read, Said>| r.unwrap_or_else(Read::Broken);
    if job::is_one(data) {
        return job::read(data).map_or(Read::Nothing, Read::Job);
    }
    if plot::is_one(data) {
        return or_broken(plot::read(data).map(|p| if p.function.as_deref().is_some_and(|f| f.starts_with("JobInfo")) {
            Read::Nothing
        } else if is_drill_plot(name, &p) { Read::Drills(drills_of(&p)) } else { Read::Plot(p) }));
    }
    if drill::is_one(data) {
        return or_broken(drill::read(data, None).map(Read::Drills));
    }
    if points::is_one(data) {
        return points::read(data).map_or(Read::Nothing, Read::Points);
    }
    Read::Nothing
}

/// Some programs write the holes as a Gerber file.
fn is_drill_plot(name: &str, p: &Plot) -> bool {
    if let Some(f) = &p.function {
        return f.starts_with("Plated") || f.starts_with("NonPlated");
    }
    if names::by_name(name).0.is_some() || p.objects.is_empty() {
        return false;
    }
    let name = name.rsplit(['/', '\\']).next().unwrap_or(name).to_lowercase();
    let is_named = name.ends_with(".xln") || name.ends_with(".drl") || name.contains("drill") || name == "drl";
    is_named && p.objects.iter().all(|o| match &o.what {
        What::Flash(_, s) => matches!(s.shape, Shape::Circle(_) | Shape::Oval(..)),
        What::Line(..) => true,
        _ => false,
    })
}

fn drills_of(p: &Plot) -> Drills {
    let all: Vec<&str> = p.function.as_deref().unwrap_or("").split(',').collect();
    let plated = match all[0] {
        "Plated" => Some(true),
        "NonPlated" => Some(false),
        _ => None,
    };
    let span = (|| Some((all.get(1)?.parse().ok()?, all.get(2)?.parse().ok()?)))();
    let hole = |o: &crate::model::Object| {
        let function = o.tag.function.as_deref().map(|f| f.rsplit(',').next().unwrap_or(f).into());
        let one = |at, way, size| Hole { at, way, size, plated, function: function.clone() };
        match &o.what {
            What::Flash(at, s) => match s.shape {
                Shape::Circle(d) => Some(one(*at, None, d)),
                Shape::Oval(size, turn) => {
                    let half = f64::from((size.x - size.y).abs()) / 2.0;
                    let way = if size.x > size.y { Vec2::new(half, 0.0) } else { Vec2::new(0.0, half) };
                    let way = way.rotated(ecad_geom::Angle(turn)).round();
                    let path = Path { start: *at - way, steps: vec![Step { to: *at + way, arc: None }] };
                    Some(one(path.start, Some(path), size.x.min(size.y)))
                }
                _ => None,
            },
            What::Line(w, path) if path.end() == path.start && path.steps.len() < 2 => Some(one(path.start, None, *w)),
            What::Line(w, path) => Some(one(path.start, Some(path.clone()), *w)),
            _ => None,
        }
    };
    Drills {
        holes: p.objects.iter().filter_map(hole).collect(),
        span,
        remarks: p.remarks.clone(),
        program: p.program.clone(),
        faults: p.faults.clone(),
        form: drill::Form { inches: false, whole: 4, after: 6, zeros: drill::Zeros::WithoutLeading },
        is_sure: true,
        has_points: true,
    }
}

/// What the name of a drill file says about plating.
fn plated_by_name(name: &str) -> Option<bool> {
    let name = name.rsplit(['/', '\\']).next().unwrap_or(name).to_lowercase();
    let has = |all: &[&str]| all.iter().any(|w| name.contains(w));
    if has(&["npth", "nplt", "unplated", "nonplated", "non-plated", "non_plated", "noplated"]) {
        Some(false)
    } else if has(&["pth", "plated", "thru_plt"]) {
        Some(true)
    } else {
        None
    }
}

/// `L1-L6` in the name of a drill file.
fn span_by_name(name: &str) -> Option<(u32, u32)> {
    let name = name.rsplit(['/', '\\']).next().unwrap_or(name).to_lowercase();
    let stem = name.rsplit_once('.').map_or(name.as_str(), |n| n.0);
    let numbers: Vec<&str> = stem.split(|c: char| !c.is_ascii_alphanumeric()).collect();
    let layer = |w: &str| w.trim_start_matches('l').parse::<u32>().ok().filter(|n| (1..=64).contains(n));
    let pair = numbers.windows(2).rev().find_map(|w| Some((layer(w[0])?, layer(w[1])?)))?;
    let is_said = stem.contains(&format!("l{}-l{}", pair.0, pair.1)) || stem.contains("drill-") && stem.ends_with(&format!("-{}-{}", pair.0, pair.1));
    (is_said && pair.0 < pair.1).then_some(pair)
}

struct File {
    name: String,
    read: Read,
    role: Option<Role>,
    rest: String,
}

/// Reads files, one set for each board among them.
pub fn read(name: &str, files: &[(String, Vec<u8>)]) -> Vec<Set> {
    let mut all: Vec<File> = files
        .par_iter()
        .map(|(name, data)| {
            let read = read_one(name, data);
            let (role, rest) = match &read {
                Read::Plot(p) => names::role(name, p),
                _ => (None, names::by_name(name).1),
            };
            File { name: name.clone(), read, role, rest }
        })
        .filter(|f| !matches!(f.read, Read::Nothing))
        .collect();
    // What a job file says about the others.
    let said: Vec<(String, String)> = all.iter().flat_map(|f| if let Read::Job(j) = &f.read { j.files.clone() } else { Vec::new() }).collect();
    for f in &mut all {
        let own = f.name.rsplit(['/', '\\']).next().unwrap_or(&f.name);
        if let Read::Plot(p) = &mut f.read
            && p.function.is_none()
            && let Some((_, function)) = said.iter().find(|(path, _)| path.rsplit('/').next() == Some(own))
        {
            f.role = names::by_function(function).or(f.role);
            p.function = Some(function.clone());
        }
    }
    let mut out: Vec<Set> = apart(all).into_iter().map(|files| gather(name, files)).collect();
    if out.len() > 1 {
        out.sort_by_key(|s| std::cmp::Reverse(s.sheets.len()));
    }
    out
}

fn folder(name: &str) -> &str {
    name.rsplit_once('/').map_or("", |n| n.0)
}

/// Files of several boards, each board for itself.
fn apart(all: Vec<File>) -> Vec<Vec<File>> {
    let fronts = |f: &File| matches!(f.role, Some(Role::Copper(Level::Front | Level::Back)));
    // Boards lie in folders of their own, or have a name in front.
    let keys: [&dyn Fn(&File) -> String; 2] = [&|f| folder(&f.name).to_owned(), &|f| f.rest.clone()];
    for key in keys {
        let of_copper: BTreeSet<String> = all.iter().filter(|f| fronts(f)).map(key).collect();
        let twice = |k: &String| {
            let sides = all.iter().filter(|f| fronts(f) && key(f) == *k).map(|f| f.role);
            let sides: Vec<_> = sides.collect();
            sides.iter().enumerate().any(|(i, r)| sides[..i].contains(r))
        };
        let count = all.iter().filter(|f| f.role == Some(Role::Copper(Level::Front))).count();
        let backs = all.iter().filter(|f| f.role == Some(Role::Copper(Level::Back))).count();
        if of_copper.len() < 2 || count.max(backs) < 2 || of_copper.iter().any(twice) {
            continue;
        }
        let of_copper: Vec<String> = of_copper.into_iter().collect();
        let mut out: Vec<Vec<File>> = of_copper.iter().map(|_| Vec::new()).collect();
        for f in all {
            let own = key(&f);
            // The board whose name or folder has the most in common with it.
            let common = |a: &str| a.bytes().zip(own.bytes()).take_while(|(a, b)| a == b).count();
            let best = (0..out.len()).max_by_key(|i| (of_copper[*i] == own, common(&of_copper[*i]), std::cmp::Reverse(of_copper[*i].len())));
            out[best.unwrap_or(0)].push(f);
        }
        return out;
    }
    vec![all]
}

fn gather(name: &str, files: Vec<File>) -> Set {
    let mut set = Set { name: name.to_owned(), ..Set::default() };
    let rests: Vec<&str> = files.iter().filter(|f| matches!(f.role, Some(Role::Copper(_)))).map(|f| f.rest.as_str()).collect();
    if let Some(r) = rests.first().filter(|r| !r.is_empty() && rests.iter().all(|o| o == *r)) {
        // The name as it is written in the file, not our words of it.
        let count = r.chars().filter(|c| c.is_alphanumeric()).count();
        let file = files.iter().find(|f| f.rest == **r && matches!(f.role, Some(Role::Copper(_)))).map_or("", |f| f.name.as_str());
        let file = file.rsplit(['/', '\\']).next().unwrap_or(file);
        let mut left = count;
        let own: String = file.chars().take_while(|c| {
            let goes_on = left > 0;
            left -= usize::from(c.is_alphanumeric() && goes_on);
            goes_on
        }).collect();
        set.name = own;
    }
    for f in files {
        match f.read {
            Read::Plot(plot) => {
                for fault in &plot.faults {
                    set.remarks.push((Remark::Odd, say!("{}: {fault}", f.name)));
                }
                set.sheets.push(Sheet { file: f.name, role: f.role, plot });
            }
            Read::Drills(mut drills) => {
                let plated = plated_by_name(&f.name);
                drills.holes.iter_mut().for_each(|h| h.plated = h.plated.or(plated));
                drills.span = drills.span.or_else(|| span_by_name(&f.name));
                set.bores.push(Bore { file: f.name, drills });
            }
            Read::Points(p) => set.points.extend(p),
            Read::Job(j) => set.job = Some(j),
            Read::Broken(why) => set.remarks.push((Remark::Broken, say!("{}: {why}", f.name))),
            Read::Nothing => {}
        }
    }
    set.order();
    set
}

impl Set {
    /// Copper first, from the front to the back.
    fn order(&mut self) {
        let copper = |s: &Sheet| if let Some(Role::Copper(l)) = s.role { Some(l) } else { None };
        // Numbers that count from the front tell which files are the outer ones, if no name does.
        let has = |all: &[Sheet], l: Level| all.iter().any(|s| copper(s) == Some(l));
        let numbers: Vec<u32> = self.sheets.iter().filter_map(copper).filter_map(|l| if let Level::Number(n) = l { Some(n) } else { None }).collect();
        if let (Some(&least), Some(&most)) = (numbers.iter().min(), numbers.iter().max())
            && least != most
        {
            for (level, number) in [(Level::Front, least), (Level::Back, most)] {
                if !has(&self.sheets, level)
                    && let Some(s) = self.sheets.iter_mut().find(|s| copper(s) == Some(Level::Number(number)))
                {
                    s.role = Some(Role::Copper(level));
                }
            }
        }
        self.sheets.sort_by(|a, b| {
            let key = |s: &Sheet| copper(s).map_or((1, Level::Back), |l| (0, l));
            key(a).cmp(&key(b)).then_with(|| a.file.cmp(&b.file))
        });
        let inner: Vec<&Sheet> = self.sheets.iter().filter(|s| copper(s).is_some_and(|l| !matches!(l, Level::Front | Level::Back))).collect();
        let kinds: BTreeSet<u8> = inner
            .iter()
            .filter_map(|s| {
                Some(match copper(s)? {
                    Level::Inner(_) => 0,
                    Level::Number(_) => 1,
                    Level::Plane(_) => 2,
                    _ => 3,
                })
            })
            .collect();
        if inner.len() > 1 && (kinds.contains(&3) || kinds.len() > 1) {
            let names: Vec<String> = inner.iter().map(|s| s.file.clone()).collect();
            self.remarks.extend(names.into_iter().map(|n| (Remark::Order, Said::name(n))));
        }
    }

    /// Leaves out holes that several files have.
    fn once(&mut self) {
        for i in 1..self.bores.len() {
            let (before, own) = self.bores.split_at_mut(i);
            let own = &mut own[0];
            let known = Grid::new(before.iter().flat_map(|b| &b.drills.holes).map(|h| (middle(h), h.size)));
            own.drills.holes.retain(|h| !known.at(middle(h)).iter().any(|k| (k.1 - h.size).abs() < 60_000));
        }
        self.bores.retain(|b| !b.drills.holes.is_empty() || !b.drills.faults.is_empty());
    }

    pub fn copper(&self) -> impl Iterator<Item = &Sheet> {
        self.sheets.iter().filter(|s| matches!(s.role, Some(Role::Copper(_))))
    }

    /// Brings holes and test points to where the pads are, whatever the files say about numbers.
    /// `again` reads a drill file in another form.
    pub fn align(&mut self, again: &(dyn Fn(&str, drill::Form) -> Option<Drills> + Sync)) {
        self.bring(again);
        // The file that says more about them counts.
        self.bores.sort_by_key(|b| (b.drills.holes.iter().all(|h| h.plated.is_none()), !b.drills.is_sure));
        self.once();
    }

    fn bring(&mut self, again: &(dyn Fn(&str, drill::Form) -> Option<Drills> + Sync)) {
        let targets = Targets::new(self);
        if targets.places.is_empty() {
            return;
        }
        let mut form: Option<drill::Form> = None;
        let mut order: Vec<usize> = (0..self.bores.len()).collect();
        order.sort_by_key(|i| std::cmp::Reverse(self.bores[*i].drills.holes.len()));
        for i in order {
            let bore = &mut self.bores[i];
            if bore.drills.holes.is_empty() {
                continue;
            }
            let said = targets.score(&places(&bore.drills));
            let mut best = (said, None);
            // All files of a program have the same form, and small ones hit no pads.
            if said.0 < 0.6 && !(bore.drills.is_sure && said.1 > 0.99 && said.0 > 0.0) && !(bore.drills.has_points && said.1 > 0.99) {
                let known = form.into_iter().filter(|_| !bore.drills.is_sure);
                for f in known.chain(drill::forms(bore.drills.form)) {
                    let Some(other) = again(&bore.file, f) else { continue };
                    let score = targets.score(&places(&other));
                    let better = |a: (f64, f64), b: (f64, f64)| a.0 + a.1 > b.0 + b.1 + 0.05;
                    // Read in too small a form, all of them lie on one spot, which may be on the board.
                    let is_likely = score.0 >= 0.3 || !bore.drills.is_sure && targets.is_spread(&places(&other));
                    if is_likely && better(score, best.0) {
                        best = (score, Some((other, f)));
                    }
                    if score.0 > 0.6 && score.1 > 0.99 {
                        break;
                    }
                }
            }
            if let Some((mut other, f)) = best.1 {
                let plated: Vec<Option<bool>> = bore.drills.holes.iter().map(|h| h.plated).collect();
                for (h, p) in other.holes.iter_mut().zip(plated) {
                    h.plated = h.plated.or(p);
                }
                other.span = bore.drills.span;
                if bore.drills.is_sure {
                    self.remarks.push((Remark::Form, Said::name(bore.file.clone())));
                }
                form = Some(f);
                bore.drills = other;
            } else if best.0.0 > 0.6 {
                form = Some(bore.drills.form);
            }
            let score = targets.score(&places(&bore.drills));
            if score.0 < 0.3 && (score.1 < 0.95 || bore.drills.holes.len() > 8)
                && let Some(by) = targets.shift(&places(&bore.drills))
            {
                bore.drills.holes.iter_mut().for_each(|h| {
                    h.at = h.at + by;
                    h.way = h.way.take().map(|w| w.moved(&crate::model::Motion::default(), by));
                });
                self.remarks.push((Remark::Moved, Said::name(bore.file.clone())));
            } else if score.1 < 0.5 {
                self.remarks.push((Remark::Astray, Said::name(bore.file.clone())));
            }
        }
        let own: Vec<Pt> = self.points.iter().map(|p| p.at).collect();
        if !own.is_empty() && targets.score(&own).0 < 0.5 {
            match targets.shift(&own) {
                Some(by) => self.points.iter_mut().for_each(|p| p.at = p.at + by),
                None => {
                    self.points.clear();
                    self.remarks.push((Remark::Astray, Said::same("IPC-D-356")));
                }
            }
        }
    }
}

/// Where holes are, slots by both of their ends' middle.
fn places(d: &Drills) -> Vec<Pt> {
    d.holes.iter().map(middle).collect()
}

/// The middle of a hole or a slot.
pub fn middle(h: &Hole) -> Pt {
    match &h.way {
        Some(w) => {
            let b = w.bounds();
            pt(b.min.x / 2 + b.max.x / 2, b.min.y / 2 + b.max.y / 2)
        }
        None => h.at,
    }
}

/// Finds what lies at a place.
pub struct Grid<T> {
    cells: HashMap<(i32, i32), Vec<(Pt, T)>>,
}

const CELL: i32 = 50_000;

impl<T: Copy> Grid<T> {
    pub fn new(all: impl IntoIterator<Item = (Pt, T)>) -> Grid<T> {
        let mut cells: HashMap<(i32, i32), Vec<(Pt, T)>> = HashMap::new();
        for (p, t) in all {
            cells.entry((p.x.div_euclid(CELL), p.y.div_euclid(CELL))).or_default().push((p, t));
        }
        Grid { cells }
    }

    /// The nearest first.
    pub fn at(&self, p: Pt) -> Vec<(Pt, T)> {
        let (x, y) = (p.x.div_euclid(CELL), p.y.div_euclid(CELL));
        let mut out: Vec<(i64, Pt, T)> = Vec::new();
        for i in -1..=1 {
            for j in -1..=1 {
                for (q, t) in self.cells.get(&(x + i, y + j)).into_iter().flatten() {
                    let (dx, dy) = (i64::from(p.x) - i64::from(q.x), i64::from(p.y) - i64::from(q.y));
                    let d = dx * dx + dy * dy;
                    if d <= NEAR * NEAR {
                        out.push((d, *q, *t));
                    }
                }
            }
        }
        out.sort_by_key(|o| o.0);
        out.into_iter().map(|(_, q, t)| (q, t)).collect()
    }
}

struct Targets {
    places: Vec<Pt>,
    grid: Grid<()>,
    around: Rect,
}

impl Targets {
    fn new(set: &Set) -> Targets {
        let mut places: Vec<Pt> = Vec::new();
        let mut around: Option<Rect> = None;
        for s in set.copper() {
            if let Some(b) = s.plot.bounds() {
                around = Some(around.map_or(b, |a| a.union(b)));
            }
            places.extend(s.plot.objects.iter().filter_map(|o| if let What::Flash(at, _) = &o.what { Some(*at) } else { None }));
        }
        for s in set.sheets.iter().filter(|s| s.role == Some(Role::Outline)) {
            if let Some(b) = s.plot.bounds() {
                around = Some(around.map_or(b, |a| a.union(b)));
            }
        }
        places.sort_by_key(|p| (p.x, p.y));
        places.dedup();
        let grid = Grid::new(places.iter().map(|p| (*p, ())));
        let margin = pt(1_000_000, 1_000_000);
        let around = around.map_or(Rect::of([Pt::default()]), |a| Rect { min: a.min - margin, max: a.max + margin });
        Targets { places, grid, around }
    }

    /// Which part of them lies on pads, and which part on the board.
    fn score(&self, all: &[Pt]) -> (f64, f64) {
        let part = |f: &dyn Fn(&Pt) -> bool| all.iter().filter(|p| f(p)).count() as f64 / all.len().max(1) as f64;
        let a = self.around;
        (
            part(&|p| !self.grid.at(*p).is_empty()),
            part(&|p| (a.min.x..=a.max.x).contains(&p.x) && (a.min.y..=a.max.y).contains(&p.y)),
        )
    }

    /// Whether they lie as far apart as holes of a board do.
    fn is_spread(&self, all: &[Pt]) -> bool {
        let (own, a) = (Rect::of(all.iter().copied()), self.around);
        let wide = |r: Rect| (i64::from(r.max.x) - i64::from(r.min.x)).max(i64::from(r.max.y) - i64::from(r.min.y));
        all.len() < 3 || wide(own) > wide(a) / 10
    }

    fn shift(&self, all: &[Pt]) -> Option<Pt> {
        shift(&self.places, all).filter(|by| {
            let moved: Vec<Pt> = all.iter().map(|p| *p + *by).collect();
            self.score(&moved).0 >= 0.7
        })
    }
}

/// How the second places have to be moved so that most of them lie on the first.
pub fn shift(places: &[Pt], all: &[Pt]) -> Option<Pt> {
    const STEP: i64 = 20_000;
    if all.len() < 5 || places.len() < 5 {
        return None;
    }
    let mut votes: HashMap<(i64, i64), u32> = HashMap::new();
    let some = all.iter().step_by(all.len().div_ceil(60));
    let by = |p: &Pt, t: &Pt| (i64::from(t.x) - i64::from(p.x), i64::from(t.y) - i64::from(p.y));
    for p in some.clone() {
        for t in places.iter().step_by(places.len().div_ceil(40_000)) {
            let by = by(p, t);
            *votes.entry((by.0.div_euclid(STEP), by.1.div_euclid(STEP))).or_default() += 1;
        }
    }
    let best = votes.into_iter().max_by_key(|v| (v.1, v.0))?.0;
    let near = |v: i64, b: i64| (v - b * STEP - STEP / 2).abs() <= STEP;
    let mut exact: Vec<(i64, i64)> = Vec::new();
    for p in some {
        exact.extend(places.iter().map(|t| by(p, t)).filter(|by| near(by.0, best.0) && near(by.1, best.1)));
    }
    exact.sort_unstable();
    let by = *exact.get(exact.len() / 2)?;
    let by = pt(i32::try_from(by.0).ok()?, i32::try_from(by.1).ok()?);
    all.iter().all(|p| p.x.checked_add(by.x).is_some() && p.y.checked_add(by.y).is_some()).then_some(by)
}
