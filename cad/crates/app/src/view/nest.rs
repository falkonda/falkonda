//! The page that lays flat parts onto sheets: the parts on the left, the sheet in the middle, what it takes and how it is cut on the right.
use ecad_say::{Said, code, say};
use super::V;
use super::right::{frame, title};
use crate::app::App;
use crate::kit::*;
use crate::nest::{Again, Done, Lot, Page, against, cares_of, sheet_name};
use crate::num::{How, N};
use crate::theme::*;
use app_doc::materials::material;
use app_nest::cut::{Kind, Note, Process};
use app_nest::{Ask, Laid};
use app_print::hours;
use app_ui::el::{Cursor, Put, Side, To, col, draw, icon, row, stack, text};
use app_ui::geom::{Color, Pt, pt, rect, rgb, rgba};
use kern_math::Vec2;
use std::sync::Arc;

fn own(k: &str) -> N { N::Own(Box::leak(k.to_string().into_boxed_str())) }
fn little(t: T, s: impl ecad_say::Say) -> El { para(s, size(14.0), t.ink3) }
fn unit(t: T, s: impl ecad_say::Say) -> El { text(s, body()).ink(t.ink3) }
fn wide(t: T, name: impl ecad_say::Say, e: El) -> El { row().min_h(34.0).gap(10.0).justify(Put::Between).kid(line(name, body(), t.ink2)).kid(e) }
fn number(v: &V<'_>, name: impl ecad_say::Say, k: &'static str, u: &str) -> El { wide(v.t, name, row().gap(5.0).kid(v.a.num(N::Own(k), "panel", How::Plain)).maybe((!u.is_empty()).then(|| unit(v.t, u)))) }
fn dims(w: f64, h: f64) -> String { format!("{} × {}", fmt(w, 0), fmt(h, 0)) }
/// The colours of what is cut. The files have the same.
fn ink(t: T, k: Kind) -> Color { match k { Kind::Mark => t.green, Kind::Inner => t.blue, Kind::Outer => t.red, Kind::Trim => t.amber } }

// ---- above ----
pub fn strip(v: &V<'_>, r: El, tool: &dyn Fn(&'static str, Said, bool, Act) -> El, rule: &dyn Fn() -> El) -> El {
    let a = v.a;
    let Some(p) = a.nests() else { return r };
    let done = p.lot().is_some_and(|l| l.done.is_some());
    let busy = p.looking().is_some();
    let c = &a.set.cut;
    let (inside, names, travel) = (c.inside, c.names, p.travel);
    r.kid(tool("left", (if a.asm().is_none() { say!("Back to the part") } else if a.size.x < 1100.0 { say!("Back") } else { say!("Back to the assembly") }).into(), false, act(|a| a.close_nest())).id("nest-back").tip(if a.asm().is_some() { say!("Back to the assembly") } else { say!("Back to the part") }, code("Esc"), "")).kid(rule())
        .kid(off(tool(if p.going { "pause" } else { "play" }, if p.going { say!("Stop") } else { say!("Watch it cut") }, p.going, act(|a| a.nest_play())).id("nest-play").tip(say!("Watch it cut"), code("Space"), say!("The way of the cutter: first what is engraved, then the holes, and each part last")), !done))
        .kid(off(tool("goalong", say!("Travel"), travel, act(|a| { a.nest_key_down("T"); })).id("nest-travel").tip(say!("Travel"), "T", say!("Where the cutter goes without cutting")), !done)).kid(rule())
        .kid(tool("inhole", say!("In holes"), inside, act(move |a| a.nest_set(|c| c.inside = !inside))).id("nest-inside").tip(say!("In holes"), "", say!("Small parts may lie in the holes of large ones")))
        .kid(tool("text", say!("Engrave names"), names, act(move |a| a.nest_set(|c| c.names = !names))).id("nest-names").tip(say!("Engrave names"), "", say!("Each part gets its name in thin lines, so that nobody mixes them up"))).kid(rule())
        .kid(off(tool("history", say!("Keep improving"), false, act(|a| a.nest_again(Again::Longer))).id("nest-longer").tip(say!("Keep improving"), "", say!("Looks longer for better places. The better result stays")), !done || busy))
        .kid(off(tool("export", say!("Save"), false, act(|a| a.nest_save())).id("nest-save-bar").tip(say!("Save"), "", say!("DXF or SVG, one file for each sheet")), !done)).kid(rule())
        .kid(tool("info", say!("How to"), false, act(|a| a.open_guide("parts/cutting-sheets.md"))).tip(say!("How to"), "F1", say!("Cutting parts out of sheets, step by step")))
}
pub fn hint(a: &App) -> Said {
    let Some(p) = a.nests() else { return Said::default() };
    if p.play.is_some() { return say!("**Space** stops and goes on, **Esc** shows the whole sheet again"); }
    if p.sheets().len() > 1 { return say!("**Left** and **Right** go from sheet to sheet, **wheel** zooms, **click** a part to see more about it"); }
    say!("**Click** a part to see more about it, **wheel** zooms at the pointer, **drag** moves the sheet")
}
pub fn foot(a: &App) -> Option<Said> {
    let p = a.nests()?;
    let (n, _, of, i) = a.nest_now()?;
    if let Some(s) = p.hot.and_then(|h| n.sheets[i].spots.get(h)) { return Some(part_name(p, of, s.part)); }
    Some(say!("{name}, {at} of {n} sheet|{name}, {at} of {n} sheets", name = p.lot()?.name(), at = (i + 1).to_string(), n = n.sheets.len()))
}
/// The name of a part of a lot.
fn part_name(p: &Page, of: &[usize], part: usize) -> Said { of.get(part).and_then(|i| p.flats.get(*i)).map_or_else(Said::default, |f| f.name.clone()) }

// ---- left: what is cut ----
pub fn left(v: &mut V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let Some(p) = a.nests() else { return row() };
    let mut e = col().id("left").scroll().pads(0.0, 0.0, 16.0, 0.0);
    e = e.kid(row().min_h(44.0).pads(6.0, 16.0, 2.0, 16.0).kid(line(say!("Flat parts"), size(16.0).weight(600), t.ink).grow(1.0)));
    if !p.ready { return e.kid(little(t, say!("Looking for everything that is flat")).margin(2.0, 16.0, 0.0, 16.0)); }
    if !p.flats.is_empty() { e = e.kid(section(t, true).kid(wide(t, say!("Make all of it"), row().gap(5.0).kid(a.num(N::Own(code("nest sets")), "panel", How::Plain)).kid(unit(t, say!("times")))).tip(say!("Make all of it"), "", say!("Three machines need three of each part")))); }
    for (i, l) in p.lots.iter().enumerate() { e = e.kid(lot(v, p, i, l)); }
    if !p.out.is_empty() {
        let mut s = section(t, false).kid(head(t, say!("Not on a sheet")));
        for o in p.out.iter().take(40) { s = s.kid(col().pads(3.0, 0.0, 5.0, 0.0).kid(line(&if o.count > 1 { say!("{}, {} times", o.name, o.count) } else { o.name.clone() }, body(), t.ink2)).kid(little(t, o.why.clone()))); }
        if p.out.len() > 40 { s = s.kid(little(t, say!("and {} more", p.out.len() - 40))); }
        e = e.kid(s);
    }
    e
}
fn lot(v: &V<'_>, p: &Page, i: usize, l: &Lot) -> El {
    let (a, t) = (v.a, v.t);
    let on = p.at.0 == i;
    let share = l.nest().map(|(n, k, _)| format!("{} %", fmt(100.0 * n.share(k), 0))).unwrap_or_default();
    let mut s = section(t, false).kid(row().id(("lot", i)).min_h(36.0).margin(4.0, -9.0, 0.0, -9.0).pad(9.0, 0.0).round(R2).cursor(Cursor::Hand).click(act(move |a| a.nest_go(i, 0))).hover(t.hover).kid(line(&l.name(), size(14.5).weight(600), if on { t.blue_ink } else { t.ink }).grow(1.0)).kid(text(share, small().even()).ink(t.ink3)));
    // its sheets
    if let Some((n, k, _)) = l.nest() && n.sheets.len() > 1 {
        let mut r = row().wrap().gap(5.0).margin(2.0, 0.0, 6.0, 0.0);
        for (j, h) in n.sheets.iter().enumerate().take(60) {
            let here = on && p.at.1 == j;
            let e = row().id(("sheet", i, j)).h(26.0).pad(9.0, 0.0).round(R1).cursor(Cursor::Hand).click(act(move |a| a.nest_go(i, j))).kid(text((j + 1).to_string(), if here { bold() } else { body() }).ink(if here { t.blue_ink } else { t.ink2 }));
            let e = if here { e.fill(t.blue_soft) } else { e.fill(t.well).hover(t.hover) };
            r = r.kid(e.tip(&say!("Sheet {}", j + 1), "", say!("{sheet}, {n} part|{sheet}, {n} parts", sheet = sheet_name(&k.stock[h.stock]), n = h.spots.len())));
        }
        s = s.kid(r);
    }
    for f in &l.flats {
        let q = &p.flats[*f];
        let (id, takes, sel) = (*f, p.takes(q), p.sel == Some(*f));
        let mark = row().id(("take", id)).size(18.0, 18.0).shrink(0.0).round(R1).justify(Put::Center).cursor(Cursor::Hand).click(act(move |a| a.nest_toggle(id)));
        let mark = if takes { mark.fill(t.blue).kid(icon("check", 14.0).ink(rgb(0xffffff))) } else { mark.fill(t.field).ring(1.0, t.line) };
        let r = row().id(("flat", id)).min_h(32.0).margin(0.0, -9.0, 0.0, -9.0).pad(9.0, 2.0).gap(9.0).round(R2).kid(mark.tip(if takes { say!("Leave it out") } else { say!("Cut it as well") }, "", ""))
            .kid(row().grow(1.0).shrink(1.0).cursor(Cursor::Hand).click(act(move |a| { if let Some(p) = &mut a.nest { p.sel = if p.sel == Some(id) { None } else { Some(id) }; if p.at.0 != i { p.at = (i, 0); p.eye = None; } } })).kid(line(&q.name, body(), if takes { t.ink } else { t.ink3 }).shrink(1.0)))
            .maybe((!q.cut.cares.is_empty()).then(|| icon("info", 16.0).ink(t.ink3)))
            .kid(if takes { row().gap(3.0).kid(unit(t, "×")).kid(a.num(own(&ecad_say::plain!("nest count {id}")), "list", How::Plain)) } else { text(say!("left out"), small()).ink(t.ink3) });
        s = s.kid(if sel { r.fill(t.blue_soft) } else { r.hover(t.hover) });
    }
    s
}

// ---- the sheet ----
pub fn stage(v: &mut V<'_>) -> (El, Vec<El>) {
    let (a, t) = (v.a, v.t);
    let Some(p) = a.nests() else { return (stack(), vec![]) };
    let mut e = stack().round(R3).clip().kid(row().cover().fill(t.well));
    if a.stuck() {} else if a.nest_now().is_some() { e = e.kid(paint(v, p)); }
    else if p.ready && p.finding_none() && (p.flats.is_empty() || p.looking().is_none()) {
        let (big, say) = if p.flats.is_empty() { (say!("Nothing here is flat"), say!("A part can be cut out of a sheet if it is equally thick everywhere: a plate, a bracket, bent sheet metal.")) } else { (say!("Nothing is chosen"), say!("Tick the parts on the left that you want to cut.")) };
        e = e.kid(col().cover().through().justify(Put::Center).align(Put::Center).gap(6.0).kid(text(big, size(17.0).weight(600)).ink(t.ink2)).kid(para(say, body(), t.ink3).w(360.0)));
    } else { e = e.kid(row().cover().justify(Put::Center).align(Put::Center).kid(text(if p.ready { say!("Laying the parts onto sheets") } else { say!("Looking for everything that is flat") }, body()).ink(t.ink2)).through()); }
    let cursor = if p.hot.is_some() { Cursor::Hand } else { Cursor::Arrow };
    e = e.kid(row().cover().id("stage").cursor(cursor).raw(|r, _| Some(act(move |a| a.on_stage(r)))).keys().named(say!("Picture")));
    if a.nest_now().is_some() { e = e.kid(legend(v, p)); }
    e = e.kid(col().abs(None, Some(12.0), Some(12.0), None).pad(3.0, 3.0).round(9.0).fill(t.float.fade(0.9)).ring(0.5, t.line).solid().kid(ib_of(t, "fit", 32.0, 19.0, false, act(|a| a.nest_fit())).h(31.0).id("nest-fit").tip(say!("Whole sheet"), "F6", "")));
    if let Some(k) = a.nest_share().filter(|k| *k < 1.0) {
        e = e.kid(row().abs(Some(12.0), Some(12.0), None, None).h(34.0).pad(12.0, 0.0).gap(10.0).round(9.0).fill(t.float.fade(0.94)).ring(0.5, t.line).solid().kid(text(say!("Looking for better places"), small()).ink(t.ink2)).kid(crate::going::line_of(a, t, Some(k as f32), true).w(90.0)).kid(link(t, say!("Enough"), act(|a| a.nest_again(Again::Stop))).id("nest-enough")));
    }
    e = e.kid(row().cover().round(R3).rim(0.5, t.line).through());
    (e, vec![])
}
fn legend(v: &V<'_>, p: &Page) -> El {
    let t = v.t;
    let mut r = row().abs(Some(12.0), None, None, Some(12.0)).h(30.0).pad(11.0, 0.0).gap(14.0).round(9.0).fill(t.float.fade(0.94)).ring(0.5, t.line).solid();
    let Some(d) = p.lot().and_then(|l| l.done.as_ref()) else { return row() };
    let Some(w) = d.ways.get(p.at.1) else { return row() };
    for (k, n) in [(Kind::Mark, say!("Engraved")), (Kind::Inner, say!("Holes first")), (Kind::Outer, say!("Then around")), (Kind::Trim, say!("The rest"))] { if w.iter().any(|w| w.kind == k) { let c = ink(t, k); r = r.kid(row().gap(6.0).kid(row().size(14.0, 2.5).round(1.0).fill(c)).kid(text(n, small()).ink(t.ink2))); } }
    r
}
/// Everything on the sheet, as large as it is looked at.
fn paint(v: &V<'_>, p: &Page) -> El {
    let (a, t) = (v.a, v.t);
    let Some((n, k, of, i)) = a.nest_now() else { return row() };
    let sheet: Laid = n.sheets[i].clone();
    let s = &k.stock[sheet.stock];
    let (w, h) = (s.w, s.h);
    let last = i + 1 == n.sheets.len();
    let rest = n.rest(k).filter(|_| last).map(|r| r.1);
    let done: Option<Arc<Done>> = p.lot().filter(|l| l.live.is_none()).and_then(|l| l.done.clone());
    let flats = p.flats.clone();
    let of = of.to_vec();
    let (o, eye) = (a.nest_seen(Vec2::ZERO), a.nest_eye().k);
    let (hot, sel, spot, play, travel) = (p.hot, p.sel, p.spot, p.play, p.travel);
    let dark = t.dark;
    let plate = if dark { rgb(0x2c3237) } else { rgb(0xe9ecee) };
    let body_ = if dark { rgb(0x4b545c) } else { rgb(0xffffff) };
    draw(move |b, _| {
        let at = |q: Vec2| pt(o.x + q.x as f32 * eye, o.y - q.y as f32 * eye);
        let r = rect(o.x, o.y - h as f32 * eye, w as f32 * eye, h as f32 * eye);
        b.shadow(r, 0.0, pt(0.0, 3.0), 14.0, rgba(0, 0, 0, if dark { 0.5 } else { 0.18 }));
        b.fill(r, 0.0, plate);
        // what stays: hatched
        if let Some(long) = rest {
            let (x0, x1) = (r.x + (w - long) as f32 * eye, r.right());
            let step = 13.0;
            let c = t.ink3.fade(0.22);
            let mut x = x0 - r.h;
            while x < x1 { let (mut p, mut q) = (pt(x, r.bottom()), pt(x + r.h, r.y)); if p.x < x0 { p = pt(x0, r.bottom() - (x0 - x)); } if q.x > x1 { q = pt(x1, r.bottom() - (x1 - x)); } if q.x > p.x { b.line(p, q, 1.0, c); } x += step; }
            b.dashes(&[pt(x0, r.y), pt(x0, r.bottom())], 1.5, [7.0, 5.0], t.amber);
        }
        let seen = b.seen();
        for (j, s) in sheet.spots.iter().enumerate() {
            let Some(f) = of.get(s.part).and_then(|f| flats.get(*f)) else { continue };
            let m = |q: Vec2| at(s.at.put(q));
            // what lies outside of the window costs nothing
            let bb = f.look.rings.first().map(|l| l.iter().map(|q| m(*q)).fold((pt(f32::MAX, f32::MAX), pt(f32::MIN, f32::MIN)), |a, p| (pt(a.0.x.min(p.x), a.0.y.min(p.y)), pt(a.1.x.max(p.x), a.1.y.max(p.y)))));
            if bb.is_none_or(|(lo, hi)| hi.x < seen.x || hi.y < seen.y || lo.x > seen.right() || lo.y > seen.bottom()) { continue; }
            let mine = sel == of.get(s.part).copied() || spot == Some(j);
            let c = if mine { mix(t.blue_soft, body_) } else if hot == Some(j) { mix(t.hover, body_) } else { body_ };
            for q in &f.look.tri { let [x, y, z] = wider(q.map(m), 0.6); if s.at.over { b.triangle(x, z, y, c); } else { b.triangle(x, y, z, c); } }
            // while it is still being looked for, or where the cutter is not yet, only the plain outline shows
            if done.is_none() || play.is_some() || mine { let (c, wide) = if mine { (t.blue, 2.0) } else { (t.ink3.fade(if play.is_some() { 0.35 } else { 0.8 }), 1.0) }; for l in f.look.rings.iter().chain(&f.look.marks) { let mut l: Vec<Pt> = l.iter().map(|q| m(*q)).collect(); l.extend(l.first().copied()); b.lines(&l, wide, c); } }
        }
        if let Some(d) = &done && let Some(ways) = d.ways.get(i) {
            let all: f64 = ways.iter().map(|w| w.long).sum();
            let mut left = play.map_or(f64::INFINITY, |k| k * all);
            let mut was: Option<Vec2> = None;
            let mut head = None;
            for w in ways {
                if left <= 0.0 { break; }
                let c = ink(t, w.kind);
                if travel && let (Some(a), Some(b2)) = (was, w.at.first()) { b.dashes(&[at(a), at(*b2)], 1.0, [3.0, 4.0], t.ink3); }
                if w.long <= left { let l: Vec<Pt> = w.at.iter().map(|q| at(*q)).collect(); b.lines(&l, 1.5, c); left -= w.long; was = w.at.last().copied(); if left > 0.0 { head = was; } }
                else {
                    let mut l: Vec<Pt> = w.at.first().map(|q| at(*q)).into_iter().collect();
                    for q in w.at.windows(2) { let long = q[0].dist(q[1]); if long <= left { left -= long; l.push(at(q[1])); head = Some(q[1]); } else { let e = q[0].lerp(q[1], left / long.max(1e-9)); l.push(at(e)); head = Some(e); break; } }
                    b.lines(&l, 1.5, c);
                    left = 0.0;
                }
            }
            if play.is_some_and(|k| k < 1.0) && let Some(q) = head { let q = at(q); b.disc(q, 9.0, t.orange.fade(0.25), 0.0, Color::NONE); b.disc(q, 4.0, t.orange, 0.0, Color::NONE); }
        }
        b.ring(r, 0.0, 1.0, t.ink3.fade(0.7));
    }).cover().through()
}

/// A triangle with all sides moved out by `by`, so that no light line stays between two that lie side by side. The outline covers what is too much.
pub fn wider([a, b, c]: [Pt; 3], by: f32) -> [Pt; 3] {
    let turn = ((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)).signum();
    let out = |p: Pt, q: Pt| { let d = q - p; let n = d.len().max(1e-6); pt(d.y / n * turn, -d.x / n * turn) };
    let (ab, bc, ca) = (out(a, b), out(b, c), out(c, a));
    // a sharp corner would run far out
    let go = |p: Pt, m: Pt, n: Pt| { let s = pt(m.x + n.x, m.y + n.y); let k = (1.0 + m.x * n.x + m.y * n.y).max(0.25); pt(p.x + s.x * by / k, p.y + s.y * by / k) };
    [go(a, ca, ab), go(b, ab, bc), go(c, bc, ca)]
}

// ---- right: what it takes, and how it is cut ----
pub fn right(v: &V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let Some(p) = a.nests() else { return row() };
    let mut l = vec![];
    let Some(q) = p.lot() else {
        let say = if p.ready { say!("Nothing here is flat") } else { say!("Cut from sheets") };
        return frame(t, "nest", vec![title(t, Some("nest"), say, None), section(t, true).kid(para(if p.ready { say!("Flat parts come from Extrude, from Sheet metal, or from a file. The list on the left says why each part does not fit.") } else { say!("Looking for everything that is flat.") }, body(), t.ink2))], None);
    };
    match q.nest() {
        Some((n, k, of)) => {
            let many = n.sheets.len();
            l.push(title(t, Some("nest"), &if many == 0 { say!("No sheet yet") } else { say!("{n} sheet|{n} sheets", n = many) }, Some(para(say!("{n} part, {lot}|{n} parts, {lot}", n = n.parts(), lot = q.name()), body(), t.ink2))));
            l.push(result(v, p, q, n.share(k), n.left.iter().map(|l| (part_name(p, of, l.0), l.1)).collect(), k));
        }
        None => l.push(title(t, Some("nest"), if p.looking().is_some() { say!("Laying them down") } else { say!("Nothing chosen") }, Some(para(q.name(), body(), t.ink2)))),
    }
    if let Some(f) = p.sel.and_then(|i| p.flats.get(i)) { l.push(about(v, f)); }
    l.push(how(v, p, q));
    l.push(sheets(v, q));
    l.push(cut(v, q));
    let c = &a.set.cut;
    let (machine, svg) = (c.machine, c.svg);
    let n = p.sheets().len();
    let foot = col().gap(8.0)
        .kid(seg_words(t, "nest-for", vec![(None, say!("Cutting service"), !machine, act(|a| { a.set.cut.machine = false; a.keep_settings(); a.dirty = true; })), (None, say!("My own machine"), machine, act(|a| { a.set.cut.machine = true; a.keep_settings(); a.dirty = true; }))]))
        .kid(little(t, if machine { say!("Lines as the cutter goes: beside the edge by half its width, with lead-ins and tabs.") } else { say!("The true outlines. The service adds the rest itself.") }))
        .kid(row().gap(8.0).kid(seg(t, "nest-end", false, vec![(None, "DXF".into(), !svg, act(|a| { a.set.cut.svg = false; a.keep_settings(); a.dirty = true; })), (None, "SVG".into(), svg, act(|a| { a.set.cut.svg = true; a.keep_settings(); a.dirty = true; }))])).kid(off(btn(t, Some("export"), &if n > 1 { say!("Save {n} files") } else { say!("Save the file") }, Look::Main, act(|a| a.nest_save())).id("nest-save").grow(1.0), n == 0 || a.nest_busy())));
    frame(t, "nest", l, Some(foot))
}
fn result(v: &V<'_>, p: &Page, l: &Lot, share: f64, left: Vec<(Said, usize)>, k: &Ask) -> El {
    let (a, t) = (v.a, v.t);
    let mut s = section(t, true);
    s = s.kid(kv(t, say!("Sheet used"), value(t, format!("{} %", fmt(100.0 * share, 1)))).tip(say!("Sheet used"), "", say!("How much of the sheet becomes parts. Of the last sheet only what is taken counts, the rest can be used again")));
    if let Some(d) = l.done.as_ref().filter(|_| l.live.is_none()) {
        let b = &d.bill;
        s = s.kid(kv(t, say!("Cutting time"), value(t, hours(b.secs))).tip(say!("Cutting time"), "", say!("Worked out from usual speeds for this material. Every machine is a little different, the numbers are below")));
        if b.sheets > 0.0 || b.machine > 0.0 {
            let m = a.money();
            s = s.kid(kv(t, say!("Cost"), value(t, m.say(b.sheets + b.machine)))).kid(little(t, say!("{} for sheets, {} for the machine.", m.say(b.sheets), m.say(b.machine)).then(if b.rest > 0.0 { say!("What is left is worth {}.", m.say(b.rest)) } else { Said::default() }, " ")));
        } else { s = s.kid(little(t, say!("Say below what a sheet and an hour cost, then the price stands here."))); }
        if let Some((w, h)) = a.nest_rest() {
            let e = row().gap(8.0).min_h(30.0).justify(Put::Between).kid(line(say!("Left over"), body(), t.ink2)).kid(row().gap(8.0).kid(value(t, dims(w, h))).kid(if p.noted > 0 { text(say!("noted"), small()).ink(t.green) } else { link(t, say!("Keep it"), act(|a| a.nest_keep_rest())).id("nest-keep") }));
            s = s.kid(e.tip(say!("Left over"), "", say!("This piece of the last sheet stays whole. Keep it, and the next time it is used up first")));
        }
    }
    let largest = k.stock.iter().map(|s| (s.w, s.h)).fold((0.0, 0.0), |a: (f64, f64), b| if a.0 * a.1 < b.0 * b.1 { b } else { a });
    let size = dims(largest.0, largest.1);
    for (name, c) in left.iter().take(4) { s = s.kid(note(t, Mood::Bad, if *c > 1 { say!("{name} does not fit on a sheet of {size}, {c} times. Take a larger sheet, or let parts be turned.") } else { say!("{name} does not fit on a sheet of {size}. Take a larger sheet, or let parts be turned.") }, vec![]).margin(8.0, 0.0, 0.0, 0.0)); }
    if let Some(w) = against(a.nest_process(), &l.material, l.thick) { s = s.kid(note(t, Mood::Warn, w, vec![]).margin(8.0, 0.0, 0.0, 0.0)); }
    if !material(&l.material).known() && crate::nest::cloth_of(&l.material).is_none() { s = s.kid(note(t, Mood::Plain, say!("Nobody has said what these are made of, so this counts as steel. Choose a material for the part."), vec![]).margin(8.0, 0.0, 0.0, 0.0)); }
    s.kids(notes(v, p, l))
}
/// What the cutter can't do as it is drawn, alike ones together.
fn notes(v: &V<'_>, p: &Page, l: &Lot) -> Vec<El> {
    let t = v.t;
    let Some(d) = l.done.as_ref().filter(|_| l.live.is_none()) else { return vec![] };
    let mut all: Vec<(Said, usize, (usize, usize))> = vec![];
    let high: Vec<El> = l.flats.iter().filter_map(|f| p.flats.get(*f)).filter(|f| p.takes(f) && f.cut.cares.contains(&app_engine::cutout::Care::Raised)).take(3)
        .map(|f| note(t, Mood::Warn, &say!("{} is not equally thick. The sheet is as thick as its highest place, and the rest is milled down afterwards.", f.name), vec![]).margin(8.0, 0.0, 0.0, 0.0)).collect();
    for (i, j) in d.jobs.iter().enumerate() {
        for n in &j.notes {
            let name = |s: usize| d.nest.sheets[i].spots.get(s).map_or_else(Said::default, |q| part_name(p, &d.of, q.part));
            let (spot, say) = match n {
                Note::Shut { spot, wide, .. } => (*spot, if v.a.set.cut.centre { say!("A hole of {} mm in {} is narrower than the cut. It gets a cross in its middle, for the drill.", fmt(*wide, 2), name(*spot)) } else { say!("A hole of {} mm in {} is narrower than the cut. It is left out.", fmt(*wide, 2), name(*spot)) }),
                Note::Tiny { spot, wide, .. } => (*spot, say!("A hole of {} mm in {} is smaller than this machine cuts well. Drill it for a good fit.", fmt(*wide, 2), name(*spot))),
                Note::Narrow { spot } => (*spot, say!("The cutter does not get into a narrow gap of {}. It stays closed there.", name(*spot))),
                Note::OnLine { spot } => (*spot, say!("There is no room beside {} to begin, so the cut starts on its edge and leaves a small mark.", name(*spot))),
            };
            match all.iter_mut().find(|a| a.0 == say) { Some(a) => a.1 += 1, None => all.push((say, 1, (i, spot))) }
        }
    }
    let lot = p.at.0;
    high.into_iter().chain(all.into_iter().take(5).enumerate().map(|(k, (say, n, at))| note(t, Mood::Warn, if n > 1 { say.then(say!("There are {n} of them."), " ") } else { say }, vec![chip(t, None, say!("Show it"), act(move |a| { a.nest_go(lot, at.0); if let Some(p) = &mut a.nest { p.spot = Some(at.1); } })).id(("nest-show", k))]).margin(8.0, 0.0, 0.0, 0.0))).collect()
}
fn about(v: &V<'_>, f: &crate::nest::Flat) -> El {
    let t = v.t;
    let mut s = section(t, false).kid(head(t, &f.name)).kid(kv(t, say!("Size"), value(t, format!("{} × {} × {}", fmt(f.cut.size.x, 1), fmt(f.cut.size.y, 1), fmt(f.cut.thick, 2)))));
    if material(&f.material).known() { s = s.kid(kv(t, say!("Weighs"), value(t, grams(f.grams)))); }
    s = s.kid(kv(t, say!("Openings"), value(t, f.cut.holes.len().to_string())));
    for c in cares_of(f) { s = s.kid(check(t, Mood::Plain, c, None)); }
    s
}
/// What the machine is, and how parts may lie.
fn how(v: &V<'_>, p: &Page, l: &Lot) -> El {
    let (a, t) = (v.a, v.t);
    let now = a.nest_process();
    let c = &a.set.cut;
    let q = [(Process::Laser, "laser", say!("Laser")), (Process::Plasma, "plasma", say!("Plasma")), (Process::Water, "water", say!("Water"))].map(|(k, id, n)| (None, n, now == k, act(move |a: &mut App| a.nest_set(|c| c.process = id.into())))).to_vec();
    let turn = match c.turn { 0 => say!("Any way"), 1 => say!("In quarters"), 2 => say!("Half a turn, along the grain"), _ => say!("Not at all") };
    let (inside, over, bends, names) = (c.inside, c.over, c.bends, c.names);
    let bent = l.flats.iter().any(|f| { let c = &p.flats[*f].cut; !c.bends.is_empty() || !c.forms.is_empty() });
    let held = l.flats.iter().any(|f| p.flats[*f].part.turn == app_nest::Turn::Half);
    section(t, false).kid(head(t, say!("Cut with"))).kid(seg_words(t, "nest-process", q))
        .kid(label(t, say!("Parts may be turned"))).kid(select(t, "nest-turn", None, turn, 32.0, |a, k| a.nest_turn_menu(k)))
        .maybe((held && c.turn < 2).then(|| little(t, say!("The thread of these pieces runs along the roll, from left to right, so they are turned by half at most.")).margin(5.0, 0.0, 0.0, 0.0)))
        .kid(switch(t, say!("Small parts in holes"), inside, act(move |a| a.nest_set(|c| c.inside = !inside))).id("nest-inside-switch"))
        .kid(off(switch(t, say!("Parts may be turned over"), over, act(move |a| a.nest_set(|c| c.over = !over))).id("nest-over").tip(say!("Parts may be turned over"), "", say!("Only for sheets that look the same on both sides. What is engraved is never turned over")), names))
        .kid(switch(t, say!("Engrave names"), names, act(move |a| a.nest_set(|c| c.names = !names))).id("nest-names-switch"))
        .maybe(bent.then(|| switch(t, say!("Engrave bends and forms"), bends, act(move |a| a.nest_set(|c| c.bends = !bends))).id("nest-bends").tip(say!("Engrave bends and forms"), "", say!("Thin lines on the sheet, where the press has to bend it"))))
}
fn sheets(v: &V<'_>, l: &Lot) -> El {
    let (a, t) = (v.a, v.t);
    let name = SIZES.iter().find(|s| (s.0, s.1) == (a.set.cut.w, a.set.cut.h)).map_or(say!("Your own size"), |s| s.2.clone());
    let sign = a.money().sign();
    let mut s = section(t, false).kid(head(t, say!("Sheets"))).kid(select(t, "nest-size", None, name, 32.0, |a, k| a.nest_size_menu(k)))
        .kid(wide(t, say!("Size"), row().gap(5.0).kid(a.num(N::Own(code("nest w")), "panel", How::Plain)).kid(unit(t, "×")).kid(a.num(N::Own(code("nest h")), "panel", How::Plain)).kid(unit(t, "mm"))).margin(6.0, 0.0, 0.0, 0.0))
        .kid(wide(t, say!("A sheet costs"), row().gap(5.0).kid(unit(t, sign)).kid(a.num(N::Own(code("nest price")), "panel", How::Plain))).tip(say!("A sheet costs"), "", say!("For this material, thickness and size. It is kept")))
        .kid(wide(t, say!("An hour costs"), row().gap(5.0).kid(unit(t, sign)).kid(a.num(N::Own(code("nest hour")), "panel", How::Plain))).tip(say!("An hour costs"), "", say!("Of the machine, with the one who runs it")));
    for (i, w, h) in a.nest_rests(l) { s = s.kid(row().min_h(30.0).gap(8.0).kid(line(&say!("Kept piece {}", dims(w, h)), body(), t.ink2).grow(1.0)).kid(ib_of(t, "close", 24.0, 14.0, false, act(move |a| a.nest_drop_rest(i))).id(("rest", i)).tip(say!("It is gone"), "", ""))); }
    s
}
fn cut(v: &V<'_>, l: &Lot) -> El {
    let (a, t) = (v.a, v.t);
    let c = &a.set.cut;
    let (bridges, trim, centre) = (c.bridges, c.trim, c.centre);
    let q = [(0, say!("None")), (1, say!("Small parts")), (2, say!("All"))].map(|(k, n)| (None, n, bridges == k, act(move |a: &mut App| a.nest_set(|c| c.bridges = k)))).to_vec();
    let mut s = section(t, false).kid(head(t, say!("The cut"))).kid(little(t, say!("Usual numbers for {} of {} mm. Yours are kept.", l.said().inside(), fmt(l.thick, 2))))
        .kid(number(v, say!("Between two parts"), code("nest gap"), "mm")).kid(number(v, say!("Along the edge"), code("nest edge"), "mm"))
        .kid(number(v, say!("Width of the cut"), code("nest kerf"), "mm").tip(say!("Width of the cut"), "", say!("Also called kerf. The cutter goes half of it beside the line, so that parts come out in their true size")))
        .kid(number(v, say!("Way in"), code("nest lead"), "mm").tip(say!("Way in"), "", say!("Also called lead-in. It gets through the sheet this far beside the part, so that the edge stays clean")))
        .kid(number(v, say!("Speed"), code("nest speed"), "m/min")).kid(number(v, say!("Getting through"), code("nest pierce"), "s"))
        .kid(label(t, say!("Tabs"))).kid(seg_words(t, "nest-bridges", q)).kid(little(t, say!("Thin links that hold a part in the sheet, so that it does not tip up and hit the cutter.")).margin(5.0, 0.0, 0.0, 0.0))
        .kid(switch(t, say!("Cut off what is left"), trim, act(move |a| a.nest_set(|c| c.trim = !trim))).id("nest-trim"))
        .kid(switch(t, say!("Mark holes for the drill"), centre, act(move |a| a.nest_set(|c| c.centre = !centre))).id("nest-centre").tip(say!("Mark holes for the drill"), "", say!("Holes narrower than the cut get a small cross in their middle")));
    if a.nest_changed() { s = s.kid(row().margin(10.0, 0.0, 0.0, 0.0).kid(link(t, say!("Usual numbers again"), act(|a| a.nest_usual())).id("nest-usual"))); }
    s
}
/// Sheets as they are sold.
static SIZES: [(f64, f64, Said); 10] = [(1000.0, 500.0, say!("Small, 1000 × 500")), (1250.0, 1250.0, say!("Half, 1250 × 1250")), (2000.0, 1000.0, say!("Medium, 2000 × 1000")), (2500.0, 1250.0, say!("Large, 2500 × 1250")), (3000.0, 1500.0, say!("Full size, 3000 × 1500")), (2440.0, 1220.0, say!("8 × 4 feet, 2440 × 1220")), (600.0, 300.0, say!("Desktop laser, 600 × 300")), (900.0, 600.0, say!("Workshop laser, 900 × 600")), (2000.0, 1400.0, say!("2 m of a fabric roll, 2000 × 1400")), (5000.0, 1400.0, say!("5 m of a fabric roll, 5000 × 1400"))];
impl App {
    pub fn nest_size_menu(&mut self, k: u64) {
        let now = (self.set.cut.w, self.set.cut.h);
        let l = SIZES.iter().map(|s| { let (w, h) = (s.0, s.1); entry(None, s.2.clone(), act(move |a| a.nest_set(|c| (c.w, c.h) = (w, h)))).on(now == (w, h)) }).collect();
        self.open_menu(To::Key(k), Side::Below, l);
    }
    pub fn nest_turn_menu(&mut self, k: u64) {
        let now = self.set.cut.turn;
        let l = [(0, say!("Any way"), say!("Least waste")), (1, say!("In quarters"), Said::default()), (2, say!("Half a turn, along the grain"), say!("Brushed metal, plywood")), (3, say!("Not at all"), say!("As the part lies"))].map(|(i, n, h)| entry(None, n, act(move |a: &mut App| a.nest_set(|c| c.turn = i))).hint(h).on(now == i)).into();
        self.open_menu(To::Key(k), Side::Below, l);
    }
}
/// One colour laid over another that is solid.
fn mix(a: Color, b: Color) -> Color { let k = a.0[3]; Color([a.0[0] * k + b.0[0] * (1.0 - k), a.0[1] * k + b.0[1] * (1.0 - k), a.0[2] * k + b.0[2] * (1.0 - k), 1.0]) }
