//! The page for workshop drawings: views and sizes on the left, the sheet on the right, the paper in the middle.
use super::V;
use super::right::{frame, title};
use crate::app::*;
use crate::kit::*;
use crate::num::{How, N};
use crate::paper::{Hand, Ink, On, reads, view_name};
use crate::theme::*;
use app_paper::{Along, Cell, Unit, Lists, TableId, Form, General, Layer, Look as Way, Machined, Measure, Paper, SCALES, Sheet, Size, Tag, Tolerance, View, ViewId, What, fit, scale_name};
use app_ui::el::{Cursor, Field, Put, Side, To, col, draw, field, icon, key, row, stack, text};
use app_ui::geom::{Color, Pt, Rect, pt, rect, rgb, rgba};
use kern_math::Vec2;
use std::rc::Rc;

/// Fits that are used every day, with what they mean. Capitals are holes, small letters are shafts.
pub const FITS: [(&str, &str); 14] = [
    ("H7", "Pins and bearings slide in by hand"), ("H8", "A little more room than H7"), ("H11", "Wide, only so that it goes in"), ("G7", "Always a little room"), ("N7", "A bearing is pressed in lightly"), ("P7", "Pressed in, it stays there"),
    ("f7", "Runs loose in H7, with oil"), ("g6", "Turns and slides in H7 without play one feels"), ("h6", "Slides into H7 by hand"), ("h9", "As bright steel is sold"), ("js6", "Half in, half out: taps in lightly"), ("k6", "A bearing is pushed on"), ("n6", "Pressed in lightly"), ("p6", "Pressed in, it stays there"),
];
/// Fields of the title block somebody writes in.
const FIELDS: [(Cell, &str); 7] = [(Cell::Title, "Title"), (Cell::Number, "Number"), (Cell::Revision, "Revision"), (Cell::By, "Drawn by"), (Cell::Date, "Date"), (Cell::Material, "Material"), (Cell::Mass, "Mass")];
const SIGNS: [(Cell, &str); 3] = [(Cell::Tolerances, "Own words"), (Cell::Surfaces, "Surfaces"), (Cell::Edges, "Edges")];
/// Whether somebody can write into a field of the title block: its number in [`Cell::ALL`], then those of the template.
pub fn writes(s: &Sheet, i: u8) -> bool { match Cell::ALL.get(i as usize) { Some(c) => FIELDS.iter().chain(&SIGNS).any(|f| f.0 == *c), None => (i as usize) < Cell::ALL.len() + s.more().len() } }

/// What stands in the field itself, without what the part fills in.
fn own(s: &Sheet, c: Cell) -> &str { let t = &s.title; match c { Cell::Title => &t.title, Cell::Number => &t.number, Cell::Revision => &t.revision, Cell::Material => &t.material, Cell::Mass => &t.mass, Cell::By => &t.by, Cell::Date => &t.date, Cell::Tolerances => &t.tolerances, Cell::Surfaces => &t.surfaces, Cell::Edges => &t.edges, _ => "" } }
/// How many decimals sizes can have. None: as many as say something, or three in inches.
const DECIMALS: [(Option<u8>, &str); 5] = [(None, "Auto"), (Some(0), "0"), (Some(1), "0.1"), (Some(2), "0.12"), (Some(3), "0.123")];
const INCHES: [(Option<u8>, &str); 5] = [(None, "Auto"), (Some(1), ".1"), (Some(2), ".12"), (Some(3), ".123"), (Some(4), ".1234")];

/// A field for words. `put` gets them when the field is left.
pub fn write_in(t: T, k: impl std::hash::Hash, now: &str, hint: &str, side: Put, put: impl Fn(&mut App, String) + 'static) -> El {
    let put = Rc::new(put);
    let (p, q, was, old) = (put.clone(), put, now.to_string(), now.to_string());
    field(Field { text: now.into(), hint: hint.into(), ty: mid(), color: t.ink, hint_color: t.ink3, mark: t.blue_soft, put: side, change: None, enter: Some(Rc::new(move |s| { let (p, same) = (p.clone(), s == was); act(move |a| if !same { p(a, s.clone()); }) })), leave: Some(Rc::new(move |s| { let (q, same) = (q.clone(), s == old); act(move |a| if !same { q(a, s.clone()); }) })), cancel: None })
        .id(k).h(28.0).pad(9.0, 0.0).round(R1).fill(t.field).ring(0.5, t.line).hover_ring(1.0, t.blue_line)
}

// ---- left ----
fn item(t: T, k: impl std::hash::Hash, ic: &'static str, name: String, on: bool, does: Act, more: Option<El>) -> El {
    let e = row().id(k).h(32.0).pads(0.0, 8.0, 0.0, 8.0).gap(11.0).round(R2).cursor(Cursor::Hand).click(does).kid(icon(ic, 19.0)).kid(text(name, body()).shrink(1.0).grow(1.0)).maybe(more);
    if on { e.fill(t.blue_soft).ink(t.blue_ink) } else { e.ink(t.ink).hover(t.hover).press(t.press) }
}
fn view_icon(s: &Sheet, v: &View) -> &'static str { match v.what { What::Section { .. } => "secview", What::Detail { .. } => "detail", _ => if view_name(s, v) == "3D view" { "cube" } else { "view" } } }
fn size_icon(m: &Measure) -> &'static str { match m { Measure::Frame { .. } | Measure::Datum { .. } => "tolerance", Measure::Finish { .. } => "finish", Measure::Note { .. } => "note", Measure::Hole { .. } => "hole", _ => "size" } }

/// `Sheet 2`, or what is on it if that is one thing.
fn sheet_name(l: &[std::sync::Arc<Sheet>], i: usize) -> String {
    let (s, n) = (&l[i], i + 1);
    if s.list > 0 { if l.iter().filter(|s| s.list > 0).count() > 1 { format!("Sheet {n}, parts list {}", s.list) } else { format!("Sheet {n}, parts list") } } else if !s.views.is_empty() && s.views.iter().all(|v| s.is_apart(v.id)) { format!("Sheet {n}, pulled apart") } else if !s.views.is_empty() && s.views.iter().all(|v| s.lay(v.id) == app_paper::Lay::Flat) { format!("Sheet {n}, flat pattern") } else { format!("Sheet {n}") }
}

pub fn left(v: &mut V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let (Some(p), Some(w)) = (a.paper(), a.work()) else { return row() };
    let all = col().id("left").scroll().pads(0.0, 0.0, 16.0, 0.0);
    let Some(s) = a.sheet_now() else { return all.kid(para(if a.stuck() { "No drawing yet" } else { "The drawing is being made" }, body(), t.ink3).margin(10.0, 16.0, 0.0, 16.0)) };
    let mut e = all;
    let n = w.sheets().len();
    e = e.kid(row().min_h(40.0).pads(6.0, 10.0, 2.0, 16.0).kid(line(if n > 1 { "Sheets" } else { "Drawing" }, size(16.0).weight(600), t.ink).grow(1.0)).kid(ib_small(t, "plus", false, act(|a| a.paper_new())).id("new-sheet").tip("New sheet", "", "One more page of the same drawing")));
    if n > 1 {
        e = e.kid(col().pad(8.0, 0.0).kids((0..n).map(|i| {
            let q = &w.sheets()[i];
            let more = ib_small(t, "trash", false, act(move |a| a.paper_drop(i))).tip("Delete this sheet", "", "");
            item(t, ("sheet", i), "drawing", sheet_name(w.sheets(), i), i == p.at, act(move |a| a.paper_go(i)), Some(row().gap(4.0).kid(text(q.paper.name(), small()).ink(t.ink3)).kid(more)))
        })));
    }
    if s.list > 0 { return e.kid(para("This sheet holds the parts list. It gets longer or shorter with the assembly.", body(), t.ink3).margin(8.0, 16.0, 0.0, 16.0)); }
    e = e.kid(row().min_h(36.0).pads(6.0, 10.0, 2.0, 16.0).kid(line("Views", size(14.0).weight(600), t.ink2).grow(1.0)).kid(ib_small(t, "plus", false, act(|a| a.view_menu(key("add-view")))).id("add-view").tip("Add a view", "", "From any side, or in 3D")));
    e = e.kid(col().pad(8.0, 0.0).kids(s.views.iter().map(|q| {
        let id = q.id;
        let own = q.scale.filter(|k| (k / s.scale - 1.0).abs() > 1e-9).map(|k| text(scale_name(k), small()).ink(t.ink3));
        item(t, ("paper-view", id), view_icon(s, q), view_name(s, q), p.sel == Some(On::View(id)), act(move |a| a.paper_select(Some(On::View(id)))), own)
    })));
    if !s.tables.is_empty() {
        e = e.kid(row().min_h(36.0).pads(6.0, 16.0, 2.0, 16.0).kid(line("Tables", size(14.0).weight(600), t.ink2).grow(1.0)));
        e = e.kid(col().pad(8.0, 0.0).kids(s.tables.iter().map(|q| {
            let id = q.id;
            let of = if let Some(view) = q.what.view() { s.view(view).map(|v| text(view_name(s, v), small()).ink(t.ink3)) } else { None };
            item(t, ("paper-table", id), "table", s.table_name(id), p.sel == Some(On::Table(id)), act(move |a| a.paper_select(Some(On::Table(id)))), of)
        })));
    }
    e = e.kid(check_list(v)).kid(row().h(1.0).margin(10.0, 0.0, 0.0, 0.0).fill(t.line2));
    let values = |q: &Size| p.drawn.as_ref().and_then(|d| d.page.sizes.iter().find(|m| m.size == q.id)).map(|m| m.value);
    e = e.kid(row().min_h(36.0).pads(8.0, 16.0, 2.0, 16.0).kid(line("Dimensions", size(14.0).weight(600), t.ink2).grow(1.0)).kid(text(s.sizes.len().to_string(), small()).ink(t.ink3)));
    if s.sizes.is_empty() { e = e.kid(para("Take Dimension above and click a line.", body(), t.ink3).margin(2.0, 16.0, 0.0, 16.0)); }
    e.kid(col().pad(8.0, 0.0).kids(s.sizes.iter().map(|q| {
        let id = q.id;
        let name = if let Measure::Note { text, .. } = &q.what { text.lines().next().unwrap_or("Note").to_string() } else { q.what.name().to_string() };
        let say = values(q).map(|v| reads(s, q, v));
        let gone = say.is_none() && p.drawn.is_some() && !p.busy;
        let more = if gone { Some(icon("warn", 17.0).ink(t.amber)) } else { say.map(|s| text(s, mid().even()).shrink(0.0)) };
        item(t, ("paper-size", id), size_icon(&q.what), name, p.sel == Some(On::Size(id)), act(move |a| a.paper_select(Some(On::Size(id)))), more)
    })))
}

/// What a workshop would have to ask, and what does not work any more.
fn check_list(v: &V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let Some(p) = a.paper() else { return row() };
    let mut e = col().pads(6.0, 16.0, 0.0, 16.0).kid(head(t, "Check"));
    let troubles = p.drawn.as_ref().map_or(&[][..], |d| &d.page.troubles[..]);
    for q in troubles.iter().take(6) {
        let on = q.size.map(On::Size).or(q.table.map(On::Table)).or(q.view.map(On::View));
        e = e.kid(check(t, Mood::Warn, q.why.clone(), on.map(|o| link(t, "Show", act(move |a| a.paper_select(Some(o)))))));
    }
    if a.asm().is_none() && a.work().is_some_and(|w| w.shown.len() > 2 && w.cases().next().is_none()) {
        e = e.kid(note(t, Mood::Plain, "This part has several bodies. As an assembly its drawing also shows them pulled apart, and equal ones share a row of the parts list.", vec![chip(t, None, "Make an assembly of it", act(|a| { a.close_paper(); a.assembly_of_bodies(); }))]).margin(0.0, 0.0, 6.0, 0.0));
    }
    let Some(l) = &p.lacks else { return e.kid(para("Looking for what is missing", body(), t.ink3)) };
    if l.is_empty() { return if troubles.is_empty() { e.kid(check(t, Mood::Good, "Everything has its size", None)) } else { e }; }
    let cures = l.iter().filter(|q| q.fix.is_some()).count();
    for (i, q) in l.iter().enumerate().take(6) { e = e.kid(check(t, Mood::Warn, q.name.clone(), q.fix.is_some().then(|| link(t, "Add", act(move |a| a.paper_cure(Some(i))))))).kid(para(q.why.clone(), small(), t.ink3).margin(0.0, 0.0, 6.0, 26.0)); }
    if l.len() > 6 { e = e.kid(para(format!("And {} more", l.len() - 6), small(), t.ink3).margin(0.0, 0.0, 6.0, 26.0)); }
    if cures > 1 { e = e.kid(btn(t, Some("autosize"), "Add all of them", Look::Plain, act(|a| a.paper_cure(None))).margin(4.0, 0.0, 0.0, 0.0)); }
    e
}

// ---- right ----
fn choices<K: PartialEq + Copy + 'static>(t: T, id: &'static str, list: &[(K, &str)], now: K, set: impl Fn(&mut App, K) + Copy + 'static) -> El { seg_words(t, id, list.iter().map(|(k, n)| { let k = *k; (None, (*n).to_string(), k == now, act(move |a| set(a, k))) }).collect()) }
fn number(v: &V<'_>, name: &str, k: &'static str, unit: &str) -> El { row().min_h(34.0).gap(10.0).justify(Put::Between).kid(line(name, body(), v.t.ink2)).kid(row().gap(5.0).kid(v.a.num(N::Own(k), "paper", How::Plain)).maybe((!unit.is_empty()).then(|| text(unit, body()).ink(v.t.ink3)))) }
fn named(t: T, name: &str, e: El) -> El { row().min_h(33.0).gap(10.0).kid(line(name, body(), t.ink2).w(88.0).shrink(0.0)).kid(e.grow(1.0)) }

pub fn right(v: &mut V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let (Some(p), Some(s)) = (a.paper(), a.sheet_now()) else { return row() };
    let done = |more: Option<El>| Some(row().gap(8.0).kid(btn(t, None, "Done", Look::Main, act(|a| a.paper_select(None))).grow(1.0)).maybe(more));
    let bin = || Some(ib_of(t, "trash", 34.0, 19.0, false, act(|a| a.paper_delete())).tip("Delete it", "Del", ""));
    match p.sel {
        Some(On::Size(id)) if s.get(id).is_some() => { let q = s.get(id).cloned(); let Some(q) = q else { return row() }; let l = size_panel(v, &q); frame(t, ("paper-size-of", id), l, done(bin())) }
        Some(On::View(id)) if s.view(id).is_some() => { let l = view_panel(v, s, id); frame(t, ("paper-view-of", id), l, done(bin())) }
        Some(On::Table(id)) if s.table(id).is_some() => { let l = table_panel(v, s, id); frame(t, ("paper-table-of", id), l, Some(row().gap(8.0).kid(btn(t, None, "Done", Look::Main, act(|a| a.paper_select(None))).grow(1.0)).kid(btn(t, None, "CSV", Look::Plain, act(|a| a.paper_save("csv"))).id("table-csv").tip("Save as CSV", "", "This table for a spreadsheet")).maybe(bin()))) }
        Some(On::Template) => { let l = template_panel(v, s); frame(t, "paper-template", l, done(None)) }
        Some(On::Change) => { let l = change_panel(v, s); frame(t, "paper-change", l, Some(row().gap(8.0).kid(btn(t, None, &format!("Write it down as {}", s.next_change()), Look::Main, act(|a| a.paper_revise())).id("write-change").grow(1.0)).kid(btn(t, None, "Close", Look::Plain, act(|a| a.paper_select(None)))))) }
        _ => {
            let l = sheet_panel(v, s);
            frame(t, "paper-sheet", l, Some(row().gap(8.0).kid(btn(t, None, "Save as PDF", Look::Main, act(|a| a.paper_save("pdf"))).id("paper-pdf").grow(1.0).tip("Save as PDF", "", "All sheets, to print or to send")).kid(btn(t, None, "DXF", Look::Plain, act(|a| a.paper_save("dxf"))).id("paper-dxf").tip("Save as DXF", "", "This sheet as lines for other CAD programs"))))
        }
    }
}

/// What the tolerances of the whole sheet mean.
pub fn meaning(g: General, u: Unit) -> String {
    if u == Unit::Inch { let (l, a) = g.places(); return format!("{}, and ±{a}° for angles. So most workshops in America read it; no standard says it.", l.iter().map(|(n, t)| format!("±{} in with {n} decimals", fmt(*t, 4))).collect::<Vec<_>>().join(", ")); }
    let l = |d: f64| g.length(d).map_or(String::new(), |t| fmt(t, 2)); format!("ISO 2768: ±{} mm for 6 to 30 mm, ±{} mm for 120 to 400 mm.", l(20.0), l(200.0))
}

fn sheet_panel(v: &V<'_>, s: &Sheet) -> Vec<El> {
    let (a, t) = (v.a, v.t);
    let all = a.paper().and_then(|p| p.solids.clone());
    let says = if s.list > 0 { format!("{}, parts list", s.paper.name()) } else { String::new() };
    let says = if s.list > 0 { says } else { format!("{}, {}, {} angle", s.paper.name(), scale_name(s.scale), if s.third { "third" } else { "first" }) };
    let inch = s.unit == Unit::Inch;
    let z = s.size();
    let units = section(t, false).kid(head(t, "Sizes"))
        .kid(label(t, "Written in")).kid(choices(t, "paper-unit", &[(false, "Millimetres"), (true, "Inches")], inch, move |a, on| { let both = a.sheet_now().is_some_and(|s| s.both); a.paper_unit(on, both); }))
        .kid(switch(t, if inch { "Millimetres behind them" } else { "Inches behind them" }, s.both, act(|a| if let Some((i, b)) = a.sheet_now().map(|s| (s.unit == Unit::Inch, s.both)) { a.paper_unit(i, !b); })).id("paper-both"))
        .kid(label(t, "Decimals")).kid(choices(t, "paper-places", if inch { &INCHES } else { &DECIMALS }, s.places, |a, n| a.paper_places(n)));
    let shape = section(t, true)
        .kid(label(t, "Paper")).kid(choices(t, "paper-size", &Paper::ISO.map(|p| (p, p.name())), s.paper, |a, p| a.paper_shape(Some(p), None, None, None)))
        .kid(choices(t, "paper-ansi", &Paper::ANSI.map(|p| (p, p.name())), s.paper, |a, p| a.paper_shape(Some(p), None, None, None)).margin(6.0, 0.0, 0.0, 0.0))
        .kid(para(if s.paper.american() { format!("Paper of America, {} × {} inches.", fmt(z.x / 25.4, 1), fmt(z.y / 25.4, 1)) } else { format!("{} × {} mm. A to E is the paper of America.", fmt(z.x, 0), fmt(z.y, 0)) }, small(), t.ink3).margin(6.0, 0.0, 6.0, 0.0))
        .kid(choices(t, "paper-way", &[(false, "Lying"), (true, "Standing")], s.upright, |a, u| a.paper_shape(None, Some(u), None, None)).margin(6.0, 0.0, 0.0, 0.0))
        .maybe((s.list == 0).then(|| col().kid(label(t, "Scale")).kid(select(t, "paper-scale", None, &scale_name(s.scale), 32.0, |a, k| a.scale_menu(k, None)))))
        .kid(label(t, "Projection")).kid(choices(t, "paper-angle", &[(false, "First angle"), (true, "Third angle")], s.third, |a, u| a.paper_shape(None, None, None, Some(u))))
        .kid(para(if s.third { "As in America: the view from the right stands at the right." } else { "As in Europe and India: the view from the left stands at the right." }, small(), t.ink3).margin(6.0, 0.0, 0.0, 0.0));
    let line_of = |(c, name): &(Cell, &str)| {
        let c = *c;
        let hint = all.as_ref().map_or(String::new(), |all| if own(s, c).is_empty() { s.cell(c, all) } else { String::new() });
        let i = Cell::ALL.iter().position(|q| *q == c).unwrap_or(0) as u8;
        named(t, name, write_in(t, ("cell", i), own(s, c), &hint, Put::End, move |a, x| a.cell_set(c, &x)))
    };
    let block = section(t, false).kid(head(t, "Title block")).kids(FIELDS.iter().map(line_of))
        .kids(s.more().into_iter().enumerate().map(|(i, (name, now))| { let n = name.clone(); named(t, &name, write_in(t, ("cell", (Cell::ALL.len() + i) as u8), &now, "", Put::End, move |a, x| a.more_set(&n, &x))) }))
        .kid(btn(t, Some("sheetsize"), if s.template.is_some() { "Company, logo, frame" } else { "Add company and logo" }, Look::Plain, act(|a| a.paper_select(Some(On::Template)))).id("open-template").margin(8.0, 0.0, 0.0, 0.0));
    let rest = section(t, false).kid(head(t, "For everything without its own sign"))
        .kid(label(t, "Tolerance")).kid(choices(t, "paper-general", &[(General::Fine, "Fine"), (General::Medium, "Medium"), (General::Coarse, "Coarse")], s.general, |a, g| a.paper_all(move |l, _, _| { for s in l.iter_mut() { std::sync::Arc::make_mut(s).general = g; } Ok(Default::default()) })))
        .kid(para(if s.title.tolerances.is_empty() { meaning(s.general, s.unit) } else { "Your own words stand in the title block instead.".into() }, small(), t.ink3).margin(6.0, 0.0, 6.0, 0.0)).kids(SIGNS.iter().map(line_of));
    let more = section(t, false).kid(head(t, "On the sheet"))
        .kid(switch(t, "Table of fits", s.fits, act(|a| a.paper_set(|s| s.fits = !s.fits))).id("paper-fits"))
        .kid(switch(t, "Parts list", s.parts || a.work().is_some_and(|w| w.sheets().iter().any(|s| s.list > 0)), act(|a| a.paper_parts())).id("paper-parts"))
        .kid(row().gap(6.0).margin(8.0, 0.0, 0.0, 0.0).kid(btn(t, None, "Sort the sizes", Look::Plain, act(|a| a.paper_do(|s, all| { s.arrange(all, app_paper::Arrange::All); Ok(Default::default()) }))).even().tip("Sort the sizes", "", "Every size you did not place yourself gets a free place")).kid(btn(t, None, "Start again", Look::Plain, act(|a| a.paper_again())).even().tip("Start again", "", "Lays out the whole sheet anew. The title block stays.")));
    vec![title(t, None, "Sheet", Some(para(says, body(), t.ink2))), shape, block, units, rest, more]
}

/// The name, the sign, the fields and the frames of a company.
fn template_panel(v: &V<'_>, s: &Sheet) -> Vec<El> {
    let (a, t) = (v.a, v.t);
    let q = s.template.as_deref().cloned().unwrap_or_default();
    let has = s.template.is_some();
    let mut e = section(t, true);
    let kept = a.templates();
    if !kept.is_empty() { let name = if has { crate::frames::called(&q) } else { "None".into() }; e = e.kid(label(t, "Template")).kid(select(t, "template-pick", None, &name, 32.0, |a, k| a.template_menu(k))); }
    e = e.kid(label(t, "Company")).kid(write_in(t, "company", &q.company, "Its name, large above the title block", Put::Start, |a, x| a.template_set(|t| t.company = x.trim().into())))
        .kid(label(t, "Logo")).kid(row().gap(6.0).kid(btn(t, Some("image"), if q.logo.is_some() { "Another picture" } else { "Choose a picture" }, Look::Plain, act(|a| crate::dialog::logo(a, |a, p| a.template_logo(p)))).id("template-logo").grow(1.0)).maybe(q.logo.is_some().then(|| ib_of(t, "trash", 34.0, 19.0, false, act(|a| a.template_set(|t| t.logo = None))).tip("Without a logo", "", ""))))
        .kid(para("PNG, JPG, SVG or DXF. It is printed in black, with clean edges at any size.", small(), t.ink3).margin(6.0, 0.0, 0.0, 0.0));
    let mut f = section(t, false).kid(head(t, "Fields of your own"));
    for (i, (name, now)) in q.more.iter().enumerate() {
        f = f.kid(row().gap(6.0).margin(0.0, 0.0, 6.0, 0.0).kid(write_in(t, ("field-name", i), name, "Name", Put::Start, move |a, x| if !x.trim().is_empty() { a.template_set(|t| if let Some(m) = t.more.get_mut(i) { m.0 = x.trim().into(); }); }).even()).kid(write_in(t, ("field-value", i), now, "Usual words", Put::Start, move |a, x| a.template_set(|t| if let Some(m) = t.more.get_mut(i) { m.1 = x.trim().into(); })).even()).kid(ib_small(t, "trash", false, act(move |a| a.template_set(|t| if i < t.more.len() { t.more.remove(i); }))).tip("Without this field", "", "")));
    }
    f = f.kid(btn(t, Some("plus"), "Add a field", Look::Plain, act(|a| a.template_set(|t| { let n = (1..).map(|i| if i == 1 { "Customer".to_string() } else { format!("Field {i}") }).find(|n| !t.more.iter().any(|m| m.0 == *n)).unwrap_or_default(); t.more.push((n, String::new())); }))).id("template-field"))
        .kid(para("Customer, order, checked by: each gets its place in the title block. What stands here is written on every drawing until one says something else.", small(), t.ink3).margin(6.0, 0.0, 0.0, 0.0));
    let mut g = section(t, false).kid(head(t, "Frame of your own"));
    for (i, p) in q.pages.iter().enumerate() {
        let on = crate::frames::paper_name(p.size);
        g = g.kid(row().min_h(34.0).gap(8.0).kid(icon("sheetsize", 18.0).ink(t.ink2)).kid(line(on, body(), t.ink).grow(1.0)).kid(line(count(p.fields(), "field", "fields"), small(), t.ink3)).kid(ib_small(t, "trash", false, act(move |a| a.template_set(|t| if i < t.pages.len() { t.pages.remove(i); }))).tip("The usual frame instead", "", "")));
    }
    g = g.kid(col().gap(6.0).kid(btn(t, Some("import"), "Open a frame", Look::Plain, act(|a| crate::dialog::drawing(a, |a, p| a.template_frame(p)))).id("template-frame").tip("Open a frame", "", "A DXF or SVG file of a sheet in its real size")).kid(btn(t, Some("export"), "Save an example", Look::Plain, act(|a| { let n = format!("Frame {}.dxf", a.sheet_now().map_or("A4", |s| s.paper.name())); crate::dialog::save(a, "Save the usual frame", &n, ("DXF drawing", "dxf"), |a, p| a.template_example(p)); })).id("template-example").tip("Save an example", "", "The usual frame, to be changed in any CAD program")))
        .kid(para("Words in curly brackets are filled in: {title}, {number}, {revision}, {material}, {mass}, {scale}, {drawn by}, {date}, {sheet}, {sheets}, {company}, {logo}. Any other name becomes a field of your own. Fields of AutoCAD and SolidWorks are understood too. On paper without a frame of its own the usual one is drawn.", small(), t.ink3).margin(8.0, 0.0, 0.0, 0.0));
    let mut l = vec![title(t, None, "Template", Some(para("What your company has on every drawing", body(), t.ink2))), e, f, g];
    if has { l.push(section(t, false).kid(switch(t, "Use it for new drawings", a.template_kept(), act(|a| a.template_always())).id("template-always")).kid(para(if a.template_kept() { "New drawings begin with it. What you change here changes it for them too, and older drawings keep theirs." } else { "It belongs to this drawing alone so far, and goes with its file. A colleague who opens the file can switch this on to have it too." }, small(), t.ink3))); }
    l
}

fn view_panel(v: &V<'_>, s: &Sheet, id: ViewId) -> Vec<El> {
    let t = v.t;
    let Some(q) = s.view(id) else { return vec![] };
    let of = q.what.of().and_then(|o| s.view(o)).map(|o| format!("Taken from “{}”", view_name(s, o)));
    let mut e = section(t, true);
    e = e.kid(named(t, if matches!(q.what, What::Section { .. } | What::Detail { .. }) { "Letter" } else { "Title" }, write_in(t, ("view-name", id), &q.name, "None", Put::End, move |a, x| a.view_set(id, move |v| v.name = x.trim().to_string()))));
    e = e.kid(label(t, "Scale")).kid(select(t, "view-scale", None, &q.scale.map_or_else(|| "As the sheet".into(), scale_name), 32.0, move |a, k| a.scale_menu(k, Some(id))));
    if let What::Detail { .. } = q.what { e = e.kid(number(v, "Radius of the circle", "paper r", s.unit.name()).margin(6.0, 0.0, 0.0, 0.0)); }
    if let What::Section { from, .. } | What::Beside { from, .. } = q.what {
        e = e.kid(label(t, "Seen from")).kid(seg(t, "view-side", true, [("up", 0.0, 1.0), ("down", 0.0, -1.0), ("left", -1.0, 0.0), ("right", 1.0, 0.0)].into_iter().map(|(ic, x, y)| (Some(ic), String::new(), (from.x - x).abs() + (from.y - y).abs() < 1e-6, act(move |a| a.paper_do(move |s, all| { s.aim(all, id, Vec2::new(x, y)); Ok(Default::default()) })))).collect()));
    }
    let flip = |name: &str, on: bool, f: fn(&mut View)| switch(t, name, on, act(move |a| a.view_set(id, f)));
    let mut m = section(t, false).kid(head(t, "Shows")).kid(flip("Hidden lines", q.hidden, |v| v.hidden = !v.hidden)).kid(flip("Centre lines", q.marks, |v| v.marks = !v.marks)).kid(flip("Soft edges", q.smooth, |v| v.smooth = !v.smooth)).kid(flip("Shaded", q.shade, |v| v.shade = !v.shade)).kid(flip("Numbers of the parts", q.numbers, |v| v.numbers = !v.numbers));
    if matches!(q.what, What::From(_)) && v.a.paper().and_then(|p| p.solids.as_ref()).is_some_and(|s| s.opens()) { m = m.kid(flip("Pulled apart", q.apart, |v| v.apart = !v.apart)); }
    if matches!(q.what, What::Section { .. } | What::Beside { .. }) { m = m.kid(flip("Stay in line", !q.loose, |v| v.loose = !v.loose)); }
    if q.numbers { m = m.kid(para("Each part has its number once: in a section if one shows it, else in the first view with numbers.", small(), t.ink3).margin(4.0, 0.0, 0.0, 0.0)); }
    let mut l = vec![title(t, None, &view_name(s, q), of.map(|o| para(o, body(), t.ink2))), e, m];
    // which parts a section opens
    if let Some((_, cuts)) = v.a.paper().and_then(|p| p.drawn.as_ref()?.cuts.iter().find(|c| c.0 == id)) && cuts.len() > 1 {
        l.push(section(t, false).kid(head(t, "Cut open")).kids(cuts.iter().map(|(no, name, whole)| { let (no, whole) = (*no, *whole); switch(t, name, !whole, act(move |a| a.paper_do(move |s, all| { s.leave_whole(all, id, no, !whole); s.arrange(all, app_paper::Arrange::New); Ok(Default::default()) }))).id(("cut", no)) })).kid(para("Screws, pins and shafts are left whole by themselves, as it is usual: there is nothing to see in them.", small(), t.ink3).margin(4.0, 0.0, 0.0, 0.0)));
    }
    l
}

fn table_panel(v: &V<'_>, s: &Sheet, id: TableId) -> Vec<El> {
    let (a, t) = (v.a, v.t);
    let (Some(q), Some(all)) = (s.table(id), a.paper().and_then(|p| p.solids.as_ref())) else { return vec![] };
    let sub = match &q.what { Lists::Holes { view, .. } | Lists::Bends { view } => s.view(*view).map(|v| format!("Of “{}”", view_name(s, v))), Lists::Changes => Some("By the letters in the title block".into()), Lists::Own(_) => Some("It follows the part".into()) };
    let mut l = vec![title(t, None, &s.table_name(id), sub.map(|o| para(o, body(), t.ink2)))];
    match &q.what {
        Lists::Holes { zero, each, .. } => {
            let mut e = section(t, true).kid(label(t, "Rows")).kid(choices(t, "table-each", &[(true, "Each by itself"), (false, "Equal ones together")], *each, move |a, on| a.table_set(id, move |t| if let Lists::Holes { each, .. } = &mut t.what { *each = on; })));
            if *each {
                let own = s.zero_name(all, id);
                e = e.kid(label(t, "Places are counted from")).kid(choices(t, "table-zero", &[(false, own), (true, "Another place")], !zero.is_empty(), move |a, other| if other { a.paper_hand(Hand::Zero(id)); } else { a.table_set(id, |t| if let Lists::Holes { zero, .. } = &mut t.what { zero.clear(); }); }))
                    .kid(para("From the lower left corner of the part, or the axis of a round one. Another place: click a hole, or an upright and a level edge one after the other. The circle with X and Y shows it.", small(), t.ink3).margin(6.0, 0.0, 0.0, 0.0));
            } else { e = e.kid(para("Without places. The sizes that say where the holes are have to be on the sheet: see Check.", small(), t.ink3).margin(6.0, 0.0, 0.0, 0.0)); }
            l.push(e);
        }
        Lists::Changes => {
            let mut e = section(t, true);
            for (i, c) in s.changes.iter().enumerate().rev().take(10) {
                e = e.kid(label(t, &c.letter)).kid(write_in(t, ("change", i), &c.what, "What has changed", Put::Start, move |a, x| if !x.trim().is_empty() { a.change_words(i, move |c| c.what = x.trim().into()); }))
                    .kid(row().gap(6.0).margin(5.0, 0.0, 4.0, 0.0).kid(write_in(t, ("change-date", i), &c.date, "Date", Put::Start, move |a, x| a.change_words(i, move |c| c.date = x.trim().into())).even()).kid(write_in(t, ("change-by", i), &c.by, "By", Put::Start, move |a, x| a.change_words(i, move |c| c.by = x.trim().into())).even()));
            }
            l.push(e.kid(btn(t, Some("history"), "Write a change down", Look::Plain, act(|a| a.paper_select(Some(On::Change)))).margin(8.0, 0.0, 0.0, 0.0)));
        }
        Lists::Bends { .. } => l.push(section(t, true).kid(para("Up is towards who looks at the flat sheet, Down away from it. X and Y tell where a bend lies from the lower left corner. How much a bend takes follows from the K factor under Flat pattern of the part.", small(), t.ink3))),
        Lists::Own(_) => {}
    }
    let n = s.table_rows(all, id).len();
    let mut e = section(t, l.len() == 1);
    if n > 5 { e = e.kid(label(t, "Blocks beside each other")).kid(choices(t, "table-across", &[(1, "1"), (2, "2"), (3, "3"), (4, "4")], q.across.max(1), move |a, n| a.table_set(id, move |t| t.across = n))); }
    if q.held { e = e.kid(btn(t, None, "Place it by itself", Look::Plain, act(move |a| a.paper_do(move |s, all| { s.free_table(all, id); Ok(Default::default()) }))).margin(8.0, 0.0, 0.0, 0.0)); } else { e = e.kid(para("Drag it where you like.", small(), t.ink3).margin(6.0, 0.0, 0.0, 0.0)); }
    l.push(e);
    l
}
/// Before a change is written down: what is different, and what will stand in the list.
fn change_panel(v: &V<'_>, s: &Sheet) -> Vec<El> {
    let (a, t) = (v.a, v.t);
    let Some(p) = a.paper() else { return vec![] };
    let first = s.changes.is_empty();
    let hint = if first { "First issue" } else if p.changed.is_empty() { "What has changed" } else { "What stands below" };
    let e = section(t, true).kid(write_in(t, "change-words", &p.words, hint, Put::Start, |a, x| if let Some(p) = &mut a.paper { p.words = x; }));
    let e = if first { e.kid(para("Write the first one down when the drawing leaves your hands. From then on it knows by itself what is different, and marks it with a letter in a triangle.", small(), t.ink3).margin(8.0, 0.0, 0.0, 0.0)) }
        else if p.changed.is_empty() { e.kid(para(format!("Nothing on the sheet has changed since {}.", s.changes.last().map_or("", |c| &c.letter)), body(), t.ink2).margin(8.0, 0.0, 0.0, 0.0)) }
        else {
            let more = p.changed.len().saturating_sub(12);
            e.kid(head(t, &format!("Different since {}", s.changes.last().map_or("", |c| &c.letter)))).kids(p.changed.iter().take(12).map(|c| para(c.clone(), body(), t.ink).margin(0.0, 0.0, 5.0, 0.0))).maybe((more > 0).then(|| para(format!("And {more} more"), small(), t.ink3)))
                .kid(para("Leave the field empty, and this is what the list says.", small(), t.ink3).margin(4.0, 0.0, 0.0, 0.0))
        };
    vec![title(t, None, &format!("Revision {}", s.next_change()), Some(para("What has changed, for the list on the sheet", body(), t.ink2))), e]
}

/// What a tolerance of form or place asks for, in plain words.
pub fn plain(s: &Sheet, f: Form, value: f64, round: bool) -> String {
    let (x, half) = (s.zone(value), s.zone(value / 2.0));
    match f {
        Form::Position if round => format!("Its middle may be {half} off its exact place."), Form::Position => format!("It may be {half} off its exact place on each side."),
        Form::Coaxial => format!("Its axis may be {half} beside that of the reference."), Form::Symmetric => format!("Its middle may be {half} beside that of the reference."),
        Form::Flat => format!("No place of the face is more than {x} higher than another."), Form::Straight => format!("The line may bend by {x}."), Form::Round => format!("Each circle of it may be {x} out of round."), Form::Cylinder => format!("The whole wall may be {x} off a true cylinder."),
        Form::Line | Form::Surface => format!("The shape may be {half} off to each side."), Form::Angle => format!("The face may lean {x} out of its angle."), Form::Square => format!("It may lean {x} over its whole length."), Form::Parallel => format!("Its distance to the reference may change by {x}."),
        Form::Runout => format!("A gauge on it may move {x} in one turn."), Form::FullRunout => format!("A gauge that goes along the whole face may move {x}."),
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Sort { None, Fit, Both, Limits, Range, Exact, Info }
const SORTS: [(Sort, &str, &str); 7] = [(Sort::None, "As the sheet says", "The tolerance for all sizes holds"), (Sort::Fit, "Fit", "H7, g6 and so on, for things that go into each other"), (Sort::Both, "Plus and minus", "As much larger as smaller"), (Sort::Limits, "Upper and lower limit", "Each by itself"), (Sort::Range, "Largest and smallest", "Both sizes written out"), (Sort::Exact, "Exact, in a frame", "A tolerance of position says how far off it may be"), (Sort::Info, "For information", "In brackets: it follows from others and is not checked")];
fn sort_of(t: &Tolerance) -> Sort { match t { Tolerance::None => Sort::None, Tolerance::Fit { .. } => Sort::Fit, Tolerance::Both(_) => Sort::Both, Tolerance::Limits { .. } => Sort::Limits, Tolerance::Range { .. } => Sort::Range, Tolerance::Exact => Sort::Exact, Tolerance::Info => Sort::Info } }

fn size_panel(v: &V<'_>, q: &Size) -> Vec<El> {
    let (a, t) = (v.a, v.t);
    let id = q.id;
    let Some(s) = a.sheet_now() else { return vec![] };
    let u = s.unit.name();
    let shown = a.paper().and_then(|p| p.drawn.as_ref()?.page.sizes.iter().find(|m| m.size == id).copied());
    let value = shown.map(|m| m.value);
    let number_like = !matches!(q.what, Measure::Frame { .. } | Measure::Datum { .. } | Measure::Finish { .. } | Measure::Note { .. });
    let mut l = vec![title(t, None, q.what.name(), None)];
    let mut e = section(t, true);
    if number_like && let Some(x) = value {
        match a.size_drive(id) {
            Some(n) => {
                let from = a.info(&n).map(|i| i.name).unwrap_or_default();
                e = e.kid(row().min_h(40.0).gap(6.0).kid(line("Size", body(), t.ink2).grow(1.0)).kid(a.num(n, "paper", How::Big))).kid(para(format!("{from} of the part{}. Change it here and the part changes too.", if s.unit == Unit::Inch { ", in millimetres" } else { "" }), small(), t.ink3));
                if s.unit == Unit::Inch { e = e.kid(kv(t, "On the sheet", value_text(t, &reads(s, &Size { tolerance: Tolerance::None, ..q.clone() }, x)))); }
            }
            None => e = e.kid(kv(t, "Size", value_text(t, &reads(s, &Size { tolerance: Tolerance::None, ..q.clone() }, x)))).kid(para(if a.asm().is_some() { "It follows from the parts and how they are joined." } else { "It follows from the shape of the part." }, small(), t.ink3)),
        }
    } else if number_like { e = e.kid(note(t, Mood::Warn, "What it was taken from is gone. Delete it, or undo the change of the part.", vec![])); }
    match &q.what {
        Measure::Distance { along, .. } => e = e.kid(label(t, "Measured")).kid(choices(t, "size-along", &[(Along::Straight, "Shortest"), (Along::Across, "Level"), (Along::Up, "Upright")], *along, move |a, w| a.paper_do(move |s, all| {
            let Some((view, mut m)) = s.get(id).map(|q| (q.view, q.what.clone())) else { return Err("This size is gone".into()) };
            if let Measure::Distance { along, .. } = &mut m { *along = w; }
            if !s.can(all, view, &m) { return Err("In this direction there is nothing to measure".into()); }
            if let Some(q) = s.get_mut(id) { (q.what, q.at, q.held) = (m, None, false); }
            s.arrange(all, app_paper::Arrange::New);
            Ok(Default::default())
        }))),
        Measure::Note { text, .. } => e = e.kid(write_in(t, "note", text, "What the workshop has to know", Put::Start, move |a, x| if x.trim().is_empty() { a.paper_delete(); } else { a.size_set(id, move |q| if let Measure::Note { text, .. } = &mut q.what { *text = x.trim().to_string(); }); })),
        Measure::Finish { ra, machined, .. } => {
            let now = *machined;
            e = e.kid(number(v, "Roughness Ra", "paper ra", "µm")).kid(para(match *ra { x if x <= 0.4 => "Ground or polished: dear.", x if x <= 0.8 => "Ground or turned very finely: for seals and bearings.", x if x <= 1.6 => "Milled or turned with care: for seats and sliding faces.", x if x <= 3.2 => "As a good mill leaves it.", _ => "Rough: nobody needs to take care." }, small(), t.ink3))
                .kid(label(t, "Made by")).kid(choices(t, "finish-by", &[(Machined::Yes, "Cutting"), (Machined::Any, "Anything"), (Machined::No, "No cutting")], now, move |a, m| a.size_set(id, move |q| if let Measure::Finish { machined, .. } = &mut q.what { *machined = m; })));
        }
        Measure::Datum { letter, .. } => e = e.kid(named(t, "Letter", write_in(t, "datum", &letter.to_string(), "", Put::End, move |a, x| if let Some(c) = x.trim().chars().next().filter(|c| c.is_ascii_alphabetic()) { a.size_set(id, move |q| if let Measure::Datum { letter, .. } = &mut q.what { *letter = c.to_ascii_uppercase(); }); }))).kid(para("Others are measured from this face. Write its letter into their tolerance.", small(), t.ink3).margin(6.0, 0.0, 0.0, 0.0)),
        Measure::Frame { form, value, round, most, to, .. } => {
            let words: String = to.iter().collect();
            e = e.kid(number(v, "Tolerance", "paper form", u)).kid(para(plain(s, *form, *value, *round), body(), t.ink2).margin(2.0, 0.0, 6.0, 0.0))
                .kid(named(t, "Reference", write_in(t, "datums", &words, if form.needs_datum() { "A" } else { "None" }, Put::End, move |a, x| { let l: Vec<char> = x.chars().filter(char::is_ascii_alphabetic).map(|c| c.to_ascii_uppercase()).take(3).collect(); a.size_set(id, move |q| if let Measure::Frame { to, .. } = &mut q.what { to.clone_from(&l); }); })));
            if form.needs_datum() && to.is_empty() { e = e.kid(note(t, Mood::Warn, "It needs a reference face: choose Tolerance above, then Reference face.", vec![])); }
            if matches!(form, Form::Position | Form::Coaxial | Form::Straight | Form::Square | Form::Parallel | Form::Angle) { e = e.kid(switch(t, "Round zone (⌀)", *round, act(move |a| a.size_set(id, |q| if let Measure::Frame { round, .. } = &mut q.what { *round = !*round; })))); }
            if matches!(form, Form::Position | Form::Coaxial | Form::Square | Form::Parallel) { e = e.kid(switch(t, "More room in a larger hole (Ⓜ)", *most, act(move |a| a.size_set(id, |q| if let Measure::Frame { most, .. } = &mut q.what { *most = !*most; })))); }
        }
        _ => {}
    }
    l.push(e);
    if number_like {
        let now = sort_of(&q.tolerance);
        let mut e = section(t, false).kid(head(t, "How exact")).kid(select(t, "size-sort", None, SORTS.iter().find(|s| s.0 == now).map_or("", |s| s.1), 32.0, move |a, k| a.sort_menu(k, id)));
        match &q.tolerance {
            Tolerance::Fit { code, limits } => {
                let say = FITS.iter().find(|f| f.0 == code).map(|f| f.1);
                e = e.kid(named(t, "Fit", row().gap(6.0).kid(write_in(t, "fit", code, "H7", Put::Start, move |a, x| a.fit_set(id, x.trim())).grow(1.0)).kid(ib_small(t, "down", false, act(move |a| a.fit_menu(key("fits"), id))).id("fits").tip("Usual fits", "", ""))).margin(6.0, 0.0, 0.0, 0.0));
                if let Some(s) = say { e = e.kid(para(s, body(), t.ink2).margin(4.0, 0.0, 0.0, 0.0)); }
                if let Some(x) = value { match fit(code, x) { Ok(f) => e = e.kid(para(format!("{} to {}", s.zone(x + f.lo), s.zone(x + f.up)), small(), t.ink3).margin(4.0, 0.0, 0.0, 0.0)), Err(w) => e = e.kid(note(t, Mood::Warn, &w, vec![])) } }
                e = e.kid(switch(t, "Write the limits too", *limits, act(move |a| a.size_set(id, |q| if let Tolerance::Fit { limits, .. } = &mut q.tolerance { *limits = !*limits; }))));
            }
            Tolerance::Both(_) => e = e.kid(number(v, "Plus and minus", "paper up", u).margin(6.0, 0.0, 0.0, 0.0)),
            Tolerance::Limits { .. } | Tolerance::Range { .. } => e = e.kid(number(v, "Up", "paper up", u).margin(6.0, 0.0, 0.0, 0.0)).kid(number(v, "Down", "paper lo", u)),
            _ => { let say = SORTS.iter().find(|s| s.0 == now).map_or("", |s| s.2); e = e.kid(para(if now == Sort::None { value.and_then(|x| s.loose(q, x)).filter(|_| !matches!(q.what, Measure::Angle { .. } | Measure::Turn { .. })).map_or_else(|| say.to_string(), |g| format!("±{}, as for all sizes on this sheet.", s.zone(g))) } else { say.to_string() }, small(), t.ink3).margin(6.0, 0.0, 0.0, 0.0)); }
        }
        if !matches!(q.what, Measure::Angle { .. } | Measure::Turn { .. }) { e = e.kid(label(t, "Decimals")).kid(choices(t, "size-places", if s.unit == Unit::Inch { &INCHES } else { &DECIMALS }, q.places, move |a, n| a.size_set(id, move |q| q.places = n))); }
        l.push(e);
        let mut e = section(t, false).kid(head(t, "Words")).kid(named(t, "Before it", write_in(t, "before", &q.before, "None", Put::End, move |a, x| a.size_set(id, move |q| q.before.clone_from(&x))))).kid(named(t, "After it", write_in(t, "after", &q.after, "None", Put::End, move |a, x| a.size_set(id, move |q| q.after.clone_from(&x)))));
        if matches!(q.what, Measure::Hole { .. } | Measure::Radius { .. } | Measure::Chamfer { .. } | Measure::Diameter { .. }) { e = e.kid(switch(t, "Count all equal ones", q.all, act(move |a| a.size_set(id, |q| q.all = !q.all)))); }
        l.push(e);
    }
    if shown.is_some_and(|m| m.tight) { l.push(section(t, false).kid(note(t, Mood::Warn, "It is hard to read where it stands.", vec![chip(t, None, "Find a better place", act(move |a| a.paper_do(move |s, all| { s.free_size(id); s.arrange(all, app_paper::Arrange::New); Ok(Default::default()) })))]).margin(8.0, 0.0, 0.0, 0.0))); }
    else if q.held { l.push(section(t, false).kid(btn(t, None, "Place it by itself", Look::Plain, act(move |a| a.paper_do(move |s, all| { s.free_size(id); s.arrange(all, app_paper::Arrange::New); Ok(Default::default()) }))).margin(8.0, 0.0, 0.0, 0.0))); }
    l
}
fn value_text(t: T, s: &str) -> El { text(s, size(20.0).weight(600).even()).ink(t.ink) }

impl App {
    fn cell_set(&mut self, c: Cell, x: &str) {
        let x = x.trim().to_string();
        if c == Cell::By { self.set.drawn_by.clone_from(&x); self.keep_settings(); }
        // the title block is the same on every sheet
        self.paper_all(move |l, _, _| {
            for s in l.iter_mut() { let t = &mut std::sync::Arc::make_mut(s).title; let f = match c { Cell::Title => &mut t.title, Cell::Number => &mut t.number, Cell::Revision => &mut t.revision, Cell::Material => &mut t.material, Cell::Mass => &mut t.mass, Cell::By => &mut t.by, Cell::Date => &mut t.date, Cell::Tolerances => &mut t.tolerances, Cell::Surfaces => &mut t.surfaces, _ => &mut t.edges }; f.clone_from(&x); }
            Ok(Default::default())
        });
    }
    fn fit_set(&mut self, id: app_paper::SizeId, x: &str) {
        let d = self.paper().and_then(|p| p.drawn.as_ref()?.page.sizes.iter().find(|m| m.size == id).map(|m| m.value)).unwrap_or(10.0);
        if let Err(e) = fit(x, d) { self.tell(&e, None); return; }
        let x = x.to_string();
        self.size_set(id, move |q| q.tolerance = Tolerance::Fit { code: x.clone(), limits: matches!(q.tolerance, Tolerance::Fit { limits: true, .. }) });
    }
    fn fit_menu(&mut self, k: u64, id: app_paper::SizeId) {
        let mut l: Vec<Entry> = FITS.iter().map(|(c, say)| entry(None, *c, act(move |a| a.fit_set(id, c))).hint(*say)).collect();
        l.insert(6, divider());
        self.open_menu(To::Key(k), Side::Below, l);
    }
    fn sort_menu(&mut self, k: u64, id: app_paper::SizeId) {
        let now = self.sheet_now().and_then(|s| s.get(id)).map(|q| sort_of(&q.tolerance));
        let l = SORTS.iter().map(|(s, name, say)| { let s = *s; entry(None, *name, act(move |a| a.size_set(id, move |q| {
            let old = q.tolerance.clone();
            let (up, lo) = match old { Tolerance::Both(t) => (t, -t), Tolerance::Limits { up, lo } | Tolerance::Range { up, lo } => (up, lo), _ => (0.1, -0.1) };
            q.tolerance = match s { Sort::None => Tolerance::None, Sort::Fit => if let Tolerance::Fit { .. } = old { old } else { Tolerance::Fit { code: "H7".into(), limits: false } }, Sort::Both => Tolerance::Both(up.abs().max(lo.abs())), Sort::Limits => Tolerance::Limits { up, lo }, Sort::Range => Tolerance::Range { up, lo }, Sort::Exact => Tolerance::Exact, Sort::Info => Tolerance::Info };
        }))).hint(*say).on(now == Some(s)) }).collect();
        self.open_menu(To::Key(k), Side::Below, l);
    }
    /// Writes into a field of the template, on every sheet.
    fn more_set(&mut self, name: &str, x: &str) {
        let (n, x) = (name.to_string(), x.trim().to_string());
        self.paper_all(move |l, _, _| { for s in l.iter_mut() { std::sync::Arc::make_mut(s).set_more(&n, &x); } Ok(Default::default()) });
    }
    fn template_menu(&mut self, k: u64) {
        let now = self.template_now().map(|t| crate::files::safe(&crate::frames::called(t)));
        let mut l = vec![entry(None, "None", act(|a| a.template_take(None))).on(now.is_none()), divider()];
        for n in self.templates() { let on = now.as_deref() == Some(&n[..]); let m = n.clone(); let e = entry(Some("sheetsize"), n.clone(), act(move |a| a.template_take(Some(&m)))).on(on); l.push(if n == self.set.template { e.hint("New drawings begin with it") } else { e }); }
        self.open_menu(To::Key(k), Side::Below, l);
    }
    fn scale_menu(&mut self, k: u64, view: Option<ViewId>) {
        let Some(s) = self.sheet_now() else { return };
        let now = view.map_or(Some(s.scale), |v| s.view(v).and_then(|v| v.scale));
        let i = SCALES.iter().position(|x| *x <= s.scale * 1.0001).unwrap_or(5);
        let mut l: Vec<Entry> = SCALES[i.saturating_sub(4)..(i + 5).min(SCALES.len())].iter().map(|x| { let x = *x; entry(None, scale_name(x), act(move |a| match view { None => a.paper_shape(None, None, Some(x), None), Some(v) => a.view_set(v, move |v| v.scale = Some(x)) })).on(now.is_some_and(|n| (n / x - 1.0).abs() < 1e-9)) }).collect();
        if let Some(v) = view { l.insert(0, entry(None, "As the sheet", act(move |a| a.view_set(v, |v| v.scale = None))).on(now.is_none())); }
        self.open_menu(To::Key(k), Side::Below, l);
    }
    pub fn view_menu(&mut self, k: u64) {
        const WAYS: [(&str, Way); 6] = [("From the front", Way::FRONT), ("From above", Way::ABOVE), ("From the right", Way::RIGHT), ("From the left", Way::LEFT), ("From below", Way::BELOW), ("From the back", Way::BACK)];
        let mut l = vec![entry(Some("cube"), "3D view", act(|a| a.paper_view(What::From(Way::iso()))))];
        if self.paper().and_then(|p| p.solids.as_ref()).is_some_and(|s| s.opens()) { l.push(entry(Some("explode"), "Pulled apart", act(|a| a.paper_apart())).hint("Every part by itself, with its number, on a new sheet")); }
        if self.paper().and_then(|p| p.solids.as_ref()).is_some_and(|s| s.unfolds()) { l.push(entry(Some("flat"), "Flat pattern", act(|a| a.paper_flat())).hint("The sheet it is cut from, with bending lines and their table")); }
        l.push(divider());
        l.extend(WAYS.map(|(n, w)| entry(Some("view"), n, act(move |a| a.paper_view(What::From(w))))));
        // beside the view that is picked, or the first one
        if let Some(s) = self.sheet_now() {
            let picked = matches!(self.paper().and_then(|p| p.sel), Some(On::View(_)));
            let of = match self.paper().and_then(|p| p.sel) { Some(On::View(v)) => s.view(v), _ => None }.or(s.views.first());
            if let Some(of) = of.filter(|v| view_name(s, v) != "3D view" && !matches!(v.what, What::Detail { .. })).map(|v| v.id) {
                l.push(divider());
                for (ic, n, x, y) in [("up", "from its upper side", 0.0, 1.0), ("down", "from its lower side", 0.0, -1.0), ("left", "from its left", -1.0, 0.0), ("right", "from its right", 1.0, 0.0)] { l.push(entry(Some(ic), format!("Beside {}, {n}", if picked { "it" } else { "the main view" }), act(move |a| a.paper_view(What::Beside { of, from: Vec2::new(x, y) })))); }
            }
        }
        self.open_menu(To::Key(k), Side::Below, l);
    }
    fn table_menu(&mut self, k: u64) {
        let (Some(s), Some(w)) = (self.sheet_now(), self.work()) else { return };
        let mut l = vec![entry(Some("hole"), "Hole table", act(|a| a.paper_holes())).hint("Every hole with its place. Sizes that say the same go")];
        if self.paper().and_then(|p| p.solids.as_ref()).is_some_and(|s| s.unfolds()) { l.push(entry(Some("flat"), "Bend table", act(|a| a.paper_bends())).hint("Every bend with its direction, angle and radius")); }
        if let Some(all) = self.paper().and_then(|p| p.solids.as_ref()) { for q in all.lists() { let n = q.name.clone(); l.push(entry(Some("table"), q.name.clone(), act(move |a| a.paper_list(n.clone()))).on(s.tables.iter().any(|t| t.what == Lists::Own(q.name.clone())))); } }
        l.push(entry(Some("list"), "Parts list", act(|a| a.paper_parts())).on(s.parts || w.sheets().iter().any(|s| s.list > 0)));
        l.push(entry(Some("tolerance"), "Table of fits", act(|a| a.paper_set(|s| s.fits = !s.fits))).hint("What H7 and the like mean in millimetres").on(s.fits));
        if !s.changes.is_empty() { l.push(entry(Some("history"), "Changes", act(|a| a.paper_changes())).hint("All revisions with their dates").on(s.tables.iter().any(|t| t.what == Lists::Changes))); }
        self.open_menu(To::Key(k), Side::Below, l);
    }
    fn tolerance_menu(&mut self, k: u64) {
        let mut l = vec![entry(Some("tolerance"), "Reference face", act(|a| a.paper_hand(Hand::Datum))).hint("A face that others are measured from"), divider()];
        l.extend([Form::Position, Form::Flat, Form::Parallel, Form::Square, Form::Coaxial, Form::Runout, Form::FullRunout, Form::Round, Form::Cylinder, Form::Straight, Form::Symmetric, Form::Angle, Form::Line, Form::Surface].map(|f| entry(None, f.name(), act(move |a| a.paper_hand(Hand::Form(f)))).value(f.sign().to_string())));
        self.open_menu(To::Key(k), Side::Below, l);
    }
}

// ---- the strip and the stage ----
pub fn strip(v: &V<'_>, r: El, tool: &dyn Fn(&'static str, String, bool, Act) -> El, rule: &dyn Fn() -> El) -> El {
    let Some(p) = v.a.paper() else { return r };
    let hand = |ic: &'static str, name: &str, k: &str, say: &str, h: Hand| tool(ic, name.into(), p.hand == Some(h), act(move |a| a.paper_hand(h))).id(("paper-tool", name)).tip(name, k, say);
    let (back, stays, turn) = if v.a.asm().is_some() { ("Back to the assembly", "The drawing stays with the assembly", "The assembly from another side, or in 3D") } else { ("Back to the part", "The drawing stays with the part", "The part from another side, or in 3D") };
    let tol = matches!(p.hand, Some(Hand::Datum | Hand::Form(_)));
    r.kid(tool("left", back.into(), false, act(|a| a.close_paper())).id("paper-back").tip(back, "Esc", stays)).kid(rule())
        .kid(tool("view", "View".into(), false, act(|a| a.view_menu(key("paper-view")))).id("paper-view").tip("View", "", turn))
        .kid(hand("secview", "Section", "X", "Click a hole or a place in a view: it is cut open there", Hand::Section)).kid(hand("detail", "Detail", "", "Click what is to be shown larger", Hand::Detail)).kid(rule())
        .kid(hand("size", "Dimension", "D", "Click a line, then where the size goes. Or click two lines for the distance between them", Hand::Size))
        .kid(tool("tolerance", "Tolerance".into(), tol, act(|a| a.tolerance_menu(key("paper-tolerance")))).id("paper-tolerance").tip("Tolerance", "", "Position, flatness and the like. How exact a size is stands in its own panel: click the size"))
        .kid(hand("finish", "Surface", "", "How rough a face may be: click a line of it", Hand::Finish)).kid(hand("note", "Note", "T", "Words with a line to the part, or free on the paper", Hand::Note)).kid(rule())
        .kid(tool("table", "Tables".into(), false, act(|a| a.table_menu(key("paper-tables")))).id("paper-tables").tip("Tables", "", "Hole table, parts list and others. They follow the part"))
        .kid(tool("history", "Revision".into(), p.sel == Some(On::Change), act(|a| a.paper_select(Some(On::Change)))).id("paper-revision").tip("Revision", "", "Writes down what has changed: a letter, a row in the list, and a triangle at each size that is different"))
        .kid(tool("sheetsize", "Template".into(), p.sel == Some(On::Template), act(|a| a.paper_select(Some(On::Template)))).id("paper-template").tip("Template", "", "Your company on every drawing: its name, logo, fields and frame")).kid(rule())
        .kid(tool("autosize", "Auto dimension".into(), false, act(|a| if a.paper().is_some_and(|p| p.lacks.as_ref().is_some_and(|l| l.is_empty())) { a.tell("Everything has its size already", None); } else { a.paper_cure(None); })).id("paper-auto").tip("Auto dimension", "", "Adds every missing size a workshop would have to ask for"))
        .kid(tool("export", "PDF".into(), false, act(|a| a.paper_save("pdf"))).id("strip-pdf").tip("PDF", "", "All sheets, to print or to send"))
}

/// Everything on the paper. `on` and `hot` are drawn in blue.
pub fn paint(b: &mut app_ui::scene::Brush<'_>, r: Rect, k: f32, l: &[Ink], strong: &dyn Fn(&Tag) -> Option<Color>) {
    let seen = b.seen();
    let at = |p: Pt| pt(r.x + p.x * k, r.y + p.y * k);
    for i in l {
        let q = rect(r.x + i.on.x * k - 4.0, r.y + i.on.y * k - 4.0, i.on.w * k + 8.0, i.on.h * k + 8.0);
        if q.x > seen.right() || q.y > seen.bottom() || q.right() < seen.x || q.bottom() < seen.y { continue; }
        let [x, y, z] = i.color.map(|c| f32::from(c) / 255.0);
        let own = Color([x, y, z, 1.0]);
        // on white paper lines are not quite black; shading keeps its colour
        let c = if i.layer == Layer::Shade { own } else { strong(&i.of).unwrap_or(Color([0.06, 0.07, 0.08, 1.0])) };
        // the seams between triangles of one colour do not show
        for t in &i.tris { let [p, q, s] = t.map(at); b.triangle(p, q, s, c); if i.layer == Layer::Shade || i.of == Tag::Frame { b.line(p, q, 0.7, c); b.line(q, s, 0.7, c); b.line(s, p, 0.7, c); } }
        if i.lines.is_empty() { continue; }
        // thin lines fade instead of vanishing when the whole sheet is small
        let w = i.pen * k;
        let c = if w < 0.8 { c.fade((w / 0.8).max(0.45)) } else { c };
        for p in &i.lines { let p: Vec<Pt> = p.iter().map(|p| at(*p)).collect(); b.lines(&p, w.max(0.8), c); }
    }
}

pub fn stage(v: &mut V<'_>) -> (El, Vec<El>) {
    let (a, t) = (v.a, v.t);
    let Some(p) = a.paper() else { return (stack(), vec![]) };
    let eye = a.paper_eye();
    let mut e = stack().round(R3).clip().kid(row().cover().fill(t.well));
    if let Some(d) = p.drawn.clone() {
        let o = a.paper_seen(Vec2::new(0.0, 0.0));
        let r = rect(o.x, o.y, d.page.w as f32 * eye.k, d.page.h as f32 * eye.k);
        let (sel, hot, first) = (p.sel, p.hot, p.first.map(|f| f.2));
        let hand = p.hand.is_some();
        let field = if let Some(On::Cell(i)) = hot.and_then(App::paper_pick) { a.sheet_now().filter(|s| writes(s, i)).map(|s| d.page.bounds_of(|t| *t == Tag::Title(i)).unwrap_or_else(|| s.field_box(i as usize))) } else { None };
        let blue = rgb(0x2b3bdb);
        e = e.kid(draw(move |b, _| {
            b.shadow(r, 0.0, pt(0.0, 3.0), 14.0, rgba(0, 0, 0, if t.dark { 0.5 } else { 0.18 }));
            b.fill(r, 0.0, rgb(0xffffff));
            let mark = |id: ViewId, c: Color, b: &mut app_ui::scene::Brush<'_>| if let Some(q) = d.page.views.iter().find(|q| q.view == id) { let q = q.on.grown(3.0); b.ring(rect(r.x + q.min.x as f32 * eye.k, r.y + q.min.y as f32 * eye.k, q.w() as f32 * eye.k, q.h() as f32 * eye.k), 4.0, 1.0, c); };
            if let Some(On::View(id)) = sel { mark(id, blue, b); }
            if !hand && let Some(On::View(id)) = hot.and_then(App::paper_pick) && sel != Some(On::View(id)) { mark(id, blue.fade(0.4), b); }
            if let Some(q) = field { b.fill(rect(r.x + q.min.x as f32 * eye.k - 2.0, r.y + q.min.y as f32 * eye.k - 2.0, q.w() as f32 * eye.k + 4.0, q.h() as f32 * eye.k + 4.0), 2.0, blue.fade(0.08)); }
            paint(b, r, eye.k, &d.inks, &|of: &Tag| {
                let hit = |q: Option<Tag>| q.is_some_and(|q| q == *of && if hand { matches!(q, Tag::Line { .. }) } else { matches!(q, Tag::Size(_) | Tag::Table(_)) });
                if first == Some(*of) || matches!((of, sel), (Tag::Table(s), Some(On::Table(q))) if *s == q) || matches!((of, sel), (Tag::Size(s), Some(On::Size(q))) if *s == q) || matches!((of, sel), (Tag::From(s), Some(On::View(q))) if *s == q) || hit(hot) { Some(blue) } else { None }
            });
        }).cover().through());
    } else { e = e.kid(row().cover().justify(Put::Center).align(Put::Center).kid(text(if a.stuck() { "The part has no finished shape yet" } else { "Making the drawing" }, body()).ink(t.ink2)).through()); }
    let cursor = if p.hand.is_some() { Cursor::Cross } else { match p.hot.and_then(App::paper_pick) { Some(On::Size(_) | On::View(_) | On::Table(_)) => Cursor::Move, Some(On::Cell(i)) if v.a.sheet_now().is_some_and(|s| writes(s, i)) => Cursor::Text, _ => Cursor::Arrow } };
    e = e.kid(row().cover().id("stage").cursor(cursor).raw(|r, _| Some(act(move |a| a.on_stage(r)))));
    e = e.kid(col().abs(None, Some(12.0), Some(12.0), None).pad(3.0, 3.0).round(9.0).fill(t.float.fade(0.9)).ring(0.5, t.line).solid().kid(ib_of(t, "fit", 32.0, 19.0, false, act(|a| a.paper_fit())).h(31.0).id("paper-fit").tip("Whole sheet", "F6", "")));
    e = e.kid(row().cover().round(R3).rim(0.5, t.line).through());
    (e, vec![])
}
pub fn hint(a: &App) -> String {
    let Some(p) = a.paper() else { return String::new() };
    match (p.hand, &p.first) {
        (Some(Hand::Size), None) => "**Click** a line, an arc or a hole. **Esc** leaves it".into(),
        (Some(Hand::Size), Some(_)) => "**Click** beside it to put the size there, or **click** a second line for the distance".into(),
        (Some(Hand::Section), _) => "**Click** a hole or a place in a view to cut it open there. **Esc** leaves it".into(),
        (Some(Hand::Detail), _) => "**Click** what is to be shown larger. **Esc** leaves it".into(),
        (Some(Hand::Finish | Hand::Datum | Hand::Form(_)), _) => "**Click** a line of the face it is about. **Esc** leaves it".into(),
        (Some(Hand::Zero(_)), _) => "**Click** a hole or a straight edge: the places in the table are counted from there. **Esc** leaves it".into(),
        (Some(Hand::Note), _) => "**Click** a line of the part, or a free place. **Esc** leaves it".into(),
        _ if matches!(p.sel, Some(On::Size(_))) => "**Drag** it where you like, **Del** deletes it, **double-click** changes the part".into(),
        _ if matches!(p.sel, Some(On::Table(_))) => "**Drag** it where you like, **Del** deletes it".into(),
        _ => "**Click** a size to change it, **drag** a view or a size to move it, **wheel** zooms at the pointer".into(),
    }
}
/// What the sheet is, for the line at the foot.
pub fn foot(a: &App) -> Option<String> { let s = a.sheet_now()?; Some(format!("{}, {}", s.paper.name(), scale_name(s.scale))) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_fit_in_the_list_can_be_worked_out() { for (c, say) in FITS { for d in [2.0, 8.0, 25.0, 100.0, 300.0] { assert!(fit(c, d).is_ok(), "{c} at {d}: {:?}", fit(c, d)); } assert!(!say.is_empty()); } }
    #[test]
    fn tolerances_are_told_in_plain_words() {
        for f in Form::ALL { assert!(plain(&Sheet::new(Paper::A4, true), f, 0.1, true).ends_with('.')); }
        assert_eq!(plain(&Sheet::new(Paper::A4, true), Form::Position, 0.2, true), "Its middle may be 0.1 mm off its exact place.");
        assert_eq!(meaning(General::Medium, Unit::Mm), "ISO 2768: ±0.2 mm for 6 to 30 mm, ±0.5 mm for 120 to 400 mm.");
    }
}
