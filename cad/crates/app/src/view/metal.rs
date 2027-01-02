//! The page that shows a sheet flat: its size, the bends, what a press would trip over, and the files for the workshop.
use ecad_say::{Said, say};
use super::V;
use super::marks::{Mark, Plate};
use super::right::{frame, title};
use crate::app::App;
use crate::kit::*;
use crate::metal::{Page, numbers, way};
use crate::num::{How, N};
use crate::theme::*;
use super::paper::write_in;
use app_doc::materials::material;
use app_doc::metal::{Chart, Gives};
use app_engine::metal::{Blank, Trouble, points};
use app_engine::press::{MOST, PUNCHES, force};
use app_ui::el::{Cursor, Drag, Phase, Put, col, draw, icon, row, text};
use app_ui::geom::{pt, rect};
use kern_math::Vec2;

fn blank(p: &Page) -> Option<&Blank> { if let Some(Ok(b)) = &p.blank { Some(b) } else { None } }
fn ends(p: &Page) -> f64 { p.goal().unwrap_or(p.fold) }

pub fn strip(v: &V<'_>, r: El, tool: &dyn Fn(&'static str, Said, bool, Act) -> El, rule: &dyn Fn() -> El) -> El {
    let Some(p) = v.a.laid() else { return r };
    let (some, press) = (blank(p).is_some_and(|b| !b.bends.is_empty()), p.stroke.is_some());
    let up = !press && ends(p) > 0.5;
    let strokes = p.plan().is_some_and(|q| !q.strokes.is_empty());
    r.kid(tool("left", say!("Back to the part"), false, act(|a| a.close_flat())).id("flat-back").tip(say!("Back to the part"), "Esc", "")).kid(rule())
        .kid(off(tool("flat", say!("Flat"), !up && !press, act(|a| a.flat_fold(0.0))).id("flat-flat").tip(say!("Flat"), "Space", say!("As it is cut, before it is bent")), !some))
        .kid(off(tool("fold", say!("Bent"), up, act(|a| a.flat_fold(1.0))).id("flat-bent").tip(say!("Bent"), "Space", say!("As it is in the end")), !some))
        .kid(off(tool("brake", say!("In the press"), press, act(move |a| if press { a.flat_fold(0.0) } else { a.flat_stroke(Some(0)) })).id("flat-press").tip(say!("In the press"), "", say!("The order of the bends: one stroke of the press brake after the other, with its tools")), !strokes)).kid(rule())
        .kid(off(tool("flip", say!("Turn over"), false, act(|a| a.flat_over())).id("flat-over").tip(say!("Turn over"), "", say!("The other side comes up: what went up goes down")), blank(p).is_none()))
        .kid(off(tool("plane", say!("Face that stays"), p.hand, act(|a| a.flat_hand())).id("flat-stays").tip(say!("Face that stays"), "", say!("Everything else is laid down around it")), !some))
        .kid(rule()).kid(tool("info", say!("How to"), false, act(|a| a.open_guide("parts/sheet-metal.md"))).tip(say!("How to"), "F1", say!("Sheet metal, step by step")))
}
pub fn hint(a: &App) -> Said {
    let Some(p) = a.laid() else { return Said::default() };
    if let Some(i) = p.stroke { return say!("Stroke {} of {}. **Down** and **Up** go to the next, **Space** shows it again, **Esc** leaves the press", i + 1, p.plan().map_or(0, |q| q.strokes.len())); }
    if p.hand { return say!("**Click** the flat face that stays where it is. **Esc** leaves it"); }
    if blank(p).is_none() { return say!("**Esc** goes back to the part"); }
    if blank(p).is_some_and(|b| b.bends.is_empty()) { return say!("**Enter** saves it for the laser, **Esc** goes back to the part"); }
    say!("**Click** a bend to see its numbers, **Space** folds it up and lays it flat, **Enter** saves it for the laser")
}

/// The slider between flat and bent.
pub fn bar(v: &V<'_>) -> Option<El> {
    let (p, t) = (v.a.laid()?, v.t);
    blank(p).filter(|b| !b.bends.is_empty())?;
    let f = p.fold as f32;
    let e = draw(move |b, n| {
        let (x0, x1, y) = (n.r.x + 8.0, n.r.right() - 8.0, n.r.mid().y);
        let x = x0 + (x1 - x0) * f;
        b.fill(rect(x0, y - 1.5, x1 - x0, 3.0), 1.5, t.line);
        b.fill(rect(x0, y - 1.5, x - x0, 3.0), 1.5, t.blue);
        b.disc(pt(x, y), 7.0, t.field, 1.5, t.blue);
    }).id("fold").size(220.0, 26.0).cursor(Cursor::Slide).drag(|d: Drag| Some(act(move |a| if d.phase == Phase::Move { a.flat_slide(f64::from((d.at.x - d.r.x - 8.0) / (d.r.w - 16.0))); }))).steps(|n| Some(act(move |a| { let now = a.laid().map_or(0.0, |p| p.fold); a.flat_slide(now + n * 0.05); }))).named(say!("Between flat and bent")).holds(format!("{} %", fmt(f64::from(f) * 100.0, 0)));
    let press = p.stroke.is_some();
    let end = |name: Said, to: f64| text(name, mid()).ink(if (p.fold - to).abs() < 0.01 { t.ink } else { t.ink3 }).cursor(Cursor::Hand).click(act(move |a| if press { a.flat_slide(to) } else { a.flat_fold(to) }));
    if let (Some(i), Some(q)) = (p.stroke, p.plan()) {
        let n = q.strokes.len();
        let go = |ic: &'static str, tip: Said, key: &'static str, j: usize| ib_small(t, ic, false, act(move |a| a.flat_stroke(Some(j)))).tip(tip, key, "");
        return Some(row().abs(Some(0.0), None, Some(0.0), Some(16.0)).justify(Put::Center).through().kid(row().h(42.0).pad(14.0, 0.0).gap(12.0).round(R3).floats(t).solid()
            .kid(off(go("left", say!("The bend before"), "Up", i.saturating_sub(1)), i == 0)).kid(text(say!("{} of {n}", i + 1), mid().even()).ink(t.ink)).kid(off(go("right", say!("The next bend"), "Down", (i + 1).min(n - 1)), i + 1 == n)).kid(e)
            .kid(btn(t, None, say!("Leave the press"), Look::Quiet, act(|a| a.flat_fold(0.0))))));
    }
    Some(row().abs(Some(0.0), None, Some(0.0), Some(16.0)).justify(Put::Center).through().kid(row().h(42.0).pad(14.0, 0.0).gap(12.0).round(R3).floats(t).solid().kid(end(say!("Flat"), 0.0)).kid(e).kid(end(say!("Bent"), 1.0))))
}

/// The sizes of the blank and its bend lines, while it lies flat.
pub fn over(v: &mut V<'_>, plate: &mut Plate) {
    let (a, t) = (v.a, v.t);
    let (Some(p), Some(w)) = (a.laid(), a.work()) else { return };
    let Some(b) = blank(p).filter(|_| p.stroke.is_none() && p.fold < 1e-6 && w.flight.is_none()) else { return };
    let mut list = vec![];
    for (i, q) in b.bends.iter().enumerate() {
        let on = p.pick == Some(i) || p.hot_bend() == Some(i);
        for l in &q.at { if let (Some(x), Some(y)) = (a.flat_at(l.0), a.flat_at(l.1)) { list.push(Mark::Path { pts: vec![x, y], dash: true, c: if q.up { t.blue } else { t.teal }, w: if on { 2.6 } else { 1.6 } }); } }
    }
    for q in &b.forms { let pts: Vec<_> = points(&q.ring, 0.05).into_iter().filter_map(|p| a.flat_at(p)).collect(); if let Some(first) = pts.first().copied() { list.push(Mark::Path { pts: pts.into_iter().chain([first]).collect(), dash: false, c: if q.up { t.blue } else { t.teal }, w: 1.6 }); } }
    plate.marks(v, list);
    let eye = w.eye();
    let see = |x: f64, y: f64| a.flat_at(Vec2::new(x, y)).map(|p| { let (x, y, _) = eye.project(p); pt(w.room.x + x as f32, w.room.y + y as f32) });
    // both sizes stand beside the sheet, below it and to its left, as on a drawing
    if let (Some(o), Some(x), Some(y)) = (see(0.0, 0.0), see(b.size.x, 0.0), see(0.0, b.size.y)) {
        for (p, q, away, size_is) in [(o, x, o - y, b.size.x), (y, o, o - x, b.size.y)] {
            if (q - p).len() < 24.0 || away.len() < 1.0 { continue; }
            let (d, n) = ((q - p).unit(), away.unit());
            let (f, g, c) = (p + n * 28.0, q + n * 28.0, t.blue);
            for e in [p, q] { plate.line(vec![e + n * 5.0, e + n * 34.0], 1.0, c, false); }
            plate.line(vec![f, g], 1.25, c, false);
            plate.tip(f, d * -1.0, c);
            plate.tip(g, d, c);
            let words = say!("{} mm", fmt(size_is, 2));
            let wide = crate::letter::wide(words.clone()) + 10.0;
            plate.put((f + g) * 0.5, wide, 22.0, row().round(R1).justify(Put::Center).fill(t.halo).through().kid(text(words, size(15.0).weight(600).even()).ink(t.blue_ink)));
        }
    }
    for q in &b.forms {
        let Some(m) = a.flat_at(q.mid()) else { continue };
        let words = say!("{} {}", Said::known(q.press.name()), way(q.up).inside());
        let (wide, high) = (app_ui::tongue::shown(&words).chars().count() as f32 * 7.4 + 16.0, 22.0);
        let (x, y, _) = eye.project(m);
        let r = rect(w.room.x + x as f32 - wide / 2.0, w.room.y + y as f32 - high / 2.0, wide, high);
        if plate.boxes().iter().any(|b| !b.meet(r).is_empty()) { continue; }
        plate.set(r, row().size(wide, high).justify(Put::Center).round(11.0).floats(t).solid().through().kid(text(words, size(13.5).weight(600).even()).ink(if q.up { t.blue_ink } else { t.teal })));
    }
    for (i, q) in b.bends.iter().enumerate() {
        // at the longest piece of its line
        let Some(l) = q.at.iter().max_by(|x, y| x.0.dist(x.1).total_cmp(&y.0.dist(y.1))) else { continue };
        let on = p.pick == Some(i) || p.hot_bend() == Some(i);
        let words = say!("{} {}°", way(q.up), fmt(q.th.to_degrees(), 1));
        let (wide, high) = (app_ui::tongue::shown(&words).chars().count() as f32 * 7.6 + 16.0, 22.0);
        // where many lie close together only some have words, but never the one that is picked
        for k in [0.5, 0.3, 0.7, 0.15, 0.85] {
            let Some(m) = a.flat_at(l.0 + (l.1 - l.0) * k) else { break };
            let (x, y, _) = eye.project(m);
            let r = rect(w.room.x + x as f32 - wide / 2.0, w.room.y + y as f32 - high / 2.0, wide, high);
            if !on && plate.boxes().iter().any(|b| !b.meet(r).is_empty()) { continue; }
            let c = if q.up { t.blue_ink } else { t.teal };
            plate.set(r, row().size(wide, high).justify(Put::Center).round(11.0).floats(t).solid().through().kid(text(words.clone(), size(13.5).weight(600).even()).ink(c)));
            break;
        }
    }
}

pub fn right(v: &mut V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let (Some(p), Some(w)) = (a.laid(), a.work()) else { return row() };
    let name = w.body_name(p.body);
    let Some(b) = blank(p) else {
        let why = if let Some(Err(f)) = &p.blank { f.why.clone() } else { say!("Working it out") };
        let l = vec![title(t, Some("flat"), say!("Flat pattern"), Some(para(name, body(), t.ink2))), section(t, true).kid(note(t, Mood::Bad, &why, vec![])).kid(para(say!("Only a part that is equally thick everywhere and bent in straight lines can be laid flat."), size(14.0), t.ink3).margin(10.0, 0.0, 0.0, 0.0))];
        return frame(t, "flat", l, Some(btn(t, None, say!("Back to the part"), Look::Plain, act(|a| a.close_flat()))));
    };
    if p.stroke.is_some() {
        let l = vec![title(t, Some("brake"), say!("Order of the bends"), Some(para(name, body(), t.ink2))), order(v, p, b)];
        return frame(t, "flat-press", l, Some(col().gap(8.0).kid(btn_key(t, say!("Back to the flat sheet"), "Esc", act(|a| a.flat_fold(0.0)))).kid(btn(t, Some("table"), say!("Save the list of bends"), Look::Plain, act(|a| a.flat_save_table())))));
    }
    let mut l = vec![title(t, Some("flat"), say!("Flat pattern"), Some(para(name, body(), t.ink2)))];
    let mm = |x: f64, n: usize| value(t, say!("{} mm", fmt(x, n)));
    l.push(section(t, true).kid(kv(t, say!("Size"), value(t, say!("{} × {} mm", fmt(b.size.x, 2), fmt(b.size.y, 2))))).kid(kv(t, say!("Thickness"), mm(b.metal.t, 3)))
        .kid(kv(t, say!("Cut length"), mm(b.cut(), 0))).maybe((b.rings.len() > 1).then(|| kv(t, say!("Openings"), value(t, (b.rings.len() - 1).to_string())))).maybe(a.flat_weight().map(|g| kv(t, say!("Weight"), value(t, grams(g))))));
    // ---- what a press would trip over ----
    let mut e = section(t, false).kid(head(t, say!("Can it be made?")));
    if b.more { e = e.kid(note(t, Mood::Warn, say!("Something on this part is not sheet metal. It is left out here"), vec![])); }
    let stuck: Vec<(usize, Said)> = p.plan().map_or(vec![], |q| (0..q.strokes.len()).filter(|i| !q.strokes[*i].hits.is_empty()).filter_map(|i| Some((i, q.say(i)?))).collect());
    for (i, say) in stuck.iter().take(3) { let i = *i; e = e.kid(note(t, Mood::Bad, say!("Bend {}: {say}", numbers(&p.plan().map_or(vec![], |q| q.strokes[i].bends.clone()))), vec![chip(t, None, say!("Show it in the press"), act(move |a| a.flat_stroke(Some(i))))]).margin(0.0, 0.0, 6.0, 0.0)); }
    if stuck.len() > 3 { e = e.kid(para(say!("And {n} more bend|And {n} more bends", n = stuck.len() - 3), size(14.0), t.ink3)); }
    if p.cares.is_empty() && stuck.is_empty() { e = e.kid(check(t, Mood::Good, if b.bends.is_empty() { say!("Nothing is in the way of the laser") } else { say!("Every bend fits a usual press") }, None)); }
    // what is wrong with many bends in the same way is said once
    let mut cares: Vec<(&app_engine::metal::Care, usize)> = vec![];
    if let Some(q) = p.plan().filter(|q| !q.strokes.is_empty()) { e = e.kid(row().min_h(30.0).gap(8.0).justify(Put::Between).kid(line(say!("Bent in {n} stroke|Bent in {n} strokes", n = q.strokes.len()), body(), t.ink2)).kid(chip(t, None, say!("Show the order"), act(|a| a.flat_stroke(Some(0)))).id("flat-order").tip(say!("Show the order"), "", say!("Which bend comes first, and which tool it takes")))); }
    for c in &p.cares { match cares.iter_mut().find(|o| o.0.kind == c.kind && o.0.bend.is_some() && c.bend.is_some() && o.0.say() == c.say()) { Some(o) => o.1 += 1, None => cares.push((c, 1)) } }
    for (c, many) in cares.iter().take(6) {
        let k = c.bend;
        let mut more = vec![];
        if let Some((s, does)) = a.flat_help(c) { more.push(chip(t, None, &s, does)); }
        if let Some(k) = k { more.push(chip(t, None, say!("Show it"), act(move |a| a.flat_pick(Some(k))))); }
        e = e.kid(note(t, if c.kind == Trouble::Over { Mood::Bad } else { Mood::Warn }, &if *many > 1 { say!("{many} times: {}", c.say()) } else { c.say() }, more).margin(0.0, 0.0, 6.0, 0.0));
    }
    if cares.len() > 6 { e = e.kid(para(say!("And {} more", cares.len() - 6), size(14.0), t.ink3)); }
    l.push(e);
    // ---- what is pressed into it ----
    if !b.forms.is_empty() {
        let mut e = section(t, false).kid(head(t, say!("Forms")));
        let mut kinds: Vec<(&app_engine::metal::Formed, usize)> = vec![];
        for q in &b.forms { match kinds.iter_mut().find(|k| k.0.press == q.press && k.0.up == q.up && (k.0.tall - q.tall).abs() < 0.01 && (k.0.size() - q.size()).norm() < 0.05) { Some(k) => k.1 += 1, None => kinds.push((q, 1)) } }
        for (q, n) in kinds { let s = q.size(); e = e.kid(row().min_h(34.0).gap(9.0).kid(icon(q.press.icon(), 19.0).ink(t.ink2)).kid(text(if n > 1 { say!("{n} × {}", Said::known(q.press.name())) } else { Said::known(q.press.name()) }, mid()).ink(t.ink).grow(1.0)).kid(line(way(q.up), body(), if q.up { t.blue_ink } else { t.teal })).kid(text(Said::measure(format!("{} × {} × {}", fmt(s.x, 1), fmt(s.y, 1), fmt(q.tall, 1))), body().even()).ink(t.ink2))); }
        l.push(e.kid(para(say!("They stand on a layer of their own in the file, one for each kind. The laser does not cut them."), size(14.0), t.ink3)));
    }
    // ---- the bends ----
    if !b.bends.is_empty() {
        let mut e = section(t, false).kid(head(t, say!("Bends")));
        for (i, q) in b.bends.iter().enumerate() {
            let on = p.pick == Some(i);
            let r = row().id(("bend", i)).min_h(34.0).margin(0.0, -8.0, 0.0, -8.0).pad(8.0, 2.0).gap(9.0).round(R2).cursor(Cursor::Hand).click(act(move |a| a.flat_pick(if on { None } else { Some(i) })))
                .kid(text((i + 1).to_string(), mid().even()).ink(t.ink3).w(18.0)).kid(line(way(q.up), mid(), if q.up { t.blue_ink } else { t.teal }).w(44.0)).kid(text(format!("{}°", fmt(q.th.to_degrees(), 1)), mid().even()).ink(t.ink).grow(1.0))
                .kid(text(format!("R{}", fmt(q.r, 2)), body().even()).ink(t.ink2)).kid(text(say!("{} mm", fmt(q.long(), 1)), body().even()).ink(t.ink2));
            e = e.kid(if on { r.fill(t.blue_soft) } else { r.hover(t.hover).press(t.press) });
            if on { e = e.kid(col().pads(2.0, 0.0, 8.0, 19.0).kid(kv(t, say!("Allowance"), mm(q.takes, 3)).tip(say!("Bend allowance"), "", say!("How much of the flat sheet becomes the round part"))).kid(kv(t, say!("Deduction"), mm(q.less, 3)).tip(say!("Bend deduction"), "", say!("Both outside sizes together minus this give the length of the flat sheet")))); }
        }
        l.push(e);
        // ---- how it stretches ----
        let mut e = section(t, false).kid(head(t, say!("How it stretches")));
        if let Some(c) = a.flat_chart() { e = chart(v, e, c); } else if let Some(n) = a.flat_k() { e = e.kid(kv(t, say!("K factor"), a.num(n, "panel", How::Plain)).tip(say!("K factor"), "", say!("How the metal stretches in a bend. 0.44 fits most steel and aluminium")));
            for c in a.flat_shop() { let name = c.name.clone(); e = e.kid(note(t, Mood::Plain, say!("Your bend table “{name}” is for this sheet"), vec![chip(t, None, say!("Use it"), act(move |a| a.flat_chart_use(c.clone())))]).margin(4.0, 0.0, 4.0, 0.0)); }
            e = e.kid(row().gap(8.0).margin(4.0, 0.0, 0.0, 0.0).kid(chip(t, Some("table"), say!("Bend table"), act(|a| a.flat_chart_new())).id("flat-chart").tip(say!("Bend table"), "", say!("Type in what your workshop measured for this sheet: a value for each radius and angle"))).kid(chip(t, Some("folder"), say!("Load one"), act(|a| a.flat_chart_load())).tip(say!("Load a bend table"), "", say!("A CSV file, from a spreadsheet or from another program")))); }
        e = match a.flat_strip() {
            None => e.kid(row().margin(4.0, 0.0, 0.0, 0.0).kid(link(t, say!("Find it with a test strip"), act(|a| a.flat_try())))),
            Some((_, k)) => {
                let q = |name: Said, n: &'static str| kv(t, name, a.num(N::Own(n), "panel", How::Plain));
                e.kid(para(say!("Bend a strip of this sheet by 90° and measure it."), size(14.0), t.ink3).margin(4.0, 0.0, 4.0, 0.0)).kid(q(say!("Length before"), "flat strip")).kid(q(say!("One side, outside"), "flat one")).kid(q(say!("Other side, outside"), "flat two"))
                    .kid(match k { Some(k) => check(t, Mood::Good, say!("Its K factor is {}", fmt(k, 3)), None), None => check(t, Mood::Warn, say!("These sizes do not fit this sheet and radius"), None) })
                    .kid(row().gap(8.0).margin(6.0, 0.0, 0.0, 0.0).kid(off(btn(t, None, say!("Use it"), Look::Plain, act(|a| a.flat_take_k())), k.is_none())).kid(btn(t, None, say!("Close"), Look::Quiet, act(|a| a.flat_try()))))
            }
        };
        l.push(e);
    }
    l.push(section(t, false).kid(head(t, say!("Stays where it is"))).kid(pick_field(t, "flat-face", t.orange, a.flat_face().map_or_else(|| say!("Click a flat face"), Said::from), false, p.hand, act(|a| a.flat_hand()), None)));
    let foot = col().gap(8.0).kid(btn_key(t, say!("Save for the laser"), "Enter", act(|a| a.flat_save())).id("flat-save").tip(say!("Save for the laser"), "Enter", say!("DXF in millimetres. Outside, holes and bend lines each have their own layer")))
        .maybe((!b.bends.is_empty()).then(|| btn(t, Some("table"), say!("Save the list of bends"), Look::Plain, act(|a| a.flat_save_table()))));
    frame(t, "flat", l, Some(foot))
}

/// The strokes of the press, one below the other, and what the one that is chosen takes.
fn order(v: &V<'_>, p: &Page, b: &Blank) -> El {
    let (a, t) = (v.a, v.t);
    let brake = a.work().map(|w| w.part.brake.clone()).unwrap_or_default();
    let mut e = section(t, true);
    if !brake.order.is_empty() { e = e.kid(row().min_h(34.0).justify(Put::Between).kid(line(say!("This is your own order"), body(), t.ink2)).kid(chip(t, None, say!("Propose one"), act(|a| a.flat_propose())).id("flat-propose").tip(say!("Propose an order"), "", say!("Looks for the best order again, in place of yours")))); }
    let Some(q) = p.plan() else { return e.kid(para(say!("Looking for the best order"), body(), t.ink3)) };
    if q.strokes.is_empty() { return e.kid(para(say!("There are more than {MOST} bends. Such a part is bent on a folding machine, not one by one on a press"), size(14.0), t.ink3)); }
    if q.fits() { e = e.kid(check(t, Mood::Good, if brake.order.is_empty() { say!("In this order nothing is in the way") } else { say!("Nothing is in the way in your order") }, None)); }
    let n = q.strokes.len();
    for (i, s) in q.strokes.iter().enumerate() {
        let on = p.stroke == Some(i);
        let k = s.bends.first().and_then(|k| b.bends.get(*k));
        let bad = !s.hits.is_empty();
        let r = row().id(("stroke", i)).min_h(34.0).margin(0.0, -8.0, 0.0, -8.0).pad(8.0, 2.0).gap(9.0).round(R2).cursor(Cursor::Hand).click(act(move |a| a.flat_stroke(Some(i))))
            .kid(text((i + 1).to_string(), mid().even()).ink(t.ink3).w(18.0)).kid(line(say!("Bend {}", numbers(&s.bends)), mid(), if bad { t.red } else { t.ink }).grow(1.0))
            .maybe((s.over && i > 0).then(|| icon("flip", 17.0).ink(t.ink2))).maybe(q.say(i).map(|_| sign(t, if bad { Mood::Bad } else { Mood::Warn })))
            .kid(line(k.map_or(Said::default(), |k| way(k.up)), body(), if k.is_some_and(|k| k.up) { t.blue_ink } else { t.teal }));
        e = e.kid(if on { r.fill(t.blue_soft) } else { r.hover(t.hover).press(t.press) });
        if !on { continue; }
        let mm = |x: f64, n: usize| value(t, say!("{} mm", fmt(x, n)));
        let mut c = col().pads(2.0, 0.0, 8.0, 19.0);
        if let Some(w) = q.say(i) { c = c.kid(note(t, if bad { Mood::Bad } else { Mood::Warn }, &w, vec![]).margin(2.0, 0.0, 4.0, 0.0)); }
        if i > 0 && (s.over || s.spin > 0.0) { c = c.kid(kv(t, say!("Before it"), value(t, match (s.over, s.spin > 0.0) { (true, true) => say!("Turn over and round by {}°", fmt(s.spin, 0)), (true, _) => say!("Turn over"), _ => say!("Turn round by {}°", fmt(s.spin, 0)) }))); }
        c = c.kid(kv(t, say!("Upper tool"), value(t, Said::known(PUNCHES[s.punch].name))).tip(Said::known(PUNCHES[s.punch].name), "", Said::known(PUNCHES[s.punch].about)));
        if !s.windows.is_empty() { c = c.kid(kv(t, say!("Windows in it"), value(t, Said::measure(s.windows.iter().map(|w| fmt(*w, 0)).collect::<Vec<_>>().join(", ") + " mm"))).tip(say!("Windows"), "", say!("The upper tool is put together from pieces. It leaves room where a side stands across the bend"))); }
        c = c.kid(kv(t, say!("Lower tool opens"), mm(s.die, 1)));
        if let Some(d) = s.stop { c = c.kid(kv(t, say!("Stop at the back"), mm(d, 2)).tip(say!("Stop at the back"), "", say!("How far behind the bend line the sheet leans on"))); }
        if let (Some(k), Some(w)) = (k, a.work()) { let m = material(w.part.material_of(p.body)); let long: f64 = s.pieces.iter().map(|x| x.1 - x.0).sum(); if m.yields > 0.0 && k.th > 0.0 { c = c.kid(kv(t, say!("Pushes with about"), value(t, say!("{} kN", fmt(force(b.metal.t, s.die, long, 1.5 * m.yields), 0)))).tip(say!("Force"), "", say!("For bending over an open lower tool. The maker of the press knows it exactly"))); } }
        if s.flat { c = c.kid(para(say!("Pressed flat afterwards, for no tool reaches so far."), size(14.0), t.ink3)); }
        c = c.kid(row().gap(8.0).margin(6.0, 0.0, 0.0, 0.0).kid(off(btn(t, Some("up"), say!("Earlier"), Look::Plain, act(move |a| a.flat_move(i, -1))), i == 0)).kid(off(btn(t, Some("down"), say!("Later"), Look::Plain, act(move |a| a.flat_move(i, 1))), i + 1 == n)));
        e = e.kid(c);
    }
    let now = app_engine::press::punch(&brake.punch);
    let menu = move |a: &mut App, k: u64| {
        let mut l = vec![entry(None, say!("The first that fits"), act(|a| a.flat_punch("")))];
        l.extend(PUNCHES.iter().map(|p| entry(None, Said::known(p.name), act(move |a| a.flat_punch(p.id)))));
        a.open_menu(app_ui::el::To::Key(k), app_ui::el::Side::Below, l);
    };
    e.kid(row().min_h(34.0).gap(10.0).margin(6.0, 0.0, 0.0, 0.0).justify(Put::Between).kid(line(say!("Upper tool"), body(), t.ink2)).kid(select(t, "flat-punch", None, now.map_or(say!("The first that fits"), |i| Said::known(PUNCHES[i].name)), 30.0, menu)))
        .kid(row().gap(8.0).margin(8.0, 0.0, 0.0, 0.0).kid(btn(t, Some("play"), if p.plays { say!("Stop") } else { say!("Bend it step by step") }, Look::Plain, act(|a| a.flat_play())).id("flat-play")))
        .kid(para(say!("Worked out with usual tools. Each workshop has its own, so show it this list."), size(14.0), t.ink3).margin(8.0, 0.0, 0.0, 0.0))
}

/// What a workshop measured, as a table that is written over.
fn chart(v: &V<'_>, mut e: El, c: &Chart) -> El {
    let t = v.t;
    let num = |s: &str| app_doc::sums::evaluate(s, &|_| None).ok().filter(|v| v.is_finite());
    let of = if c.of.is_empty() { say!("Every material") } else { Said::known(material(&c.of).name) };
    e = e.kid(row().gap(8.0).min_h(34.0).kid(write_in(t, "chart-name", &c.name, say!("Name of the table"), Put::Start, |a, s| a.flat_chart_set(|c| c.name = s)).grow(1.0)).kid(ib_small(t, "trash", false, act(|a| a.flat_chart_drop())).id("chart-drop").tip(say!("Take the table away"), "", say!("The K factor counts again. Your own list keeps the table"))))
        .kid(para(say!("{of}, {} mm", fmt(c.t, 2)), size(14.0), t.ink3))
        .kid(row().margin(6.0, 0.0, 6.0, 0.0).kid(seg(t, "chart-gives", true, [(say!("Deduction"), Gives::Deduction), (say!("Allowance"), Gives::Allowance), (say!("K factor"), Gives::K)].into_iter().map(|(n, g)| (None, n, c.gives == g, act(move |a| a.flat_chart_gives(g.clone())))).collect())));
    let wide = |s: Said| text(s, size(14.0)).ink(t.ink3).even();
    e = e.kid(row().gap(8.0).kid(wide(say!("Radius"))).kid(wide(say!("Angle"))).kid(wide(match c.gives { Gives::K => say!("K factor"), Gives::Allowance => say!("Allowance"), Gives::Deduction => say!("Deduction") })).kid(row().w(26.0)));
    for (i, s) in c.rows.iter().enumerate() {
        let cell = |k: &'static str, v: f64, put: fn(&mut app_doc::metal::Sample, f64)| write_in(t, (k, i), &fmt(v, 3).replace('\u{2009}', ""), "", Put::End, move |a, s| match num(&s) { Some(x) => a.flat_chart_set(move |c| if let Some(r) = c.rows.get_mut(i) { put(r, x); }), None => a.tell(say!("That is no number"), None) }).even();
        e = e.kid(row().gap(8.0).min_h(34.0).kid(cell("chart r", s.r, |s, x| s.r = x)).kid(cell("chart a", s.angle, |s, x| s.angle = x)).kid(cell("chart v", s.v, |s, x| s.v = x)).kid(off(ib_small(t, "close", false, act(move |a| a.flat_chart_set(move |c| if c.rows.len() > 1 { c.rows.remove(i); }))).tip(say!("Take this row out"), "", ""), c.rows.len() < 2)));
    }
    if let Some((i, why)) = c.wrong() { e = e.kid(note(t, Mood::Warn, if let Some(i) = i { say!("Row {}: {why}", i + 1) } else { why }, vec![])); }
    e.kid(row().gap(6.0).margin(4.0, 0.0, 4.0, 0.0).kid(chip(t, Some("plus"), say!("Add row"), act(|a| a.flat_chart_row()))).kid(chip(t, Some("folder"), say!("Load"), act(|a| a.flat_chart_load()))).kid(chip(t, Some("disk"), say!("Save"), act(|a| a.flat_chart_save()))))
        .kid(para(say!("Between two rows it is worked out. Your tables are kept for other parts too."), size(14.0), t.ink3))
}
