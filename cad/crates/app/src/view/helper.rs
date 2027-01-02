//! Parts of the cards that several tools share or that only planes, axes, points and patterns have: the sizes of screws and pipes, how a
//! helper lies, and what is different about a single copy.
use ecad_say::{code, Said, say, word};
use super::V;
use super::tool::{set, slot, small_num};
use crate::helpers;
use crate::kit::*;
use crate::num::{How, doc};
use crate::theme::*;
use crate::tools::Slot;
use crate::work::Work;
use app_doc::Step;
use app_doc::steps::*;
use app_doc::tables::{INCHES, PIPES, Pipe, SCREWS, Screw, Sort, USUAL, USUAL_INCH, USUAL_PIPE, pipe, screw};
use app_ui::el::{Put, Side, col, key, row, text};

// ---- sizes of threads ----

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sizes { Metric, Inch, Pipe }
pub fn sizes_of(name: &str) -> Sizes { if pipe(name).is_some() { Sizes::Pipe } else if screw(name).is_some_and(Screw::is_inch) { Sizes::Inch } else { Sizes::Metric } }
/// The size of another kind that comes nearest to this one, so that a change of the kind changes as little as it can.
pub fn like(name: &str, to: Sizes) -> &'static str {
    let wide = screw(name).map(|s| s.d).or(pipe(name).map(|p| p.d));
    let Some(d) = wide else { return match to { Sizes::Metric => USUAL, Sizes::Inch => USUAL_INCH, Sizes::Pipe => USUAL_PIPE } };
    let near = |l: &'static [Screw]| l.iter().min_by(|a, b| (a.d - d).abs().total_cmp(&(b.d - d).abs())).map_or(USUAL, |s| s.name);
    match to { Sizes::Metric => near(&SCREWS), Sizes::Inch => near(&INCHES), Sizes::Pipe => PIPES.iter().filter(|p| p.sort == Sort::G).min_by(|a, b| (a.d - d).abs().total_cmp(&(b.d - d).abs())).map_or(USUAL_PIPE, |p| p.name) }
}
/// Four sizes stand side by side, and the chosen one is always among them. They stay where they are while one of them is chosen.
fn four<X>(l: &[X], i: Option<usize>) -> &[X] {
    let last = l.len().saturating_sub(4);
    let from = match i { Some(i) => i / 4 * 4, None => 0 };
    &l[from.min(last)..]
}
pub fn metric(name: &str) -> &'static [Screw] {
    let i = SCREWS.iter().position(|s| s.name == name).unwrap_or(4);
    let from = match i { 0..3 => 0, 3..7 => 3, 7..11 => 7, _ => SCREWS.len() - 4 };
    &SCREWS[from..from + 4]
}
/// `1/4-20` of `1/4-20 UNC`: how many turns it has says which of the two it is.
fn brief(s: &Screw) -> String { if s.is_inch() { s.name.rsplit_once(' ').map_or(s.name, |n| n.0).into() } else { s.name.into() } }
fn sort_says(s: Sort) -> &'static str { match s { Sort::G => word!("As wide everywhere. It seals with a ring or a washer. Also called BSPP."), Sort::Rc => word!("It gets narrower and seals in the thread itself, with tape or paste. Also called BSPT."), Sort::Npt => word!("The American one. It gets narrower and seals in the thread itself, with tape or paste.") } }

/// What else can stand beside the kinds of sizes, and whether it is chosen.
pub type Beside = Option<(&'static str, bool, Act)>;
/// The choice of a size: which kind, four that are used most, and all of them in a menu that says of each what `told` says.
pub fn sizes(v: &V<'_>, name: &str, own: Beside, told: impl Fn(&str) -> Said, to: impl Fn(&'static str) -> Act) -> El {
    let t = v.t;
    let off = own.as_ref().is_some_and(|o| o.1);
    let kind = sizes_of(name);
    let b = |say: Said, k: Sizes| (None, say, !off && kind == k, to(if kind == k { screw(name).map(|s| s.name).or(pipe(name).map(|p| p.name)).unwrap_or(USUAL) } else { like(name, k) }));
    let mut kinds = vec![b(say!("Metric"), Sizes::Metric), b(say!("Inch"), Sizes::Inch), b(say!("Pipe"), Sizes::Pipe)];
    if let Some((say, on, does)) = own { kinds.push((None, say.into(), on, does)); }
    let mut e = col();
    let k = key(code("all sizes"));
    // the menu holds the kind that is chosen
    let list: Vec<(&'static str, String)> = match kind { Sizes::Metric => SCREWS.iter().map(|s| (s.name, s.name.to_string())).collect(), Sizes::Inch => INCHES.iter().map(|s| (s.name, s.name.to_string())).collect(), Sizes::Pipe => { let sort = pipe(name).map_or(Sort::G, |p| p.sort); PIPES.iter().filter(|p| p.sort == sort).map(|p| (p.name, p.name.to_string())).collect() } };
    let list: Vec<_> = list.into_iter().map(|(n, say)| (say, told(n), !off && n == name, to(n))).collect();
    let all = link(t, say!("All sizes"), act(move |a: &mut crate::app::App| { let l = list.iter().map(|(say, more, on, does)| entry(None, say.clone(), does.clone()).value(more.clone()).on(*on)).collect(); a.open_menu(app_ui::el::To::Key(k), Side::BelowEnd, l); })).id("all sizes").margin(5.0, 0.0, 0.0, 0.0);
    e = e.kid(row().justify(Put::Between).kid(label(t, say!("Size"))).maybe((!off).then_some(all))).kid(seg(t, "sizes", true, kinds));
    if off { return e; }
    let some: Vec<_> = match kind {
        Sizes::Metric => metric(name).iter().map(|s| (None, Said::name(brief(s)), s.name == name, to(s.name))).collect(),
        Sizes::Inch => four(&INCHES, INCHES.iter().position(|s| s.name == name)).iter().take(4).map(|s| (None, Said::name(brief(s)), s.name == name, to(s.name))).collect(),
        Sizes::Pipe => {
            let now = pipe(name).map_or(Sort::G, |p| p.sort);
            let size = pipe(name).map_or("1/4", |p| p.size);
            let of = |s: Sort| -> Vec<&'static Pipe> { PIPES.iter().filter(|p| p.sort == s).collect() };
            let sorts = Sort::ALL.into_iter().map(|s| { let l = of(s); (None, Said::from(s.name()), s == now, to(l.iter().find(|p| p.size == size).or(l.get(2)).map_or(USUAL_PIPE, |p| p.name))) }).collect();
            e = e.kid(seg(t, "pipes", true, sorts).margin(6.0, 0.0, 0.0, 0.0)).kid(para(sort_says(now), size_small(), t.ink3).margin(6.0, 0.0, 0.0, 0.0));
            let l = of(now);
            four(&l, l.iter().position(|p| p.name == name)).iter().take(4).map(|p| (None, Said::same(p.size), p.name == name, to(p.name))).collect()
        }
    };
    e.kid(seg(t, "screw", true, some).margin(6.0, 0.0, 0.0, 0.0))
}
fn size_small() -> app_ui::font::Type { size(13.0) }
/// What a pipe size means, as nobody can measure it on the pipe.
pub fn pipe_told(p: &Pipe) -> Said { say!("{} is the size of the pipe inside. The thread is {} mm wide outside.", p.size, fmt(p.d, 2)) }

// ---- helpers ----

fn kinds<K: PartialEq + Clone + 'static>(t: T, k: &'static str, now: &K, l: &[(Said, K)], put: fn(&mut Does, K)) -> El {
    seg(t, k, true, l.iter().map(|(say, q)| { let q2 = q.clone(); (None, say.clone(), now == q, act(move |a: &mut crate::app::App| { let q = q2.clone(); a.lies_as(move |d| put(d, q)); })) }).collect())
}
fn told(t: T, s: &str) -> El { para(s, size(13.0), t.ink3).margin(6.0, 0.0, 0.0, 0.0) }
fn over(t: T, say: &str) -> El { row().margin(8.0, 0.0, 0.0, 0.0).kid(chip(t, Some("flip"), say, set(|d| if let Some(f) = d.flip_mut() { *f = !*f; }))) }

/// The points that were picked, each with its name and a way to take it out.
fn points(v: &V<'_>, w: &Work, d: &Does, name: &str) -> El {
    let t = v.t;
    let l = helpers::points_in(d);
    let mut e = slot(v, w, d, Slot::Points, name);
    if helpers::points_of(d) > 1 { for (i, p) in l.iter().enumerate() {
        e = e.kid(row().id(("point", i)).min_h(28.0).gap(8.0).kid(text((i + 1).to_string(), small().even()).ink(t.ink3).w(16.0)).kid(line(crate::about::spot_name(w, p), body(), t.ink).grow(1.0))
            .kid(ib_small(t, "close", false, set(move |d| if let Does::Plane(Plane { at, .. }) | Does::Axle(Axle { at, .. }) | Does::Point(Point { at, .. }) = d && i < at.len() { at.remove(i); })).tip(say!("Take it out"), "", "")));
    } }
    e
}

pub fn plane(v: &V<'_>, w: &Work, s: &Step, p: &Plane) -> El {
    let (t, d) = (v.t, &s.does);
    let n = |k: &'static str| doc(s.id, Key::new(k));
    let put: fn(&mut Does, Lies) = |d, q| if let Does::Plane(p) = d { p.how = q; p.flip = false; };
    let e = section(t, true).kid(kinds(t, "lies", &p.how, &[(say!("Offset"), Lies::Off), (say!("3 points"), Lies::Three), (say!("Tangent"), Lies::Touch)], put).margin(4.0, 0.0, 0.0, 0.0))
        .kid(kinds(t, "lies too", &p.how, &[(say!("Midplane"), Lies::Midway), (say!("Across a line"), Lies::Square)], put).margin(6.0, 0.0, 0.0, 0.0));
    match p.how {
        Lies::Off => {
            let turned = w.vals.num(&p.angle).unwrap_or(0.0) != 0.0;
            e.kid(slot(v, w, d, Slot::From, say!("From"))).kid(super::tool::big(v, s.about(Key::new("d")).0, n("d"), None).margin(8.0, 0.0, 0.0, 0.0)).kid(slot(v, w, d, Slot::Dir, say!("Axis"))).kid(small_num(v, s.about(Key::new("angle")).0, n("angle")).margin(6.0, 0.0, 0.0, 0.0))
                .maybe((!turned).then(|| told(t, word!("With an angle it is tilted around this axis."))))
        }
        Lies::Three => e.kid(points(v, w, d, word!("Points"))).maybe((p.at.len() == 3).then(|| over(t, word!("Look the other way")))),
        Lies::Touch => e.kid(slot(v, w, d, Slot::Touch, say!("Round face"))).kid(slot(v, w, d, Slot::From, say!("Parallel to"))).kid(small_num(v, s.about(Key::new("angle")).0, n("angle")).margin(6.0, 0.0, 0.0, 0.0)).kid(over(t, word!("The other side"))),
        Lies::Midway => {
            let level = w.frame(&p.from).zip(p.to.as_ref().and_then(|o| w.frame(o))).is_none_or(|(a, b)| a.z().cross(b.z()).norm() < 1e-9);
            e.kid(slot(v, w, d, Slot::From, say!("First side"))).kid(slot(v, w, d, Slot::By, say!("Second side"))).maybe(p.to.is_some().then(|| over(t, if level { word!("Look the other way") } else { word!("The other angle") })))
        }
        Lies::Square => e.kid(slot(v, w, d, Slot::Line, say!("Edge or line"))).kid(points(v, w, d, word!("At this point"))).maybe((!p.at.is_empty()).then(|| over(t, word!("Look the other way")))),
    }
}
pub fn axle(v: &V<'_>, w: &Work, s: &Step, q: &Axle) -> El {
    let (t, d) = (v.t, &s.does);
    let put: fn(&mut Does, Rod) = |d, k| if let Does::Axle(q) = d { q.how = k; };
    let e = section(t, true).kid(kinds(t, "rod", &q.how, &[(say!("Along"), Rod::Along), (say!("2 points"), Rod::Two)], put).margin(4.0, 0.0, 0.0, 0.0)).kid(kinds(t, "rod too", &q.how, &[(say!("2 planes"), Rod::Cross), (say!("Square to a face"), Rod::Square)], put).margin(6.0, 0.0, 0.0, 0.0));
    let e = match q.how {
        Rod::Along => e.kid(slot(v, w, d, Slot::Line, say!("Round face, edge or line"))),
        Rod::Two => e.kid(points(v, w, d, word!("Points"))),
        Rod::Cross => e.kid(slot(v, w, d, Slot::From, say!("First plane"))).kid(slot(v, w, d, Slot::By, say!("Second plane"))),
        Rod::Square => e.kid(points(v, w, d, word!("Through this point"))).kid(slot(v, w, d, Slot::From, say!("Square to"))),
    };
    e.kid(told(t, word!("Patterns, Revolve, Move and planes can go by it. Nothing of the part changes.")))
}
pub fn point(v: &V<'_>, w: &Work, s: &Step, q: &Point) -> El {
    let (t, d) = (v.t, &s.does);
    let n = |k: &'static str| doc(s.id, Key::new(k));
    let put: fn(&mut Does, Mark) = |d, k| if let Does::Point(q) = d { q.how = k; };
    let e = section(t, true).kid(kinds(t, "mark", &q.how, &[(say!("At a place"), Mark::Off), (say!("Between"), Mark::Between), (say!("Crossing"), Mark::Cross)], put).margin(4.0, 0.0, 0.0, 0.0));
    let e = match q.how {
        Mark::Off => e.kid(points(v, w, d, word!("Measured from"))).kid(label(t, if q.at.is_empty() { say!("Place") } else { say!("Away from there") })).kid(row().gap(8.0).kids(["x", "y", "z"].map(|k| row().even().gap(6.0).kid(text(k.to_uppercase(), size(14.0)).ink(t.ink3)).kid(v.a.num(n(k), "tool", How::Plain).grow(1.0))))),
        Mark::Between => e.kid(points(v, w, d, word!("Points"))),
        Mark::Cross => e.kid(slot(v, w, d, Slot::Line, say!("Edge, line or round face"))).kid(slot(v, w, d, Slot::From, say!("Plane"))),
    };
    let at = w.built.as_ref().and_then(|b| b.dots.get(&s.id)).filter(|_| w.have == w.no && (q.how != Mark::Off || !q.at.is_empty()));
    e.maybe(at.map(|p| kv(t, say!("Is at"), value(t, format!("{}, {}, {}", fmt(p.x, 2), fmt(p.y, 2), fmt(p.z, 2)))).margin(6.0, 0.0, 0.0, 0.0)))
}

// ---- single copies ----

fn copy_name(ring: bool, (a, b): (u32, u32)) -> Said { if ring || b == 0 { say!("Copy {}", a + 1) } else { say!("Copy {}, row {}", a + 1, b + 1) } }
pub fn copies(v: &V<'_>, w: &Work, s: &Step, p: &Pattern) -> El {
    let t = v.t;
    let all = w.copies();
    let ring = matches!(p.how, Array::Ring(_));
    let mut e = section(t, false).kid(head(t, say!("Single copies")));
    let now = w.copy_now();
    if let Some((at, there)) = now {
        let i = p.other.iter().position(|o| o.at == at);
        let mut c = col().pad(10.0, 6.0).margin(2.0, -4.0, 6.0, -4.0).round(R2).fill(t.blue_soft)
            .kid(row().min_h(30.0).gap(8.0).kid(line(copy_name(ring, at), mid(), t.ink).grow(1.0)).kid(ib_small(t, "close", false, act(|a| a.copy_pick(None))).tip(say!("Done with it"), "", "")))
            .kid(switch(t, say!("Leave it out"), !there, act(|a| a.copy_out())).tip(say!("Leave it out"), "Del", say!("The others stay where they are")));
        if there {
            if let Some(i) = i {
                for k in ["x", "y", "z"] { let k = Key(k, i as u32); c = c.kid(small_num(v, s.about(k).0, doc(s.id, k))); }
                let first: usize = p.other[..i].iter().map(|o| o.own.len()).sum();
                for (j, q) in p.other[i].own.iter().enumerate() {
                    let k = Key("own", (first + j) as u32);
                    let name = w.instead(s.id, k.1).and_then(|(of, k)| Some(w.part.step(of)?.about(k).0)).unwrap_or(s.about(k).0);
                    let (of, key, no) = (q.of, q.key.clone(), q.no);
                    c = c.kid(row().gap(4.0).kid(small_num(v, name, doc(s.id, k)).grow(1.0)).kid(ib_small(t, "close", false, set(move |d| if let Does::Pattern(p) = d && let Some(o) = p.other.iter_mut().find(|o| o.at == at) { o.own.retain(|q| !(q.of == of && q.key == key && q.no == no)); })).tip(say!("Like the others"), "", "")));
                }
            }
            let k = key(code("copy sizes"));
            let mut l = row().wrap().gap(6.0).margin(6.0, 0.0, 6.0, 0.0);
            if i.is_none() { l = l.kid(chip(t, Some("move"), say!("Move it"), act(|a| a.copy_move()))); }
            // whole bodies have no numbers here
            if !p.what.is_empty() { l = l.kid(chip(t, None, say!("Its own size"), act(move |a| a.copy_sizes(k))).id("copy sizes")); }
            if i.is_some() { l = l.kid(chip(t, None, say!("Like the others"), act(|a| a.copy_reset()))); }
            c = c.kid(l);
        }
        e = e.kid(c);
    } else { e = e.kid(para(say!("Click a dot on the part to leave that copy out, to move it or to give it another size."), size(13.0), t.ink3)); }
    // those that differ, also when they are hard to find on the part
    let odd: Vec<_> = all.iter().enumerate().filter(|(_, c)| !c.2 || p.other.iter().any(|o| o.at == c.0)).filter(|(_, c)| now.is_none_or(|n| n.0 != c.0)).collect();
    if !odd.is_empty() { e = e.kid(row().wrap().gap(6.0).margin(6.0, 0.0, 0.0, 0.0).kids(odd.into_iter().map(|(i, c)| chip(t, Some(if c.2 { "settings" } else { "eyeoff" }), &copy_name(ring, c.0), act(move |a| a.copy_pick(Some(i))))))); }
    if !p.skip.is_empty() || p.other.iter().any(|o| !helpers::same_again(o)) { e = e.kid(row().margin(8.0, 0.0, 0.0, 0.0).kid(link(t, say!("Make all alike again"), act(|a| { a.copy_pick(None); a.alter_tool(|d| if let Does::Pattern(p) = d { p.skip.clear(); p.other.clear(); }); })))); }
    e
}
