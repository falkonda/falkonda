//! The page for tolerance stack-ups: how large the gap gets, whether it fits, and the sizes that make it, each with its tolerance to type over.
use ecad_say::{Said, say};
use super::Asm;
use super::stack_tol::From;
use super::stack::{Answer, Line, Page, Row, Same, World, of_you};
use crate::app::App;
use crate::kit::*;
use crate::theme::*;
use crate::view::V;
use crate::view::marks::{Ink, Plate};
use crate::view::right::{frame, title};
use app_doc::stack::{Lies, Made, Stack};
use app_ui::el::{Cursor, Field, Put, Side, To, col, draw, field, icon, row, text};
use app_ui::geom::{pt, rect};
use std::rc::Rc;

/// ±0.1, +0.14 / 0, or H7.
pub fn says(up: f64, lo: f64, fit: &str) -> String {
    let n = |v: f64| if v > 0.0 { format!("+{}", fmt(v, 4)) } else { fmt(v, 4) };
    if !fit.is_empty() { fit.into() } else if (up + lo).abs() < 1e-9 { format!("±{}", fmt(up, 4)) } else { format!("{} / {}", n(up), n(lo)) }
}
/// How many do not fit, as people say it.
pub fn of_many(f: f64) -> Said {
    if f >= 0.9995 { return say!("none of them fits"); }
    if f >= 0.01 { return say!("{} of 1,000 do not fit", (f * 1e3).round()); }
    if f >= 0.000_95 { return say!("{} of 1,000 do not fit", fmt(f * 1e3, 1)); }
    let m = f * 1e6;
    if m >= 9.5 { return say!("{} of a million do not fit", m.round()); }
    if m >= 0.05 { return if (m - 1.0).abs() < 0.05 { say!("1 of a million does not fit") } else { say!("{} of a million do not fit", fmt(m, 1)) }; }
    say!("fewer than 1 of ten million do not fit")
}
pub fn size_of(r: &Row) -> Said { if r.what == "Diameter" { Said::measure(format!("⌀{}", fmt(r.size, 3))) } else if r.size < 1e-9 { Said::known(r.what) } else { Said::known(r.what).then(Said::measure(fmt(r.size, 3)), " ") } }
/// The size that matters most, with its share.
pub fn most(a: &Answer) -> Option<&Same> { a.keys.iter().filter(|k| k.row.share > 0.0).max_by(|x, y| x.row.share.total_cmp(&y.row.share)) }
/// The size that is best changed when the gap has to be another one: a length that is made here, the largest of them.
pub fn to_change(a: &Answer) -> Option<(&Row, f64)> { a.keys.iter().map(|k| (&k.row, k.times)).filter(|(r, n)| *n == 1 && !r.tol.fixed && matches!(r.what, "Length" | "Face to axis") && r.slope.abs() > 0.5).max_by(|x, y| x.0.size.total_cmp(&y.0.size)).map(|r| (r.0, r.0.slope)) }

pub fn panel(v: &mut V<'_>, a: &Asm) -> El {
    let t = v.t;
    let Some(p) = &a.stack else { return row() };
    let under = Some(para(say!("Does it still fit when every part is a bit off?"), body(), t.ink2));
    let mut l = vec![title(t, Some("stack"), say!("Tolerance stack-up"), under)];
    if p.picking { l.push(picking(t, a, p)); if !a.doc.stacks.list.is_empty() { l.push(gaps(t, a, p)); } return frame(t, "right-stack", l, None); }
    if a.doc.stacks.list.len() > 1 { l.push(gaps(t, a, p)); }
    let Some(s) = p.id.and_then(|i| a.doc.stacks.get(i)) else { return frame(t, "right-stack", l, None) };
    l.push(asked(t, s));
    match p.answer() {
        None => l.push(section(t, false).kid(check(t, Mood::Plain, if v.a.shapes_busy() > 0 { say!("Building the parts") } else { say!("Looking for the sizes in between") }, None))),
        Some(Err(e)) => l.push(section(t, false).kid(note(t, Mood::Warn, e, vec![chip(t, None, say!("Pick two other faces"), act(|a| a.stack_new()))])).maybe((!s.skip.is_empty()).then(|| again(t, s.skip.len())))),
        Some(Ok(r)) => if let Some(w) = &p.world { l.push(result(t, s, r, w)); if let Some(e) = mending(t, s, r, w) { l.push(e); } l.push(sizes(t, s, p, r, w)); }
    }
    l.push(how(t, a, s));
    let foot = row().gap(8.0).kid(btn(t, Some("plus"), say!("New gap"), Look::Plain, act(|a| a.stack_new())).id("stack-new")).kid(off(btn(t, Some("export"), say!("Save table"), Look::Plain, act(|a| a.stack_save())).id("stack-save").tip(say!("Save as table"), "", say!("Every size with its tolerance, as CSV for a spreadsheet")), p.good().is_none()));
    frame(t, ("right-stack", s.id), l, Some(foot))
}
fn again(t: T, n: usize) -> El { check(t, Mood::Plain, say!("You left out {n} place where parts touch|You left out {n} places where parts touch"), Some(link(t, say!("Take them back"), act(|a| a.stack_set(|s| s.skip.clear()))))) }

fn picking(t: T, a: &Asm, p: &Page) -> El {
    let name = |h: &super::stack::Held| a.pieces.get(h.piece).map_or(Said::default(), |q| a.name(q.comp));
    section(t, true).kid(head(t, say!("Between which two faces?")))
        .kid(pick_field(t, "stack-first", t.blue, p.first.as_ref().map_or(say!("Click the first face"), name), p.first.is_none(), p.first.is_none(), act(|a| a.stack_new()), None))
        .kid(pick_field(t, "stack-second", t.blue, say!("Click the second face"), true, p.first.is_some(), nothing(), None).margin(6.0, 0.0, 8.0, 0.0))
        .kid(para(say!("Two walls with a gap between them, or a pin and the hole it has to go into. The sizes in between are found by themselves. If one of them is inside, open a section with X first."), body(), t.ink2))
}
fn gaps(t: T, a: &Asm, p: &Page) -> El {
    let mut e = col().pads(4.0, 8.0, 10.0, 8.0);
    for s in &a.doc.stacks.list {
        let (id, on) = (s.id, !p.picking && p.id == Some(s.id));
        let has = s.min.is_some() || s.max.is_some();
        let m = match p.answers.get(&id).map(|a| &a.1) { Some(Ok(_)) if !has => Mood::Plain, Some(Ok(r)) => if r.fits { Mood::Good } else { Mood::Bad }, Some(Err(_)) => Mood::Warn, None => Mood::Plain };
        let r = row().id(("stack-gap", id)).min_h(34.0).pad(8.0, 0.0).gap(8.0).round(R2).cursor(Cursor::Hand).click(act(move |a| a.stack_show(id))).kid(sign(t, m)).kid(line(s.name.clone(), if on { bold() } else { body() }, if on { t.blue_ink } else { t.ink }).grow(1.0));
        e = e.kid(if on { r.fill(t.blue_soft) } else { r.hover(t.hover) });
    }
    e
}
/// A line to type in. What is typed is taken when one leaves it or presses Enter.
fn typed(t: T, id: impl std::hash::Hash, now: String, hint: Said, take: impl Fn(&mut App, &str) + 'static) -> El {
    let old = now.clone();
    let take = Rc::new(take);
    let end = move |w: String| { let (take, old) = (take.clone(), old.clone()); act(move |a: &mut App| if w.trim() != old { take(a, w.trim()); }) };
    let f = field(Field { text: now, hint, ty: body(), color: t.ink, hint_color: t.ink3, mark: t.blue_soft, put: Put::Start, change: None, enter: Some(Rc::new(end.clone())), leave: Some(Rc::new(end)), cancel: Some(act(|a| a.focus = None)) }).h(30.0).grow(1.0);
    row().h(32.0).pad(8.0, 0.0).round(R2).fill(t.field).ring(0.5, t.line).kid(f.id(id))
}
fn number(w: &str) -> Result<Option<f64>, Said> { if w.is_empty() { return Ok(None); } w.replace('−', "-").replace(',', ".").trim_end_matches("mm").trim().parse::<f64>().ok().filter(|v| v.is_finite()).map(Some).ok_or_else(|| say!("\"{w}\" is no number")) }
fn asked(t: T, s: &Stack) -> El {
    let id = s.id;
    let shown = |v: Option<f64>| v.map_or(String::new(), |v| fmt(v, 4));
    let end = |which: &'static str, now: Option<f64>, set: fn(&mut Stack, Option<f64>)| typed(t, (which, id), shown(now), say!("any"), move |a, w| match number(w) { Ok(v) => a.stack_set(|s| set(s, v)), Err(e) => a.tell(e, None) }).grow(1.0);
    let rule = s.out.map_or_else(|| say!("Every single one"), |n| if n < 0.1 { say!("All but {} of a million", fmt(n * 1e3, 1)) } else { say!("All but {} of 1,000", fmt(n, 1)) });
    section(t, true)
        .kid(row().gap(6.0).kid(typed(t, ("stack-name", id), s.name.clone(), say!("What it is"), |a, w| { let w = w.to_string(); a.stack_set(|s| s.name = w); }).grow(1.0)).kid(ib(t, "trash", false, act(|a| a.stack_drop())).id("stack-drop").tip(say!("Stop watching this gap"), "", "")))
        .kid(row().gap(8.0).margin(8.0, 0.0, 0.0, 0.0).kid(line(say!("Gap from"), body(), t.ink2)).kid(end("stack-min", s.min, |s, v| s.min = v)).kid(line(say!("to"), body(), t.ink2)).kid(end("stack-max", s.max, |s, v| s.max = v)).kid(line(say!("mm"), body(), t.ink2)))
        .kid(row().gap(8.0).margin(8.0, 0.0, 0.0, 0.0).kid(line(say!("It has to fit for"), body(), t.ink2).shrink(0.0)).kid(select(t, "stack-rule", None, rule, 32.0, |a, k| {
            let now = a.stack_now().and_then(|s| s.out);
            let one = |name: Said, hint: Said, n: Option<f64>| entry(None, name, act(move |a| a.stack_set(|s| s.out = n))).hint(hint).on(now == n);
            a.open_menu(To::Key(k), Side::Below, vec![one(say!("Every single one"), say!("Whatever comes together. The safest, and dear"), None), one(say!("All but 3 of 1,000"), say!("Usual for a few pieces"), Some(3.0)), one(say!("All but 1 of 10,000"), say!("For a series"), Some(0.1)), one(say!("All but 1 of a million"), say!("Where one that does not fit is dear"), Some(0.001))]);
        }).grow(1.0)))
}
fn result(t: T, s: &Stack, a: &Answer, w: &World) -> El {
    let mm = |v: f64| fmt(v, 3);
    let want = super::stack::want(s);
    let has = s.min.is_some() || s.max.is_some();
    let mut e = section(t, false).kid(row().align(Put::End).gap(8.0).min_h(40.0).kid(text(Said::measure(format!("{} mm", mm(a.chain.gap))), size(24.0).weight(600).even()).ink(t.ink)).kid(line(if a.step { say!("step, as drawn") } else { say!("gap, as drawn") }, body(), t.ink3).margin(0.0, 0.0, 3.0, 0.0)));
    e = e.kid(if !has { check(t, Mood::Plain, say!("Say above how small or large it may be, and it is checked"), None) } else if a.fits { check(t, Mood::Good, match s.out { None => say!("It always fits"), Some(_) => up(of_many(a.fails)) }, None) } else if s.out.is_none() && a.fails < 1e-7 { check(t, Mood::Bad, say!("It fits nearly always, but not when everything comes together"), None) } else { check(t, Mood::Bad, if a.fails > 0.5 { say!("It does not fit: {}", of_many(a.fails)) } else { say!("It does not always fit: {}", of_many(a.fails)) }, None) });
    let mut said: Vec<(Mood, Said)> = vec![];
    for l in &a.lines {
        let Line::Play { hole, pin, jams, .. } = l else { continue };
        if *jams < 1e-6 { continue; }
        // a dowel pin, and two fits that somebody chose, may well be meant to be pressed in
        let meant = w.infos[pin.unit].norm.as_ref().and_then(|n| n.family()).is_some_and(|f| f.group == app_doc::norms::Group::Pins) || [hole, pin].iter().all(|r| matches!(r.tol.from, From::You | From::Drawing) && !r.tol.fit.is_empty());
        let q = if meant { (Mood::Plain, say!("The pin ⌀{} is pressed into its hole where it comes out wider", mm(pin.size))) } else { (Mood::Warn, say!("The pin ⌀{} does not always go into its hole ⌀{}: {}", mm(pin.size), mm(hole.size), of_many(*jams))) };
        if !said.contains(&q) { said.push(q); }
    }
    for (m, q) in said { e = e.kid(check(t, m, q, None)); }
    let (curve, worst, usual) = (a.chain.curve(72), a.worst, a.usual);
    let top = curve.iter().fold(0.0f64, |m, c| m.max(c.1));
    if top > 0.0 && curve.len() > 1 {
        let (lo, hi) = (curve[0].0, curve[curve.len() - 1].0);
        // a limit far away would make the curve a needle: then there is plenty of room, and it stays out of the picture
        let far = 1.5 * (hi - lo);
        let marks: Vec<f64> = [want.min, want.max].into_iter().flatten().filter(|m| (lo - far..=hi + far).contains(m)).collect();
        let (lo, hi) = marks.iter().fold((lo, hi), |r, m| (r.0.min(*m), r.1.max(*m)));
        let pad = 0.03 * (hi - lo);
        let (lo, hi) = (lo - pad, hi + pad);
        e = e.kid(draw(move |b, n| {
            let r = n.r;
            let base = r.bottom() - 1.0;
            let x = |v: f64| r.x + ((v - lo) / (hi - lo)) as f32 * r.w;
            let step = (r.w * (curve[1].0 - curve[0].0) as f32 / (hi - lo) as f32).max(1.0);
            for (c, d) in &curve { let h = (d / top) as f32 * (r.h - 6.0); if h < 0.4 { continue; } let bad = want.min.is_some_and(|m| *c < m) || want.max.is_some_and(|m| *c > m); b.fill(rect(x(*c) - step / 2.0, base - h, (step - 0.6).max(0.7), h), 0.0, if bad { t.red } else { t.blue }); }
            b.fill(rect(r.x, base, r.w, 1.0), 0.0, t.line);
            for &m in &marks { b.fill(rect(x(m) - 0.75, r.y, 1.5, r.h), 0.0, t.red); }
            for m in [worst.0, worst.1] { b.fill(rect(x(m) - 0.75, base - 9.0, 1.5, 9.0), 0.0, t.ink2); }
        }).h(74.0).margin(8.0, 0.0, 4.0, 0.0).tip(say!("How often each gap comes out"), "", say!("Red does not fit. The short lines are the smallest and the largest there can be")));
    }
    let both = |p: (f64, f64)| value(t, say!("{} to {} mm", mm(p.0), mm(p.1)));
    e = e.kid(kv(t, say!("Worst case"), both(worst)).tip(say!("The smallest and the largest there can be"), "", say!("Every size at the end that is worst, all at once"))).kid(kv(t, say!("997 of 1,000"), both(usual)).tip(say!("All but 3 of 1,000"), "", say!("As they come out when many are made: hardly ever is everything at its end at once")));
    e.maybe(most(a).map(|k| para(say!("{} matters most:\u{a0}{}\u{a0}%", size_of(&k.row), (k.row.share * 100.0).round()), body(), t.ink2).margin(4.0, 0.0, 0.0, 0.0)))
}
fn up(s: Said) -> Said { crate::about::up(s) }

/// What can be done when it does not fit.
fn mending(t: T, s: &Stack, a: &Answer, w: &World) -> Option<El> {
    if s.min.is_none() && s.max.is_none() { return None; }
    let m = a.mend.as_ref()?;
    let mut e = section(t, false).kid(head(t, say!("How it fits")));
    if m.shift_does && let Some((r, slope)) = to_change(a) {
        let to = (r.size + m.shift / slope) * 1e3;
        let to = if m.shift / slope > 0.0 { to.ceil() } else { to.floor() } / 1e3;
        e = e.kid(check(t, Mood::Good, say!("For free: make {} of {} {} mm instead of {}", Said::known(r.what).inside(), w.infos[r.unit].name, fmt(to, 3), fmt(r.size, 3)), None));
    }
    if m.fails { return Some(e.kid(check(t, Mood::Warn, if m.shift_does { say!("Tighter tolerances alone do not do it") } else { say!("Even the finest usual tolerances do not do it. Make the gap larger, or let fewer parts come together here") }, None))); }
    for q in &m.tighter {
        let Some(k) = a.keys.get(q.same) else { continue };
        e = e.kid(row().min_h(30.0).gap(8.0).kid(col().grow(1.0).kid(line(if k.times > 1 { Said::name(format!("{} × ", k.times)).then(w.infos[k.row.unit].name.clone(), "") } else { w.infos[k.row.unit].name.clone() }, body(), t.ink)).kid(line(size_of(&k.row), small(), t.ink3))).kid(text(Said::measure(says(k.row.tol.up, k.row.tol.lo, &k.row.tol.fit)), body().even()).ink(t.ink3)).kid(icon("right", 14.0).ink(t.ink3)).kid(text(Said::measure(says(q.up, q.lo, "")), bold().even()).ink(t.ink)));
    }
    let (n, x) = (m.tighter.len(), m.tighter.iter().map(|q| q.times).fold(0.0, f64::max));
    Some(e.kid(row().margin(8.0, 0.0, 0.0, 0.0).kid(btn(t, Some("check"), say!("Make it fit"), Look::Main, act(|a| a.stack_mend())).id("stack-mend"))).kid(para(say!("The cheapest way: {n} tolerance tighter. Keeping it costs about {} times as much as before.|The cheapest way: {n} tolerances tighter. Keeping the finest of them costs about {} times as much as before.", fmt(x, 1)), small(), t.ink3).margin(6.0, 0.0, 0.0, 0.0)))
}

fn bar(t: T, share: f64) -> El { draw(move |b, n| { let h = (n.r.h * share.clamp(0.0, 1.0) as f32).max(if share > 0.0 { 2.0 } else { 0.0 }); b.fill(n.r, 2.0, t.line2); b.fill(rect(n.r.x, n.r.bottom() - h, n.r.w, h), 2.0, t.blue); }).size(4.0, 34.0).shrink(0.0) }
/// A size with its tolerance.
fn size_row(t: T, id: u32, r: &Row, share: Option<f64>, name: Said) -> El {
    let (same, now, old) = (r.same, says(r.tol.up, r.tol.lo, &r.tol.fit), r.size);
    let hint = says(r.tol.up, r.tol.lo, "");
    let f = typed(t, ("stack-tol", id, same, r.what, (old * 1e6) as i64), now, Said::default(), move |a, w| a.stack_type(same, w)).w(116.0).shrink(0.0);
    let f = if of_you(&r.tol) { f.ring(1.0, t.blue_line) } else { f };
    let why = if r.tol.fit.is_empty() { r.tol.why.clone() } else { say!("{}: {hint} mm", r.tol.why) };
    row().min_h(44.0).gap(9.0).kid(share.map_or_else(|| row().w(4.0).shrink(0.0), |s| bar(t, s)))
        .kid(col().grow(1.0).kid(line(name, body(), t.ink)).kid(line(size_of(r), small(), t.ink2))).kid(f.tip(say!("How far it may be off"), "", why.then(say!("Write 0.1, +0.1 -0.05, or a fit such as H7. Empty takes the usual one"), "\n")))
}
fn sizes(t: T, s: &Stack, p: &Page, a: &Answer, w: &World) -> El {
    let mut e = col().pads(6.0, 8.0, 12.0, 8.0).line_top(t.line2).kid(head(t, say!("The sizes in between")).pad(8.0, 0.0));
    let n = |u: usize| w.infos[u].name.clone();
    if a.turns { e = e.kid(check(t, Mood::Plain, if a.held.is_empty() { say!("Joints turn when these sizes change, so it was worked out with them") } else { say!("Joints turn when these sizes change, so it was worked out with them. {} stays where it stands now", Said::join(a.held.iter().cloned(), ", ")) }, None).pad(8.0, 4.0)); }
    for (i, l) in a.lines.iter().enumerate() {
        let on = p.look == Some(i);
        let wrap = |k: El| { let r = k.id(("stack-line", i)).pad(8.0, 3.0).round(R2).cursor(Cursor::Hand).click(act(move |a| { let on = a.stack().and_then(|p| p.look) == Some(i); a.stack_look((!on).then_some(i)); })); if on { r.fill(t.blue_soft) } else { r.hover(t.hover) } };
        e = e.kid(match l {
            Line::Size(r) => wrap(size_row(t, s.id, r, Some(r.share), n(r.unit))),
            Line::Play { hole, pin, lies, at, share, room, .. } => {
                let (at, name) = (at.clone(), match lies { Lies::Any => say!("lies anywhere"), Lies::Middle => say!("lies in the middle"), Lies::Wide => say!("makes the gap larger"), Lies::Tight => say!("makes the gap smaller") });
                let now = lies.clone();
                wrap(col().gap(2.0)
                    .kid(row().min_h(32.0).gap(9.0).kid(bar(t, *share).size(4.0, 26.0)).kid(col().grow(1.0).kid(line(say!("Play in the hole"), body(), t.ink)).kid(line(say!("up to {} mm to each side", fmt(room.max(0.0), 3)), small(), t.ink2)))
                        .kid(chip(t, Some("down"), name, act(move |a| { let at = at.clone(); let now = now.clone(); let one = |name: Said, hint: Said, l: Lies| { let (at, on) = (at.clone(), now == l); entry(None, name, act(move |a| a.stack_lean(at.clone(), l.clone()))).hint(hint).on(on) }; let menu = vec![one(say!("It lies anywhere"), say!("As it comes"), Lies::Any), one(say!("It lies in the middle"), say!("It centres itself, or is put there"), Lies::Middle), one(say!("It makes the gap larger"), say!("Something pushes it to that side"), Lies::Wide), one(say!("It makes the gap smaller"), say!("Something pushes it to that side"), Lies::Tight)]; a.open_menu(To::Key(app_ui::el::key(("stack-lies", i))), Side::BelowEnd, menu); })).id(("stack-lies", i))))
                    .kid(size_row(t, s.id, hole, None, say!("Hole in {}", n(hole.unit)))).kid(size_row(t, s.id, pin, None, n(pin.unit))))
            }
            Line::Touch { a, b } => { let (a, b) = (*a, *b); wrap(row().min_h(28.0).gap(9.0).kid(row().w(4.0).shrink(0.0)).kid(line(say!("{} touches {}", n(a.0), n(b.0)), small(), t.ink3).grow(1.0)).kid(ib_small(t, "close", false, act(move |q| q.stack_skip(a, b))).id(("stack-skip", i)).tip(say!("They do not hold each other"), "", say!("The sizes are looked for along another way")))) }
            Line::Joint { gap, .. } => wrap(row().min_h(28.0).gap(9.0).kid(row().w(4.0).shrink(0.0)).kid(line(if gap.abs() < 1e-6 { say!("Held by a joint, nothing touches") } else { say!("A joint keeps {} mm, taken as exact", fmt(gap.abs(), 3)) }, small(), t.ink3).grow(1.0))),
        });
    }
    if !s.skip.is_empty() { e = e.kid(again(t, s.skip.len()).pad(8.0, 4.0)); }
    e.kid(para(say!("The bars show how much each one matters. Click a line to see its faces."), small(), t.ink3).margin(6.0, 8.0, 0.0, 8.0))
}
fn how(t: T, a: &Asm, s: &Stack) -> El {
    let made = |m: &Made| match m { Made::Usual => say!("As usual"), Made::Well => say!("Well made"), Made::Drifts => say!("Drifting"), Made::Even => say!("Anything allowed") };
    let class = |c: &str| match c { "f" => say!("Fine (f)"), "c" => say!("Coarse (c)"), "v" => say!("Very coarse (v)"), _ => say!("Medium (m)") };
    section(t, false).kid(head(t, say!("How parts are made")))
        .kid(row().min_h(36.0).gap(8.0).kid(line(say!("Spread"), body(), t.ink2).w(96.0).shrink(0.0)).kid(select(t, "stack-made", None, made(&s.made), 32.0, move |a, k| {
            let now = a.stack_now().map(|s| s.made.clone()).unwrap_or(Made::Usual);
            let one = |m: Made, hint: Said| { let on = now == m; entry(None, made(&m), act(move |a| { let m = m.clone(); a.stack_set(|s| s.made = m); })).hint(hint).on(on) };
            a.open_menu(To::Key(k), Side::Below, vec![one(Made::Usual, say!("Most lie near the middle, 3 of 1,000 outside (Cp 1)")), one(Made::Well, say!("With room to both sides (Cp 1.33)")), one(Made::Drifts, say!("The middle wanders, as tools wear (1.5 times wider)")), one(Made::Even, say!("Any size within its tolerance is as likely"))]);
        }).grow(1.0)))
        .kid(row().min_h(36.0).gap(8.0).kid(line(say!("Other sizes"), body(), t.ink2).w(96.0).shrink(0.0)).kid(select(t, "stack-class", None, class(&a.doc.stacks.class), 32.0, move |a, k| {
            let now = a.asm().map_or(String::new(), |a| a.doc.stacks.class.clone());
            let one = |c: &'static str| entry(None, class(c), act(move |a| a.stack_edit(|s| { let is = s.class != c; s.class = c.into(); is }))).on(now == c);
            a.open_menu(To::Key(k), Side::Below, ["f", "m", "c", "v"].map(one).into());
        }).grow(1.0)).tip(say!("Sizes that say nothing"), "", say!("ISO 2768, for parts without a drawing. A drawing, a norm or what you type here comes first")))
}

/// The gap as a line on the stage, and what to click.
pub fn overlay(v: &mut V<'_>, plate: &mut Plate) {
    let (a, t) = (v.a, v.t);
    let (Some(w), Some(p)) = (a.work(), a.stack()) else { return };
    if p.picking {
        let words = if p.hot.is_some() { if p.first.is_some() { say!("To this face") } else { say!("From this face") } } else { return };
        crate::view::stage::tag(v, plate, a.at.unwrap_or(plate.room.mid()) + pt(20.0, 24.0), words);
        return;
    }
    let Some(r) = p.good() else { return };
    let (x, y) = (w.seen_at(r.ends.0), w.seen_at(r.ends.1));
    let ink = if a.stack_now().is_some_and(|s| s.min.is_some() || s.max.is_some()) && !r.fits { t.red } else { t.blue };
    plate.line(vec![x, y], 2.0, ink, false);
    for q in [x, y] { plate.inks.push(Ink::Dot(q, 3.5, ink)); }
    crate::view::stage::tag(v, plate, (x + y) * 0.5 + pt(14.0, 12.0), say!("{} mm, {} to {}", fmt(r.chain.gap, 3), fmt(r.worst.0, 3), fmt(r.worst.1, 3)));
}
pub fn bar_at_foot(t: T, p: &Page) -> Option<El> { p.picking.then(|| row().abs(Some(0.0), None, Some(0.0), Some(16.0)).justify(Put::Center).through().kid(row().h(38.0).pad(14.0, 0.0).round(R3).floats(t).through().kid(line(if p.first.is_none() { say!("Click the face where the gap begins") } else { say!("Now click the face where it ends") }, mid(), t.ink)))) }
pub fn hint(p: &Page) -> Said { if p.picking { say!("**Click** two faces, **X** opens a section, **Esc** leaves") } else { say!("**Click** a line at the right to see its faces, **Esc** leaves") } }
