//! Asks this crate the same as the first version of the solver, on random sketches, and compares the answers one by one.
//!
//! `beside/make.mjs` has Node write down what the first version says. Without Node, or without the folder of the concept, there is
//! nothing to compare with, and the tests say so and pass.
//!
//! Where constraints repeat each other, or a drag can go two ways, rounding decides: the first version gives another answer itself
//! when its points are moved by 1e-13 mm. So where an answer differs, the question is asked again with all points moved by about
//! 1e-12 mm. The answer of the first version then has to be one of the new ones, or lie among them. How often that was needed is
//! printed and has a limit.
//!
//! Who is in the way of something, or decides a size, is checked by itself: with only those who are named the same has to come out. The
//! first version does not always name such a group, or it names more than are needed. That is counted by itself. Where both are right,
//! there is more than one group.
//!
//! `BESIDE=20` in the environment takes twenty times as many sketches, and `SEED=5` other ones.

mod common;
use app_sketch::Ref::{New, There};
use common::*;
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

/// How far two places may be apart, in mm.
const NEAR: f64 = 1e-6;
/// How many of a hundred answers rounding may decide, and how many of ten thousand may lie beside all that it gives here. In a
/// drag that is 5 of a hundred for the first version itself, when its own answer is held against those from moved points.
const LOOSE: [usize; 2] = [1, 10];
/// More lie beside than when a drag ended early (3 of a hundred then), by a few hundredths of a millimetre at most in nearly all: both
/// go on until rounding stops them, and that is at another place in each.
const LOOSE_DRAG: [usize; 2] = [15, 400];

macro_rules! sketches { ($($name:ident $seed:literal)*) => { $(#[test] fn $name() { compare($seed, 125); })* } }
sketches! {
    a 2024  b 48271  c 777777  d 31415926  e 271828  f 1618033  g 141421  h 57721566
    i 16180  j 602214  k 662607  l 299792  m 1729  n 65537  o 8675309  p 1234567
}

fn compare(seed: u32, count: u32) {
    let more = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<u32>().ok());
    let (seed, count) = (seed + 1000 * more("SEED").unwrap_or(0), count * more("BESIDE").unwrap_or(1));
    let begin = Instant::now();
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let file = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("beside-{seed}.txt"));
    let Some(concept) = here.join("../../concept").canonicalize().ok().filter(|c| c.join("js/sketch.js").exists()) else { return println!("SKIPPED: the concept with the first version is not there") };
    let made = Command::new("node").arg(here.join("tests/beside/make.mjs")).arg(&concept).arg(&file).args([seed, count].map(|n| n.to_string())).output();
    let Ok(made) = made else { return println!("SKIPPED: Node is not there to run the first version") };
    assert!(made.status.success(), "Node failed: {}", String::from_utf8_lossy(&made.stderr));
    let there = begin.elapsed();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.ends_with("\ndone\n"));

    let (mut b, mut asked, mut list, mut case) = (Beside::default(), BTreeMap::<&str, [usize; 5]>::new(), String::new(), "");
    let mut lines = text.lines().peekable();
    while let Some(l) = lines.next() {
        if l.starts_with("case ") { case = l; }
        else if l.starts_with("sketch ") {
            let mut t = String::from(l);
            for l in lines.by_ref() { t += "\n"; t += l; if l == "end" { break; } }
            b.s = Sketch::from_text(&t).unwrap_or_else(|e| panic!("{case}: {e:?}\n{t}"));
            assert_eq!(Sketch::from_text(&b.s.to_text()).as_ref(), Ok(&b.s));
        } else if let Some(q) = l.strip_prefix("? ") {
            let mut a = vec![];
            while let Some(l) = lines.next_if(|l| l.starts_with('>')) { a.push(l[1..].trim_start()); }
            let n = asked.entry(q.split(' ').next().unwrap()).or_default();
            n[0] += 1;
            match b.ask(q, &a) {
                Is::Same => {}
                Is::Loose(why) => { n[1] += 1; list += &format!("{case}: ? {q}\n  by rounding: {why}\n{}", b.s.to_text()); }
                Is::Beside(why) => { n[2] += 1; list += &format!("{case}: ? {q}\n  beside: {why}\n{}", b.s.to_text()); }
                Is::Wrong(why) => { n[3] += 1; list += &format!("{case}: ? {q}\n  {why}\n{}", b.s.to_text()); }
                Is::Named(why) => { n[4] += 1; list += &format!("{case}: ? {q}\n  names: {why}\n{}", b.s.to_text()); }
            }
        }
    }
    let differ = file.with_extension("differ");
    std::fs::write(&differ, list).unwrap();
    let show = |k: &str, n: &[usize; 5]| format!("{k} {}", n[0]) + &[(1, "by rounding"), (2, "beside"), (4, "with wrong names there")].iter().filter(|w| n[w.0] > 0).map(|w| format!(" ({} {})", n[w.0], w.1)).collect::<String>();
    println!("seed {seed}: {}. {} open places more than the first version sees. {:.1} s for the first version, {:.1} s here", asked.iter().map(|(k, n)| show(k, n)).collect::<Vec<_>>().join(", "), b.more_gaps, there.as_secs_f64(), (begin.elapsed() - there).as_secs_f64());
    println!("  the slowest answer took {:.1} ms: {}", 1e3 * b.slowest.0.as_secs_f64(), b.slowest.1);
    let wrong: Vec<_> = asked.iter().filter(|(_, n)| n[3] > 0).map(|(k, n)| format!("{k} {}", n[3])).collect();
    assert!(wrong.is_empty(), "these differ: {}, see {}", wrong.join(", "), differ.display());
    assert_eq!(asked.len(), 16, "not every question was asked");
    std::fs::remove_file(&file).unwrap();
    for (k, n) in asked {
        let [loose, beside] = if k == "drag" { LOOSE_DRAG } else { LOOSE };
        assert!(n[1] * 100 <= n[0] * loose && n[2] * 10000 <= n[0] * beside, "too much is left to rounding: {}, see {}", show(k, &n), differ.display());
    }
}

/// How an answer compares.
enum Is {
    Same,
    /// It is the same, but those that the first version names do not do it alone, or not all of them are needed.
    Named(String),
    /// It is one of those that rounding makes, or lies among them.
    Loose(String),
    /// It is of the same kind, but lies outside what a few tries gave.
    Beside(String),
    Wrong(String),
}
type Check = Result<(), String>;
fn differ<T: std::fmt::Debug>(what: &str, here: T, there: T) -> String { format!("{what}: {here:?}, first version {there:?}") }
fn same<T: PartialEq + std::fmt::Debug>(what: &str, here: T, there: T) -> Check { if here == there { Ok(()) } else { Err(differ(what, here, there)) } }
fn close(what: &str, here: f64, there: f64) -> Check { if (here - there).abs() <= NEAR { Ok(()) } else { Err(differ(what, here, there)) } }

fn num(w: &str) -> f64 { w.parse().unwrap_or_else(|_| panic!("{w} is no number")) }
fn nums(l: &str) -> Vec<f64> { l.split_whitespace().map(num).collect() }
fn id<T: std::str::FromStr>(w: &str) -> T { w.parse().ok().unwrap_or_else(|| panic!("{w} is no number of anything")) }
fn ids<T: std::str::FromStr>(l: &str) -> Vec<T> { l.split_whitespace().map(id).collect() }
fn ents(l: &[EntityId]) -> Vec<String> { let mut l: Vec<String> = l.iter().map(|e| e.to_string()).collect(); l.sort(); l }

/// The words of a constraint, as [`Sketch::to_text`] writes it. `new`, `line` and `circle` stand for what is being drawn.
fn con(l: &str) -> Hold {
    let w: Vec<&str> = l.split_whitespace().collect();
    let p = |i: usize| if w[i] == "new" { New } else { There(id::<PointId>(w[i])) };
    let e = |i: usize| if w[i] == "line" || w[i] == "circle" { New } else { There(id::<EntityId>(w[i])) };
    let span = || if w.len() == 2 { Span::Line(e(1)) } else { Span::Points(p(1), p(2)) };
    match w[0] {
        "level" => K::Level(span()), "upright" => K::Upright(span()), "together" => K::Together(p(1), p(2)), "fix" => K::Fix(p(1)), "on" => K::On(p(1), e(2)), "middle" => K::Middle(p(1), e(2)),
        "parallel" => K::Parallel(e(1), e(2)), "square" => K::Square(e(1), e(2)), "inline" => K::Inline(e(1), e(2)), "tangent" => K::Tangent(e(1), e(2)), "equal" => K::Equal(e(1), e(2)),
        "concentric" => K::Concentric(e(1), e(2)), "alike" => K::Alike(p(1), p(2), e(3)), "len" => K::Len(e(1)), "gap" => K::Gap(p(1), e(2)), "apart" => K::Apart(e(1), e(2)),
        "dist" => K::Dist { p: p(1), q: p(2), along: None }, "width" => K::Dist { p: p(1), q: p(2), along: Some(Axis::X) }, "height" => K::Dist { p: p(1), q: p(2), along: Some(Axis::Y) },
        "dia" => K::Dia(e(1)), "rad" => K::Rad(e(1)), "angle" => K::Angle(e(1), e(2)),
        w => panic!("{w} is no constraint"),
    }
}
fn plain(k: Hold) -> ConKind { let r = |p| match p { There(p) => Some(p), New => None }; k.map(r, |e| match e { There(e) => Some(e), New => None }).unwrap() }

/// What comes of a change, or of one frame of a drag: in words, and in numbers. The numbers are how far things moved, or the value
/// of a size that follows, then all points but the origin, then all radii. `off` is how far the worst constraint is off after it.
#[derive(Clone, Debug)]
struct Came { words: String, num: Vec<f64>, off: f64 }

impl Came {
    fn fine(words: String, first: Option<f64>, s: &Sketch) -> Self {
        let radii = s.entities().iter().filter_map(|e| if let Entity::Circle { r, .. } = e.what { Some(r) } else { None });
        Self { words, num: first.into_iter().chain(s.points()[1..].iter().flat_map(|p| [p.x, p.y])).chain(radii).collect(), off: s.off() }
    }
    /// The first version says `points on lines` also for circles and axes, and calls everything a line that would shrink to nothing.
    fn no(e: &Refusal) -> Self {
        let mut words = format!("no {}: {}", e.clash.iter().map(|c| format!("{c} ")).collect::<String>(), e.why.english());
        for (new, old) in [("Pick lines, arcs and curves that run", "Pick lines and arcs that run"), ("points on circles", "points on lines"), ("points on an axis", "points on lines"), ("The circle would shrink", "The line would shrink"), ("The arc would shrink", "The line would shrink")] { words = words.replace(new, old); }
        Self { words, num: vec![], off: 0.0 }
    }
    fn differs(&self, there: &Self) -> Option<String> {
        if self.words != there.words { return Some(differ("says", &self.words, &there.words)); }
        if self.num.len() != there.num.len() { return Some(differ("how many numbers", self.num.len(), there.num.len())); }
        let (i, far) = self.num.iter().zip(&there.num).map(|(a, b)| (a - b).abs()).enumerate().fold((0, 0.0), |m, d| if d.1 > m.1 || d.1.is_nan() { d } else { m });
        (far.is_nan() || far > NEAR).then(|| format!("number {i} is {far} off: {} and {}", self.num[i], there.num[i]))
    }
    /// Who is in the way, if it is a refusal.
    fn clash(&self) -> Option<Vec<ConId>> { Some(ids(self.words.strip_prefix("no ")?.split_once(':')?.0)) }
    /// Who decides it, if it is a size that follows.
    fn decided(&self) -> Option<Vec<ConId>> { Some(ids(self.words.strip_prefix("follows")?)) }
    fn named(&self) -> Option<Vec<ConId>> { self.clash().or_else(|| self.decided()) }
    /// What kind of answer it is, without names and numbers. Whether something would shrink to nothing if the shape were forced depends on
    /// rounding: it is a place where everything meets in one point.
    fn kind(&self) -> &str {
        let l = self.words.split_once(": ").map_or(self.words.split(' ').next().unwrap(), |(_, why)| why);
        if l == "This is not possible here." || l.starts_with("This does not fit with ") || l.starts_with("This is out of reach with ") { return "others are in the way, or nobody"; }
        let end = ["together: ", "already ", "because of "].iter().filter_map(|w| Some(l.find(w)? + w.len())).min();
        end.map_or(l, |i| &l[..i])
    }
}

/// Does what is asked to a copy, step by step.
fn does(s: &Sketch, q: &str) -> Vec<Came> {
    let (what, rest) = q.split_once(' ').unwrap_or((q, ""));
    let w: Vec<&str> = rest.split_whitespace().collect();
    let mut t = s.clone();
    let made = |r: Result<Made, Refusal>| r.map(|_| 0.0);
    let r = match what {
        "drag" => {
            let l = nums(&w[1..].join(" "));
            let mut d = if w[0].starts_with('p') { Drag::point(id(w[0])) } else { Drag::entity(id(w[0]), Point2::new(l[0], l[1])) };
            return l[2..].chunks(2).map(|to| { let r = d.step(&mut t, Point2::new(to[0], to[1])); Came::fine(if r.ok { "ok" } else { "off" }.into(), None, &t) }).collect();
        }
        "solve" => { let r = t.solve(); if !r.ok { assert_eq!(&t, s); return vec![Came { words: "off".into(), num: vec![], off: 0.0 }]; } Ok(r.moved) }
        "add" => {
            let (rest, at) = rest.split_once(" at ").map_or((rest, None), |(r, at)| (r, Some(nums(at))));
            let (k, v) = rest.split_once(" = ").map_or((rest, None), |(k, v)| (k, Some(num(v))));
            let mut c = Ask::from(plain(con(k)));
            c.value = v;
            c.at = at.map(|l| Point2::new(l[0], l[1]));
            match t.add(c) {
                Ok(Added::Follows { value, by, .. }) => return vec![Came::fine(format!("follows{}", by.iter().map(|k| format!(" {k}")).collect::<String>()), Some(value), &t)],
                Ok(Added::Holds { moved, .. }) => Ok(moved),
                Err(e) => Err(e),
            }
        }
        "set" => t.set(id(w[0]), num(w[1])),
        "trim" => t.trim(id(w[0]), Point2::new(num(w[1]), num(w[2]))).map(|_| 0.0),
        "fillet" => made(t.fillet(&[id(w[0])], num(w[1]))),
        "offset" => made(t.offset(&w[1..].iter().map(|w| id(w)).collect::<Vec<_>>(), num(w[0]), None)),
        "mirror" => made(t.mirror(&w[1..].iter().map(|w| id(w)).collect::<Vec<_>>(), id(w[0]))),
        w => panic!("{w} is no question"),
    };
    vec![match r { Ok(moved) => Came::fine("ok".into(), Some(moved), &t), Err(e) => { assert_eq!(&t, s, "a refusal changed something"); Came::no(&e) } }]
}
/// The first version calls a fillet a round.
fn renamed(l: &str) -> String { l.replace("no room for a round here", "no room for a fillet here").replace("no room for this round", "no room for this fillet").replace(" rounds can change size", " fillets can change size") }
/// The answer of the first version in the same form.
fn said(q: &str, a: &[&str]) -> Vec<Came> {
    let mut out: Vec<Came> = vec![];
    for l in a {
        if let (Some(l), Some(c)) = (l.strip_prefix("at"), out.last_mut()) { c.num.extend(nums(l)); continue; }
        let (words, v) = match l.split_once(' ') {
            _ if l.starts_with("no") => (renamed(&l.replacen("no:", "no :", 1)), None),
            Some(("follows", l)) => { let (v, by) = l.split_once(' ').unwrap_or((l, "")); (format!("follows {by}").trim_end().into(), Some(num(v))) }
            Some(("ok", v)) => ("ok".into(), Some(num(v))),
            _ => ("off".into(), None),
        };
        out.push(Came { words, num: v.filter(|_| !q.starts_with("drag")).into_iter().collect(), off: 0.0 });
    }
    out
}

#[derive(Default)]
struct Beside {
    s: Sketch,
    /// The areas found last, and which of them each area of the first version is.
    regions: Option<Regions>,
    pairs: Vec<usize>,
    more_gaps: usize,
    slowest: (Duration, String),
}

/// Whether a question is refused as well with only these constraints, and the size that it wants to change. Or whether they decide it
/// as well.
fn alone(s: &Sketch, mut group: Vec<ConId>, q: &str, came: &Came) -> bool {
    if let Some(size) = q.strip_prefix("set ") { group.push(id(size.split(' ').next().unwrap())); }
    let r = does(&only(s, &group), q).remove(0);
    if came.clash().is_some() { r.clash().is_some() } else { r.decided().is_some() }
}
/// Whether these constraints cannot all hold.
fn at_odds(s: &Sketch, group: Vec<ConId>) -> bool { only(s, &group).state().clash.is_some() }

impl Beside {
    fn ask(&mut self, q: &str, a: &[&str]) -> Is {
        if ["state", "regions", "in", "outline", "names", "snap", "guess", "ways"].contains(&q.split(' ').next().unwrap()) { return self.look(q, a).map_or_else(Is::Wrong, |()| Is::Same); }
        let begin = Instant::now();
        let (here, there) = (does(&self.s, q), said(q, a));
        if begin.elapsed() > self.slowest.0 { self.slowest = (begin.elapsed(), q.split(' ').take(6).collect::<Vec<_>>().join(" ")); }
        assert_eq!(here.len(), there.len(), "{q}");
        let solves = q.starts_with("add") || q.starts_with("set"); // the others do not always say who is in the way
        if let Some(group) = here[0].named() && (solves || !group.is_empty()) && !alone(&self.s, group, q, &here[0]) { return Is::Wrong(format!("names who does not do it alone: {}", here[0].words)); }
        let Some(why) = here.iter().zip(&there).enumerate().find_map(|(i, (h, t))| Some(format!("step {i}: {}", h.differs(t)?))) else { return Is::Same };
        // the same with all points moved by a hair
        let mut rnd = Rnd(9);
        let mut runs = vec![here];
        for _ in 0..24 {
            let mut s = self.s.clone();
            for i in 1..s.points().len() { let p = s.points()[i]; s.move_point(PointId::new(i as u32), p + rnd.place(1e-12)).unwrap(); }
            runs.push(does(&s, q));
        }
        let (mut among, mut misnamed) = (true, false);
        for (i, t) in there.iter().enumerate() {
            // an answer that only holds roughly itself cannot be compared any closer: that is so where tiny things grow in huge sketches
            let rough = runs[0][i].off > NEAR;
            let mut alike: Vec<&Came> = runs.iter().map(|r| &r[i]).filter(|r| r.words == t.words).collect();
            if alike.is_empty() {
                // the same answer, but somebody else is named, or only one of the two says that something would shrink
                let bare = |r: &Came| r.words.strip_suffix(" The line would shrink to nothing.").unwrap_or(&r.words).to_string();
                alike = runs.iter().map(|r| &r[i]).filter(|r| r.kind() == t.kind()).collect();
                let Some(group) = t.named().filter(|_| !alike.is_empty()) else { return Is::Wrong(why) };
                let mine = runs[0][i].named().unwrap_or_default();
                if mine != group { misnamed = mine.iter().all(|c| group.contains(c)) || !alone(&self.s, group, q, t); } else if bare(&runs[0][i]) != bare(t) { return Is::Wrong(why); }
            }
            for (j, &v) in t.num.iter().enumerate() {
                let (lo, hi) = alike.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), r| (lo.min(r.num[j]), hi.max(r.num[j])));
                if hi - lo <= NEAR && !(lo - NEAR <= v && v <= hi + NEAR) && !q.starts_with("drag") && !rough { return Is::Wrong(why); }
                among &= lo - (hi - lo) - NEAR <= v && v <= hi + (hi - lo) + NEAR;
            }
        }
        if misnamed { Is::Named(why) } else if among { Is::Loose(why) } else { Is::Beside(why) }
    }

    /// Questions that change nothing.
    fn look(&mut self, q: &str, a: &[&str]) -> Check {
        let (what, rest) = q.split_once(' ').unwrap_or((q, ""));
        let w: Vec<&str> = rest.split_whitespace().collect();
        let t = &self.s;
        match what {
            "state" => {
                let st = t.state();
                let of = |k: &str| a.iter().find_map(|l| l.strip_prefix(k)).unwrap();
                same("free", st.free, id(of("free ")))?;
                same("loose", st.loose, ids(of("loose")))?;
                same("loose points", st.loose_points, ids(of("points")))?;
                same("repeats", st.extra, ids(of("extra")))?;
                let (here, there) = (st.clash.as_ref().map(Came::no), a.get(4).map(|l| said(q, &[l]).remove(0)));
                if let Some(group) = here.as_ref().and_then(Came::clash) && !at_odds(t, group) { return Err(differ("names who is not in the way", here, there)); }
                if here.as_ref().map(|c| &c.words) != there.as_ref().map(|c| &c.words) && (here.is_none() || there.as_ref().and_then(Came::clash).is_none()) { return Err(differ("clash", here, there)); }
            }
            "regions" => {
                let r = t.regions();
                let there: Vec<&&str> = a.iter().filter(|l| l.starts_with("area ")).collect();
                same("how many areas", r.list.len(), there.len())?;
                self.pairs.clear();
                for l in there {
                    let w: Vec<&str> = l.split(' ').skip(1).collect();
                    let mid = Point2::new(num(w[3]), num(w[4]));
                    let fits = |r: &Region| {
                        let l = &r.outline.sides;
                        let here = l.iter().fold(Point2::ZERO, |m, s| m + s.piece.at(0.5).0 / l.len() as f64);
                        (r.area - num(w[0])).abs() < 1e-6 * (1.0 + r.area) && l.len() == id(w[1]) && r.holes.len() == id(w[2]) && here.dist(mid) < NEAR && ents(&r.ents) == w[5..]
                    };
                    self.pairs.push(r.list.iter().position(fits).ok_or_else(|| format!("no area like {l} in {:?}", r.list.iter().map(|r| (r.area, r.outline.sides.len(), r.holes.len(), ents(&r.ents))).collect::<Vec<_>>()))?);
                }
                // each open place it sees is seen here too, or a narrower one at the same end
                let there: Vec<Vec<f64>> = a.iter().filter_map(|l| l.strip_prefix("gap ")).map(nums).collect();
                for w in &there {
                    let ends = [Point2::new(w[1], w[2]), Point2::new(w[3], w[4])];
                    let at = |p: Point2, q: Point2| p.dist(q) < NEAR;
                    let fits = |g: &Gap| (g.width - w[0]).abs() < NEAR && (at(g.a, ends[0]) && at(g.b, ends[1]) || at(g.a, ends[1]) && at(g.b, ends[0])) || g.width < w[0] && ends.iter().any(|&e| at(g.a, e) || g.other.is_some() && at(g.b, e));
                    if !r.gaps.iter().any(fits) { return Err(format!("no gap like {w:?} in {:?}", r.gaps)); }
                }
                self.more_gaps += r.gaps.len().saturating_sub(there.len());
                self.regions = Some(r);
            }
            "in" => {
                let here = self.regions.as_ref().and_then(|r| r.at(Point2::new(num(w[0]), num(w[1]))));
                same("area at a place", here, usize::try_from(id::<i32>(a[0])).ok().map(|i| self.pairs[i]))?;
            }
            "outline" => {
                let l: Vec<usize> = ids::<usize>(rest).into_iter().map(|i| self.pairs[i]).collect();
                let mut here: Vec<(f64, usize, usize)> = self.regions.as_ref().map_or(vec![], |r| r.merge(&l)).iter().map(|r| (r.area, r.outline.sides.len(), r.holes.len())).collect();
                let mut there: Vec<(f64, usize, usize)> = a.iter().map(|l| { let w: Vec<&str> = l.split(' ').collect(); (num(w[0]), id(w[1]), id(w[2])) }).collect();
                for l in [&mut here, &mut there] { l.sort_by(|a, b| a.0.total_cmp(&b.0)); }
                if here.len() != there.len() || here.iter().zip(&there).any(|(a, b)| (a.0 - b.0).abs() > 1e-6 * (1.0 + a.0) || (a.1, a.2) != (b.1, b.2)) { return Err(differ("merged areas", here, there)); }
            }
            "names" => for l in a {
                let (i, name) = l.split_once(' ').unwrap();
                same(i, if i.starts_with('p') { t.label_point(id(i)) } else { t.label(id(i)) }.english(), name)?;
            },
            "snap" => {
                let v = nums(&w[1..4].join(" "));
                let pen = Pen {
                    draw: match w[0] { "rect" => Draw::Rect, "circle" => Draw::Circle, _ => Draw::Line },
                    from: (w[4] != "-").then(|| pt(t, id(w[4]))), chain: (w[5] != "-").then(|| id(w[5])), ..Pen::default()
                };
                let Some(s) = t.snap(Point2::new(v[0], v[1]), v[2], &pen) else { return same("offers", 0, a.len()) };
                let Some(l) = a.first().and_then(|l| l.strip_prefix("to ")) else { return Err(format!("snap: {s:?}, first version nothing")) };
                let (l, say) = l.split_once(" : ").unwrap_or((l.trim_end_matches(" :"), ""));
                let w: Vec<&str> = l.split(' ').collect();
                same("says", s.words().english(), say)?;
                close("place", s.p.dist(Point2::new(num(w[0]), num(w[1]))), 0.0)?;
                close("radius", s.r.unwrap_or(-1.0), if w[2] == "-" { -1.0 } else { num(w[2]) })?;
                same("point to share", s.join, (w[3] != "-").then(|| id(w[3])))?;
                same("weak", s.weak, w[4] == "weak")?;
                same("holds by", s.cons, a[1..].iter().map(|l| con(l.strip_prefix("con ").unwrap())).collect())?;
            }
            "guess" => {
                let g: Vec<(ConKind, String)> = only(t, &[]).guess(&ids::<EntityId>(rest), None).iter().map(|g| (g.kind, g.say.english().to_string())).collect();
                same("guesses", g, a.iter().map(|l| l.split_once(" : ").unwrap()).map(|(k, say)| (plain(con(k)), say.to_string())).collect())?;
            }
            "ways" => {
                let ways = t.ways();
                let text = |w: &Way| format!("{}. {}", w.say.english(), w.also.english()).trim_end().to_string();
                same("ways", ways.iter().map(text).collect::<Vec<_>>(), a.iter().map(|l| renamed(l.split_once(" : ").unwrap().1.trim_end())).collect())?;
                for (g, l) in ways.iter().zip(a) {
                    let w: Vec<&str> = l.split(' ').collect();
                    same("kind", match g.kind { Motion::Slide { .. } => "slide", Motion::Turn { .. } => "turn", Motion::Grow { .. } => "grow", Motion::Size => "size", Motion::Other => "other" }, w[0])?;
                    close("how far", g.amp, num(w[1]))?;
                    close("where", g.at.dist(Point2::new(num(w[2]), num(w[3]))), 0.0)?;
                    same("how much moves", (g.near, g.ents.len(), g.pts.len()), (id(w[4]), id(w[5]), id(w[6])))?;
                }
            }
            w => panic!("{w} is no question"),
        }
        Ok(())
    }
}
