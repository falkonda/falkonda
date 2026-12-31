//! The page that shows a sheet flat: its size, the bends, what a press would trip over, and the files for the workshop.
use super::V;
use super::marks::{Mark, Plate};
use super::right::{frame, title};
use crate::app::App;
use crate::kit::*;
use crate::metal::{Page, way};
use crate::num::{How, N};
use crate::theme::*;
use app_engine::metal::{Blank, Trouble};
use app_ui::el::{Cursor, Drag, Phase, Put, col, draw, row, text};
use app_ui::geom::{pt, rect};
use kern_math::Vec2;

fn blank(p: &Page) -> Option<&Blank> { if let Some(Ok(b)) = &p.blank { Some(b) } else { None } }
fn ends(p: &Page) -> f64 { p.goal().unwrap_or(p.fold) }

pub fn strip(v: &V<'_>, r: El, tool: &dyn Fn(&'static str, String, bool, Act) -> El, rule: &dyn Fn() -> El) -> El {
    let Some(p) = v.a.laid() else { return r };
    let (some, up) = (blank(p).is_some_and(|b| !b.bends.is_empty()), ends(p) > 0.5);
    r.kid(tool("left", "Back to the part".into(), false, act(|a| a.close_flat())).id("flat-back").tip("Back to the part", "Esc", "")).kid(rule())
        .kid(off(tool("flat", "Flat".into(), !up, act(|a| a.flat_fold(0.0))).id("flat-flat").tip("Flat", "Space", "As it is cut, before it is bent"), !some))
        .kid(off(tool("fold", "Bent".into(), up, act(|a| a.flat_fold(1.0))).id("flat-bent").tip("Bent", "Space", "As it is in the end"), !some)).kid(rule())
        .kid(off(tool("flip", "Turn over".into(), false, act(|a| a.flat_over())).id("flat-over").tip("Turn over", "", "The other side comes up: what went up goes down"), blank(p).is_none()))
        .kid(off(tool("plane", "Face that stays".into(), p.hand, act(|a| a.flat_hand())).id("flat-stays").tip("Face that stays", "", "Everything else is laid down around it"), !some))
        .kid(rule()).kid(tool("info", "How to".into(), false, act(|a| a.open_guide("parts/sheet-metal.md"))).tip("How to", "F1", "Sheet metal, step by step"))
}
pub fn hint(a: &App) -> String {
    let Some(p) = a.laid() else { return String::new() };
    if p.hand { return "**Click** the flat face that stays where it is. **Esc** leaves it".into(); }
    if blank(p).is_none() { return "**Esc** goes back to the part".into(); }
    if blank(p).is_some_and(|b| b.bends.is_empty()) { return "**Enter** saves it for the laser, **Esc** goes back to the part".into(); }
    "**Click** a bend to see its numbers, **Space** folds it up and lays it flat, **Enter** saves it for the laser".into()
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
    }).id("fold").size(220.0, 26.0).cursor(Cursor::Slide).drag(|d: Drag| Some(act(move |a| if d.phase == Phase::Move { a.flat_slide(f64::from((d.at.x - d.r.x - 8.0) / (d.r.w - 16.0))); })));
    let end = |name: &str, to: f64| text(name, mid()).ink(if (p.fold - to).abs() < 0.01 { t.ink } else { t.ink3 }).cursor(Cursor::Hand).click(act(move |a| a.flat_fold(to)));
    Some(row().abs(Some(0.0), None, Some(0.0), Some(16.0)).justify(Put::Center).through().kid(row().h(42.0).pad(14.0, 0.0).gap(12.0).round(R3).floats(t).solid().kid(end("Flat", 0.0)).kid(e).kid(end("Bent", 1.0))))
}

/// The sizes of the blank and its bend lines, while it lies flat.
pub fn over(v: &mut V<'_>, plate: &mut Plate) {
    let (a, t) = (v.a, v.t);
    let (Some(p), Some(w)) = (a.laid(), a.work()) else { return };
    let Some(b) = blank(p).filter(|_| p.fold < 1e-6 && w.flight.is_none()) else { return };
    let mut list = vec![];
    for (i, q) in b.bends.iter().enumerate() {
        let on = p.pick == Some(i) || p.hot_bend() == Some(i);
        for l in &q.at { if let (Some(x), Some(y)) = (a.flat_at(l.0), a.flat_at(l.1)) { list.push(Mark::Path { pts: vec![x, y], dash: true, c: if q.up { t.blue } else { t.teal }, w: if on { 2.6 } else { 1.6 } }); } }
    }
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
            let words = format!("{} mm", fmt(size_is, 2));
            let wide = crate::letter::wide(&words) + 10.0;
            plate.put((f + g) * 0.5, wide, 22.0, row().round(R1).justify(Put::Center).fill(t.halo).through().kid(text(words, size(15.0).weight(600).even()).ink(t.blue_ink)));
        }
    }
    for (i, q) in b.bends.iter().enumerate() {
        // at the longest piece of its line
        let Some(l) = q.at.iter().max_by(|x, y| x.0.dist(x.1).total_cmp(&y.0.dist(y.1))) else { continue };
        let on = p.pick == Some(i) || p.hot_bend() == Some(i);
        let words = format!("{} {}°", way(q.up), fmt(q.th.to_degrees(), 1));
        let (wide, high) = (words.chars().count() as f32 * 7.6 + 16.0, 22.0);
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
        let why = if let Some(Err(f)) = &p.blank { f.why.clone() } else { "Working it out".into() };
        let l = vec![title(t, Some("flat"), "Flat pattern", Some(para(name, body(), t.ink2))), section(t, true).kid(note(t, Mood::Bad, &why, vec![])).kid(para("Only a part that is equally thick everywhere and bent in straight lines can be laid flat.", size(14.0), t.ink3).margin(10.0, 0.0, 0.0, 0.0))];
        return frame(t, "flat", l, Some(btn(t, None, "Back to the part", Look::Plain, act(|a| a.close_flat()))));
    };
    let mut l = vec![title(t, Some("flat"), "Flat pattern", Some(para(name, body(), t.ink2)))];
    let mm = |x: f64, n: usize| value(t, format!("{} mm", fmt(x, n)));
    l.push(section(t, true).kid(kv(t, "Size", value(t, format!("{} × {} mm", fmt(b.size.x, 2), fmt(b.size.y, 2))))).kid(kv(t, "Thickness", mm(b.metal.t, 3)))
        .kid(kv(t, "Cut length", mm(b.cut(), 0))).maybe((b.rings.len() > 1).then(|| kv(t, "Openings", value(t, (b.rings.len() - 1).to_string())))).maybe(a.flat_weight().map(|g| kv(t, "Weight", value(t, grams(g))))));
    // ---- what a press would trip over ----
    let mut e = section(t, false).kid(head(t, "Can it be made?"));
    if b.more { e = e.kid(note(t, Mood::Warn, "Something on this part is not sheet metal. It is left out here", vec![])); }
    if p.cares.is_empty() { e = e.kid(check(t, Mood::Good, if b.bends.is_empty() { "Nothing is in the way of the laser" } else { "Every bend fits a usual press" }, None)); }
    for c in p.cares.iter().take(6) {
        let k = c.bend;
        let mut more = vec![];
        if let Some((s, does)) = a.flat_help(c) { more.push(chip(t, None, &s, does)); }
        if let Some(k) = k { more.push(chip(t, None, "Show it", act(move |a| a.flat_pick(Some(k))))); }
        e = e.kid(note(t, if c.kind == Trouble::Over { Mood::Bad } else { Mood::Warn }, &c.say(), more).margin(0.0, 0.0, 6.0, 0.0));
    }
    if p.cares.len() > 6 { e = e.kid(para(format!("And {} more", p.cares.len() - 6), size(14.0), t.ink3)); }
    l.push(e);
    // ---- the bends ----
    if !b.bends.is_empty() {
        let mut e = section(t, false).kid(head(t, "Bends"));
        for (i, q) in b.bends.iter().enumerate() {
            let on = p.pick == Some(i);
            let r = row().id(("bend", i)).min_h(34.0).margin(0.0, -8.0, 0.0, -8.0).pad(8.0, 2.0).gap(9.0).round(R2).cursor(Cursor::Hand).click(act(move |a| a.flat_pick(if on { None } else { Some(i) })))
                .kid(text((i + 1).to_string(), mid().even()).ink(t.ink3).w(18.0)).kid(line(way(q.up), mid(), if q.up { t.blue_ink } else { t.teal }).w(44.0)).kid(text(format!("{}°", fmt(q.th.to_degrees(), 1)), mid().even()).ink(t.ink).grow(1.0))
                .kid(text(format!("R{}", fmt(q.r, 2)), body().even()).ink(t.ink2)).kid(text(format!("{} mm", fmt(q.long(), 1)), body().even()).ink(t.ink2));
            e = e.kid(if on { r.fill(t.blue_soft) } else { r.hover(t.hover).press(t.press) });
            if on { e = e.kid(col().pads(2.0, 0.0, 8.0, 19.0).kid(kv(t, "Allowance", mm(q.takes, 3)).tip("Bend allowance", "", "How much of the flat sheet becomes the round part")).kid(kv(t, "Deduction", mm(q.less, 3)).tip("Bend deduction", "", "Both outside sizes together minus this give the length of the flat sheet"))); }
        }
        l.push(e);
        // ---- how it stretches ----
        let mut e = section(t, false).kid(head(t, "How it stretches"));
        if let Some(n) = a.flat_k() { e = e.kid(kv(t, "K factor", a.num(n, "panel", How::Plain)).tip("K factor", "", "How the metal stretches in a bend. 0.44 fits most steel and aluminium")); }
        e = match a.flat_strip() {
            None => e.kid(row().margin(4.0, 0.0, 0.0, 0.0).kid(link(t, "Find it with a test strip", act(|a| a.flat_try())))),
            Some((_, k)) => {
                let q = |name: &str, n: &'static str| kv(t, name, a.num(N::Own(n), "panel", How::Plain));
                e.kid(para("Bend a strip of this sheet by 90° and measure it.", size(14.0), t.ink3).margin(4.0, 0.0, 4.0, 0.0)).kid(q("Length before", "flat strip")).kid(q("One side, outside", "flat one")).kid(q("Other side, outside", "flat two"))
                    .kid(match k { Some(k) => check(t, Mood::Good, format!("Its K factor is {}", fmt(k, 3)), None), None => check(t, Mood::Warn, "These sizes do not fit this sheet and radius", None) })
                    .kid(row().gap(8.0).margin(6.0, 0.0, 0.0, 0.0).kid(off(btn(t, None, "Use it", Look::Plain, act(|a| a.flat_take_k())), k.is_none())).kid(btn(t, None, "Close", Look::Quiet, act(|a| a.flat_try()))))
            }
        };
        l.push(e);
    }
    l.push(section(t, false).kid(head(t, "Stays where it is")).kid(pick_field(t, "flat-face", t.orange, a.flat_face().as_deref().unwrap_or("Click a flat face"), false, p.hand, act(|a| a.flat_hand()), None)));
    let foot = col().gap(8.0).kid(btn_key(t, "Save for the laser", "Enter", act(|a| a.flat_save())).id("flat-save").tip("Save for the laser", "Enter", "DXF in millimetres. Outside, holes and bend lines each have their own layer"))
        .maybe((!b.bends.is_empty()).then(|| btn(t, Some("table"), "Save the bend table", Look::Plain, act(|a| a.flat_save_table()))));
    frame(t, "flat", l, Some(foot))
}
