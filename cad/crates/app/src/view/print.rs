//! The page for the 3D printer: the settings on the left, what they lead to on the right, the plate between them.
use ecad_say::{Said, say};
use super::V;
use super::marks::Plate;
use super::right::{frame, title};
use crate::app::App;
use crate::gcode::HIGH;
use crate::going::line_of;
use crate::kit::*;
use crate::num::{How, N};
use crate::plate::{Group, inks, kind_name};
use crate::print::{Done, done_at, half};
use crate::theme::*;
use app_doc::print::{Here, Inside};
use app_print::{Check, FILAMENTS, Grade, PRINTERS, Side, hours};
use app_ui::el::{Cursor, Field, Put, Raw, Side as At, To, col, draw, icon, row, stack, text};
use app_ui::geom::{Color, Pt, pt, rect};
use kern_math::Vec3;

fn own(k: &'static str) -> N { N::Own(k) }
fn little(t: T, s: impl ecad_say::Say) -> El { para(s, size(14.0), t.ink3) }
fn field(v: &V<'_>, name: impl ecad_say::Say, k: &'static str, unit: &str) -> El { line_with(v.t, name, row().gap(5.0).kid(v.a.num(own(k), "panel", How::Plain)).maybe((!unit.is_empty()).then(|| text(unit, body()).ink(v.t.ink3)))) }
fn line_with(t: T, name: impl ecad_say::Say, e: El) -> El { row().min_h(34.0).gap(10.0).justify(Put::Between).kid(line(name, body(), t.ink2)).kid(e) }
pub fn rgb(c: [f32; 3]) -> Color { Color([c[0], c[1], c[2], 1.0]) }

/// What the large button does, and more about it.
fn main_of(a: &App) -> (Said, Said) {
    if a.takes_gcode() { (say!("Send to the printer"), say!("Straight over your own network, to PrusaLink, Klipper or OctoPrint")) }
    else if crate::send::studio().is_some() { (say!("Open in Bambu Studio"), say!("Bambu printers take their jobs only from their own program. The part lies there as it lies here. Slice it there once more")) }
    else { (say!("Save for Bambu Studio"), say!("A 3MF with the part lying as it lies here. Bambu printers take their jobs only from their own program, so slice it there once more")) }
}

// ---- above ----

pub fn strip(v: &V<'_>, r: El, tool: &dyn Fn(&'static str, Said, bool, Act) -> El, rule: &dyn Fn() -> El) -> El {
    let a = v.a;
    let (Some(p), Some(d)) = (a.prints(), a.print_doc()) else { return r };
    let (none, support, brim, holes) = (p.layers() == 0, d.support, d.brim, d.holes);
    let (main, say) = main_of(a);
    // where the window is small, what the panels beside it have too stays away
    let (narrow, tiny) = (a.size.x < 1180.0, a.size.x < 1060.0);
    r.kid(tool("left", if narrow { say!("Back") } else { say!("Back to the part") }.into(), false, act(|a| a.close_print())).id("print-back").tip(say!("Back to the part"), "Esc", "")).kid(rule())
        .kid(off(tool("layup", say!("Orientation"), p.compare.is_some(), act(|a| { let on = a.prints().is_some_and(|p| p.compare.is_none()); a.print_compare(on); })).id("print-sides").tip(say!("Orientation"), "O", say!("All sides that make sense, next to each other on the plate")), p.form.is_none() || p.test.is_some()))
        .kid(off(tool("turn", say!("Turn"), p.ring, act(|a| a.print_ring())).id("print-turn").tip(say!("Turn"), "R", say!("Turns the part on the plate")), p.form.is_none() || p.test.is_some())).kid(rule())
        .kid(off(tool(if p.play.is_some() { "pause" } else { "play" }, if p.play.is_some() { say!("Stop") } else { say!("Build up") }.into(), p.play.is_some(), act(|a| a.print_play())).id("print-play").tip(say!("Build up"), "Space", say!("Watch how it grows, strand after strand")), none))
        .kid(off(tool("layers", say!("Layers"), !p.plain && p.compare.is_none(), act(|a| a.print_plain())).id("print-layers").tip(say!("Layers"), "L", say!("The strands as the nozzle lays them, or the plain part")), none)).kid(rule())
        .kid(tool("support", say!("Support"), support, act(move |a| a.print_put(|p| p.support = !support))).id("print-support").tip(say!("Support"), "", say!("Trees or pillars under what would hang in the air. They break off afterwards")))
        .kid(tool("brim", say!("Brim"), brim > 0.0, act(move |a| a.print_put(|p| p.brim = if brim > 0.0 { 0.0 } else { 5.0 }))).id("print-brim").tip(say!("Brim"), "", say!("A thin edge around the first layer, so that the part stays on the plate")))
        .kids((!tiny).then(|| tool("hole", say!("Fit holes"), holes, act(move |a| a.print_put(|p| p.holes = !holes))).id("print-holes").tip(say!("Fit holes"), "", say!("Printed holes come out too tight. This makes them wider by what this printer needs")))).kid(rule())
        .kid(tool("test", if narrow { say!("Tests") } else { say!("Test prints") }.into(), p.test.is_some(), act(|a| { let t = if a.prints().is_some_and(|p| p.test.is_some()) { None } else { a.print_tests().first().copied() }; a.print_test(t); })).id("print-tests").tip(say!("Test prints"), "", say!("Small prints that find out how your filament prints best"))).kid(rule())
        .kid(off(tool("script", say!("G-code"), p.code.is_some(), act(|a| a.print_code())).id("print-code").tip(say!("G-code"), "G", say!("The steps for the printer as text")), none))
        .kids((!tiny).then(|| off(tool("send", say!("Send"), p.send.is_some(), act(|a| a.print_main())).id("print-send").tip(main, "", say), none)))
        .kid(rule()).kid(tool("info", say!("How to"), false, act(|a| a.open_guide("parts/printing.md"))).tip(say!("How to"), "F1", say!("3D printing, step by step")))
}
pub fn hint(a: &App) -> Said {
    let Some(p) = a.prints() else { return Said::default() };
    if let Some((h, _)) = p.placing { return say!("**Click the part** where {}, **Esc** leaves it", match h { Here::Fill => say!("its filling is different"), Here::Support => say!("it needs support"), Here::Free => say!("it needs no support"), Here::Seam => say!("the loops begin") }); }
    if p.test.is_some() { return say!("**Drag** to turn the view, **Esc** goes back to your part"); }
    if p.empty { return say!("**Esc** goes back to the part"); }
    if p.compare.is_some() { return say!("**Click** one to choose it, **Enter** lays the part down like that, **Esc** goes back"); }
    if p.ring { return say!("**Drag the ring** to turn it on the plate, **Esc** when it is right"); }
    if p.play.is_some() { return say!("**Space** stops, **drag** to turn the view"); }
    if p.plain { return say!("**L** shows the layers again, **drag** to turn the view, **Esc** goes back to the part"); }
    say!("**Drag the scale** at the right to travel through the layers, **Space** builds it up, **click** a strand for its numbers")
}
pub fn foot(a: &App) -> Option<Said> { let p = a.prints()?; let d = p.done.as_ref().filter(|_| p.exact())?; let n = d.print.layers.len(); (n > 0).then(|| say!("{n} layer, sliced in {} s|{n} layers, sliced in {} s", fmt(d.ms / 1000.0, if d.ms < 950.0 { 2 } else { 1 }))) }

// ---- left: how it is printed ----
fn swatch_row(t: T, name: impl ecad_say::Say, e: El) -> El { col().kid(label(t, name)).kid(e) }
pub fn left(v: &mut V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let (Some(p), Some(d)) = (a.prints(), a.print_doc()) else { return row() };
    if p.code.is_some() { return code(v); }
    if p.test.is_some() { return super::spools::tests(v); }
    let (m, f) = (a.printer(), a.filament());
    let mut e = col().id("left").scroll().pads(0.0, 0.0, 16.0, 0.0);
    e = e.maybe(super::spools::bodies(v));
    let mut s = section(t, false);
    s = s.kid(swatch_row(t, say!("Printer"), select(t, "printer", None, Said::same(m.name), 32.0, |a, k| a.printer_menu(k)))).kid(swatch_row(t, say!("Filament"), select(t, "filament", Some(rgb(f.ink)), Said::known(f.name), 32.0, |a, k| a.filament_menu(k)))).kid(little(t, Said::known(f.say)).margin(5.0, 0.0, 0.0, 0.0)).kid(super::spools::found(v));
    e = e.kid(s);
    let layer = d.layer;
    let near = |x: f64| (layer - x).abs() < 1e-6;
    let q = [(say!("Draft"), 0.28), (say!("Normal"), 0.2), (say!("Fine"), 0.12)].map(|(n, h)| (None, n, near(h), act(move |a: &mut App| a.print_put(|p| p.layer = h)))).to_vec();
    e = e.kid(section(t, false).kid(head(t, say!("Quality"))).kid(seg_words(t, "quality", q)).kid(field(v, say!("Layer height"), "print layer", "mm").margin(6.0, 0.0, 0.0, 0.0)).kid(field(v, say!("Line width"), "print width", "mm")).kid(super::spools::bands(v)));
    let (inside, some) = (d.inside, d.infill > 0.0);
    let h = d.layer;
    let wall = f64::from(d.walls) * (d.width - h * 0.215) + h * 0.215;
    let kinds = [(Inside::Gyroid, "gyroid", say!("Gyroid")), (Inside::Lines, "ilines", say!("Lines")), (Inside::Triangles, "itri", say!("Triangles"))].map(|(k, ic, n)| (Some(ic), n, k == inside, act(move |a: &mut App| a.print_put(|p| p.inside = k)))).to_vec();
    let mut kinds = seg_words(t, "inside", kinds);
    for k in &mut kinds.kids { k.on.tip = None; }
    e = e.kid(section(t, false).kid(head(t, say!("Strength"))).kid(line_with(t, say!("Walls"), row().gap(8.0).kid(text(say!("{} mm", fmt(wall, 1)), small().even()).ink(t.ink3)).kid(a.num(own("print walls"), "panel", How::Plain))).tip(say!("Walls"), "", say!("How many strands lie next to each other around the outside. More walls help more than more filling")))
        .kid(field(v, say!("Infill"), "print infill", "")).maybe(some.then(|| kinds.margin(4.0, 0.0, 6.0, 0.0)))
        .kid(field(v, say!("Top layers"), "print top", "")).kid(field(v, say!("Bottom layers"), "print bottom", "")));
    let support = d.support;
    let mut s = section(t, false).kid(head(t, say!("Hold", as "on the printer"))).kid(switch(t, say!("Support"), support, act(move |a| a.print_put(|p| p.support = !support))).tip(say!("Support"), "", say!("Holds from below what would hang in the air. It breaks off afterwards")));
    if support { s = s.kid(super::spools::hold(v)).kid(field(v, say!("Overhang angle"), "print angle", "").tip(say!("Overhang angle"), "", say!("What leans out further than this from upright gets support"))); }
    e = e.kid(s.kid(line_with(t, say!("Brim"), row().gap(5.0).kid(a.num_as(own("print brim"), "panel", How::Plain, Some(&|x| if x <= 0.0 { "none".into() } else { say!("{} mm", fmt(x, 1)) }), t.ink))).tip(say!("Brim"), "", say!("A thin edge around the first layer, so that the part stays on the plate"))));
    e = e.kid(super::spools::skin(v)).kid(super::spools::places(v)).kid(super::spools::colors(v));
    let holes = d.holes;
    let mut s = section(t, false).kid(head(t, say!("Fit", as "printed holes"))).kid(switch(t, say!("Correct holes"), holes, act(move |a| a.print_put(|p| p.holes = !holes)))).kid(little(t, say!("Plastic pulls inwards as it cools, so every hole is made this much wider before slicing.")));
    if holes { s = s.kid(field(v, say!("Wider by"), "print grow", "mm")); }
    if *d != d.start() { s = s.kid(row().margin(12.0, 0.0, 0.0, 0.0).kid(link(t, say!("Settings as at the start"), act(|a| a.print_reset())))); }
    e.kid(s)
}

/// A large number in groups of three.
fn spaced(n: usize) -> String { let s = n.to_string(); s.char_indices().flat_map(|(i, c)| ((s.len() - i) % 3 == 0 && i > 0).then_some('\u{2009}').into_iter().chain([c])).collect() }
/// The text for the printer, line by line.
fn code(v: &V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let (Some(p), Some(c)) = (a.prints(), a.prints().and_then(|p| p.code.as_ref())) else { return row() };
    let top = row().min_h(44.0).pads(6.0, 10.0, 2.0, 16.0).gap(4.0).kid(line(say!("G-code"), size(16.0).weight(600), t.ink).grow(1.0)).kid(ib_small(t, "close", false, act(|a| a.print_code())).id("code-close").tip(say!("Back to the settings"), "G", ""));
    let Some(x) = c.text.as_ref() else { return col().id("left").kid(top).kid(section(t, true).kid(little(t, if p.done.is_some() { say!("Writing it") } else { say!("Slicing first") })).kid(line_of(a, t, None, true).margin(8.0, 0.0, 0.0, 0.0))) };
    let n = x.len();
    let rows = a.code_rows();
    let (from, shift) = (c.top.floor() as usize, (c.top.fract() * f64::from(HIGH)) as f32);
    let here = if p.all { None } else { x.layers.get(p.at).map(|l| *l as usize..x.layers.get(p.at + 1).map_or(n, |l| *l as usize)) };
    let mut list = stack();
    for (k, i) in (from..(from + rows as usize + 2).min(n)).enumerate() {
        let s = x.line(i);
        let ink = if s.starts_with(';') { t.green } else if s.starts_with("G1") { t.ink } else if s.starts_with("G0") { t.ink3 } else { t.blue_ink };
        let on = c.at == Some(i);
        let mut e = row().abs(Some(0.0), Some(k as f32 * HIGH - shift), Some(0.0), None).h(HIGH).gap(10.0).pads(0.0, 14.0, 0.0, 0.0).cursor(Cursor::Hand).click(act(move |a| a.code_go(i))).no_focus()
            .kid(text((i + 1).to_string(), size(12.0).even()).ink(t.ink3).w(58.0).put(Put::End).shrink(0.0)).kid(text(s.to_string(), size(13.0).even()).ink(ink).shrink(1.0));
        if on { e = e.fill(t.blue_soft); } else { if here.as_ref().is_some_and(|r| r.contains(&i)) { e = e.fill(t.hover); } e = e.hover(t.press); }
        list = list.kid(e);
    }
    let (share, at) = ((rows / n as f64).min(1.0) as f32, (c.top / (n as f64 - rows).max(1.0)) as f32);
    let bar = draw(move |b, m| { if share < 1.0 { let h = (m.r.h * share).max(28.0); b.fill(rect(m.r.x + 3.0, m.r.y + (m.r.h - h) * at, 5.0, h), 2.5, t.ink3.fade(if m.hover { 0.8 } else { 0.4 })); } }).abs(None, Some(0.0), Some(0.0), Some(0.0)).w(11.0).id("code-bar")
        .raw(move |r, m| match r { Raw::Down(d) | Raw::Drag(d) => { let to = f64::from(((d.at.y - m.y) / m.h.max(1.0)).clamp(0.0, 1.0)); Some(act(move |a| { let (n, rows, now) = (a.prints().and_then(|p| p.code.as_ref()?.text.as_ref().map(|t| t.len())).unwrap_or(0) as f64, a.code_rows(), a.prints().and_then(|p| p.code.as_ref()).map_or(0.0, |c| c.top)); a.code_scroll((n - rows).max(0.0) * to - now); })) } _ => None }).steps(|n| Some(act(move |a| a.code_scroll(-n)))).named(say!("Lines of the program"));
    let wheel = row().cover().id("code-lines").raw(|r, _| if let Raw::Wheel(_, by, _) = r { Some(act(move |a| a.code_scroll(f64::from(by / HIGH)))) } else { None });
    let foot = col().pads(10.0, 16.0, 12.0, 16.0).gap(8.0).line_top(t.line2).kid(text(if n == 1 { say!("{} line", spaced(n)) } else { say!("{} lines", spaced(n)) }, small().even()).ink(t.ink3)).kid(btn(t, None, say!("Save the file"), Look::Plain, act(|a| a.print_save(true))).id("code-save"));
    col().id("left").kid(top).kid(list.kid(wheel.through()).kid(bar).grow(1.0).clip()).kid(foot)
}

impl App {
    pub fn printer_menu(&mut self, k: u64) {
        let now = self.printer().id;
        let l = PRINTERS.iter().map(|p| { let id = p.id; entry(None, Said::same(p.name), act(move |a| a.print_on(id))).hint(say!("{} × {} × {} mm", fmt(p.plate[0], 0), fmt(p.plate[1], 0), fmt(p.plate[2], 0))).on(id == now) }).collect();
        self.open_menu(To::Key(k), At::Below, l);
    }
    pub fn filament_menu(&mut self, k: u64) {
        let now = self.filament().id;
        let l = FILAMENTS.iter().map(|f| { let id = f.id; entry(None, Said::known(f.name), act(move |a| a.print_of(id))).swatch(rgb(f.ink)).hint(Said::known(f.say)).on(id == now) }).collect();
        self.open_menu(To::Key(k), At::Below, l);
    }
}

// ---- right: what comes out ----
/// A side of the part, with what it costs.
fn side(v: &V<'_>, s: &Side, best: bool, down: bool, on: bool, does: Act) -> El {
    let t = v.t;
    let e = col().id(("side", s.name)).margin(0.0, -8.0, 0.0, -8.0).pad(8.0, 6.0).round(R2).cursor(Cursor::Hand).click(does)
        .kid(row().gap(7.0).kid(line(Said::known(s.name), mid(), if on { t.blue_ink } else { t.ink })).maybe(best.then(|| text(say!("Best"), size(12.5).weight(600)).ink(t.green))).maybe((down && !best).then(|| text(say!("Now"), size(12.5).weight(600)).ink(t.ink3))).kid(gap()).kid(text(hours(s.time), body().even()).ink(t.ink)))
        .kid(row().gap(8.0).align(Put::Start).kid(para(if s.fits { say!("Weakest {}", ecad_say::Word(s.weak)) } else { say!("Does not fit this plate") }, small(), if s.fits { t.ink3 } else { t.red }).grow(1.0)).kid(text(if s.support >= 0.05 { say!("{} support", grams(s.support)) } else { say!("no support") }, small().even()).ink(t.ink3)));
    if on { e.fill(t.blue_soft) } else { e.hover(t.hover).press(t.press) }
}
fn trying(v: &V<'_>) -> Option<El> { let s = v.a.print_sides()?; (!s.ready()).then(|| col().gap(6.0).margin(6.0, 0.0, 2.0, 0.0).kid(text(say!("Trying side {} of {}", (s.all.len() + 1).min(s.turns.len()), s.turns.len()), small().even()).ink(v.t.ink3)).kid(line_of(v.a, v.t, Some(s.all.len() as f32 / s.turns.len().max(1) as f32), true))) }
fn best_of(t: T, all: &[Side]) -> Option<El> { let b = all.first()?; Some(little(t, if all.len() > 1 { say!("Best: {}.", Said::known(b.name).inside()).then(app_print::why(all), " ") } else { say!("Only {} makes sense.", Said::known(b.name).inside()) }).margin(6.0, 0.0, 0.0, 0.0)) }

fn sides_card(v: &V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let Some(sel) = a.prints().and_then(|p| p.compare.as_ref()).map(|c| c.sel) else { return row() };
    let (all, few, now) = (a.print_ranked(), a.print_few(), a.print_turn());
    let mut s = section(t, true);
    for q in &few { let turn = q.turn; s = s.kid(side(v, q, all.first().is_some_and(|b| b.is(&q.turn)) && all.len() > 1, now.is_some_and(|n| q.is(&n)), q.is(&sel), act(move |a| a.print_choose(turn)))); }
    let mut l = vec![title(t, Some("layup"), say!("Which side down?"), Some(para(say!("Support is drawn in green"), body(), t.ink2))), s.maybe(trying(v)).maybe(best_of(t, &all).filter(|_| a.print_sides().is_some_and(|s| s.ready())))];
    let same = now.is_some_and(|n| few.iter().any(|q| q.is(&n) && q.is(&sel)));
    if let Some(q) = few.iter().find(|q| q.is(&sel)) {
        let f = a.filament();
        let across = |x: f64| if x > 0.97 { say!("full strength") } else { say!("{} %", fmt(x * 100.0, 0)) };
        l.push(section(t, false).kid(head(t, Said::known(q.name))).kid(kv(t, say!("Height"), value(t, say!("{} mm", fmt(q.high, 1))))).kid(kv(t, say!("Touches the plate"), value(t, format!("{} cm²", fmt(q.touch / 100.0, 1))))).kid(kv(t, say!("Along the part"), value(t, across(q.strong))))
            .kid(little(t, say!("Between two layers {} holds about {} % of what a strand holds. Here that is {}.", ecad_say::Word(f.name), fmt(f.z * 100.0, 0), ecad_say::Word(q.weak))).margin(6.0, 0.0, 0.0, 0.0)));
    }
    let foot = col().gap(8.0).kid(btn_key(t, if same { say!("Keep it like this") } else { say!("Lay it down like this") }, "Enter", act(|a| a.print_agree())).id("side-take")).kid(btn(t, None, say!("Back"), Look::Plain, act(|a| a.print_compare(false))));
    frame(t, "sides", l, Some(foot))
}

fn strand_card(v: &V<'_>, d: &Done, (i, n): (usize, usize)) -> Option<El> {
    let (a, t) = (v.a, v.t);
    let l = d.print.layers.get(i)?;
    let r = &l.steps.get(n)?.run;
    let f = a.filament();
    let speed = r.v / l.slow;
    let melts = r.vol / (r.time * l.slow).max(1e-9);
    // on a short way or around curves the nozzle hardly gets as fast as it may
    let real = r.len / (r.time * l.slow).max(1e-9);
    let curves = real < 0.8 * speed;
    let k = |name: Said, s: Said| kv(t, name, value(t, s));
    let sec = |s: f64| if s >= 60.0 { hours(s) } else { Said::measure(format!("{} s", fmt(s, if s < 10.0 { 1 } else { 0 }))) };
    let c = inks(t.dark).of(Group::of(r.kind, i == 0));
    let mut s = section(t, true).kid(row().gap(8.0).margin(0.0, 0.0, 4.0, 0.0).kid(row().size(12.0, 12.0).round(3.0).fill(c).rim(0.5, t.line)).kid(line(if r.bridge { say!("Free in the air, as a bridge") } else if i == 0 { say!("First layer") } else { Group::of(r.kind, false).name() }, body(), t.ink2)))
        .kid(k(say!("Width"), say!("{} mm", fmt(r.w, 2)))).kid(k(say!("Height"), say!("{} mm", fmt(r.h, 2)))).kid(k(say!("Length"), if r.len > 1000.0 { say!("{} m", fmt(r.len / 1000.0, 2)) } else { say!("{} mm", fmt(r.len, 1)) }))
        .kid(k(say!("Speed"), say!("{} mm/s", fmt(real, 0)))).kid(k(say!("Plastic"), say!("{} mm³/s", fmt(melts, 1)))).kid(k(say!("Takes"), sec(r.time * l.slow)));
    if curves { s = s.kid(little(t, say!("It may go {} mm/s, but its corners and curves slow it down.", fmt(speed, 0))).margin(6.0, 0.0, 0.0, 0.0)); }
    else if r.v * r.vol / r.len.max(1e-9) >= 0.985 * d.print.set.flow { s = s.kid(little(t, say!("{} does not melt faster than {} mm³/s, that sets the speed here.", ecad_say::Word(f.name), fmt(d.print.set.flow, 0))).margin(6.0, 0.0, 0.0, 0.0)); }
    let y = section(t, false).kid(head(t, say!("This layer"))).kid(k(say!("Takes"), sec(l.time))).kid(k(say!("Starts after"), if l.until - l.time < 30.0 { say!("the start") } else { hours(l.until - l.time) })).kid(k(say!("Strands"), Said::from(l.steps.len().to_string())))
        .maybe((l.slow > 1.02).then(|| little(t, say!("Slowed down, so that it can cool before the next layer.")).margin(6.0, 0.0, 0.0, 0.0)));
    Some(frame(t, "strand", vec![title(t, None, kind_name(r.kind), Some(para(say!("Layer {} of {}, {} mm up", i + 1, d.print.layers.len(), fmt(l.z, 2)), body(), t.ink2))), s, y], Some(col().kid(btn(t, None, say!("The whole print"), Look::Plain, act(|a| a.print_strand(None))).id("strand-back")))))
}

/// Where the printer is, and the two ways to hand the print over.
fn send_card(v: &V<'_>, s: &crate::send::Sending) -> El {
    let (a, t) = (v.a, v.t);
    let entry = |id: &'static str, now: &str, hint: Said, set: fn(&mut crate::send::Sending, String)| row().id(id).h(34.0).pad(10.0, 0.0).round(R2).fill(t.field).ring(0.5, t.line).hover_ring(1.0, t.blue_line)
        .kid(field_of(t, now, hint, set).grow(1.0));
    let hint = "192.168.1.40";
    let mut e = section(t, true).kid(label(t, say!("Address of the printer"))).kid(entry("send-at", &s.at, Said::same(hint), |s, w| s.at = w)).kid(little(t, say!("Its display shows it under the network settings.")).margin(5.0, 0.0, 0.0, 0.0))
        .kid(label(t, say!("Key"))).kid(entry("send-key", &s.key, say!("Only if it asks for one"), |s, w| s.key = w))
        .kid(little(t, match a.printer().speaks { app_print::Speaks::Prusa { .. } => say!("On the display: Settings, Network, PrusaLink, Password."), _ => say!("In OctoPrint: Settings, Application keys. Klipper mostly needs none.") }).margin(5.0, 0.0, 0.0, 0.0));
    if let Some((w, _)) = &s.busy { e = e.kid(little(t, say!("Sending it")).margin(12.0, 0.0, 6.0, 0.0)).kid(line_of(a, t, Some(w.share.load(std::sync::atomic::Ordering::Relaxed) as f32 / 1000.0), true)); }
    if let Some(r) = &s.said { e = e.kid(match r { Ok(w) => note(t, Mood::Good, w, vec![]), Err(f) => note(t, Mood::Bad, &f.say, vec![]) }.margin(12.0, 0.0, 0.0, 0.0)); }
    let bad = a.prints().and_then(|p| p.done.as_ref()).and_then(|d| d.checks.iter().find(|c| c.grade == Grade::Bad));
    if let Some(c) = bad { e = e.kid(note(t, Mood::Bad, &c.say, vec![]).margin(12.0, 0.0, 0.0, 0.0)); }
    let done = matches!(&s.said, Some(Ok(_)));
    let not = s.at.trim().is_empty() || s.busy.is_some() || !a.prints().is_some_and(|p| p.exact());
    let foot = if done { col().gap(8.0).kid(btn(t, None, say!("Done"), Look::Main, act(|a| a.send_close())).id("send-done")) } else {
        col().gap(8.0).kid(little(t, say!("Clear the plate before it begins."))).kid(off(btn(t, Some("play"), say!("Send and print"), Look::Main, act(|a| a.send_now(true))).id("send-print"), not || bad.is_some())).kid(off(btn(t, None, say!("Send only"), Look::Plain, act(|a| a.send_now(false))).id("send-only"), not)).kid(btn(t, None, say!("Back"), Look::Quiet, act(|a| a.send_close())))
    };
    frame(t, "send", vec![title(t, Some("send"), say!("Send to the printer"), Some(para(a.printer().name, body(), t.ink2))), e], Some(foot))
}
fn field_of(t: T, now: &str, hint: impl Into<Said>, set: fn(&mut crate::send::Sending, String)) -> El {
    app_ui::el::field(Field { text: now.into(), hint: hint.into(), ty: body(), color: t.ink, hint_color: t.ink3, mark: t.blue_soft, put: Put::Start, change: Some(std::rc::Rc::new(move |s: String| act(move |a| a.send_words(|q| set(q, s.clone()))))), enter: None, leave: None, cancel: None })
}

fn mood(g: Grade) -> Mood { match g { Grade::Bad => Mood::Bad, Grade::Warn => Mood::Warn, Grade::Good => Mood::Good } }
fn check_row(v: &V<'_>, c: &Check) -> El {
    let t = v.t;
    let now = v.a.prints().and_then(|p| p.spot.as_ref()).filter(|s| s.check == *c).map(|s| s.no);
    let mut more = vec![];
    if let Some(f) = &c.fix { let g = f.clone(); more.push(chip(t, None, &f.say(), act(move |a| a.print_fix(g.clone()))).id(("fix", c.say.clone()))); }
    if !c.at.is_empty() { let q = c.clone(); let n = c.at.len(); more.push(chip(t, None, &match now { Some(i) if n > 1 => say!("Next, {} of {n}", i + 1), _ => say!("Show") }, act(move |a| a.print_look(&q))).id(("show", c.say.clone()))); }
    if c.grade == Grade::Good { return check(t, Mood::Good, c.say.clone(), (!more.is_empty()).then(|| row().gap(6.0).wrap().kids(more))); }
    note(t, mood(c.grade), &c.say, more).margin(0.0, 0.0, 6.0, 0.0)
}

pub fn right(v: &mut V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let (Some(p), Some(w)) = (a.prints(), a.work()) else { return row() };
    if p.empty {
        return frame(t, "print", vec![title(t, Some("printer"), say!("Nothing to print yet"), None), section(t, true).kid(para(say!("The part has no solid. Its first steps need to work before it can be printed."), body(), t.ink2))], Some(col().kid(btn(t, None, say!("Open the part"), Look::Plain, act(|a| a.close_print())))));
    }
    if p.compare.is_some() { return sides_card(v); }
    if let Some(s) = &p.send { return send_card(v, s); }
    let name = w.shown.iter().filter(|s| !s.solid.body.sheet).nth(1).and_then(|_| p.form.as_ref()).map_or_else(|| Said::name(w.part.called()), |f| w.body_name(f.key.0));
    if p.test.is_some() && p.strand.is_none() {
        let gcode = a.takes_gcode();
        let not = !p.exact() || p.layers() == 0;
        let main = col().gap(8.0).kid(off(btn(t, Some(if gcode { "send" } else { "printer" }), main_of(a).0, Look::Plain, act(|a| a.print_main())).id("test-print"), not)).maybe(gcode.then(|| off(btn(t, None, say!("Save the G-code"), Look::Quiet, act(|a| a.print_save(true))).id("test-save"), not)));
        if let Some(e) = super::spools::test(v, main) { return e; }
    }
    let Some(d) = p.done.as_ref() else {
        let stuck = !a.print_busy();
        let s = section(t, true).kid(if stuck { note(t, Mood::Bad, say!("This part cannot be sliced"), vec![]) } else { little(t, if p.form.is_none() { say!("Taking the part apart") } else { say!("Laying the strands") }) }).maybe((!stuck).then(|| line_of(a, t, p.slicing().map(|s| s.0 as f32), true).margin(8.0, 0.0, 0.0, 0.0)));
        return frame(t, "print", vec![title(t, Some("printer"), if stuck { say!("3D print") } else { say!("Slicing") }, Some(para(name, body(), t.ink2))), s], None);
    };
    if let Some(e) = p.strand.and_then(|s| strand_card(v, d, s)) { return e; }
    let r = &d.print;
    let exact = p.exact();
    let some = !r.layers.is_empty();
    let head_of = if !some { say!("Nothing on the plate") } else if exact { hours(r.time) } else { say!("About {}", hours(r.time)) };
    let mut l = vec![title(t, Some("printer"), &head_of, Some(para(if some { say!("Started now, it is done {}", done_at(&a.now(), r.time)) } else { name }, body(), t.ink2)))];
    l.extend(super::variants::picker(t, w));
    if some {
        let money = a.money();
        let g = r.grams();
        l.push(section(t, true).kid(kv(t, say!("Filament"), value(t, say!("{} m, {}", fmt(r.metres(), 1), grams(g))))).kid(kv(t, say!("Cost"), value(t, money.say(g / 1000.0 * a.price()))))
            .kid(line_with(t, say!("Price per kg"), row().gap(6.0).kid(a.num(own("print price"), "panel", How::Plain)).kid(row().id("money").h(26.0).pad(6.0, 0.0).gap(2.0).round(R1).cursor(Cursor::Hand).hover(t.hover).press(t.press).click(act(|a| a.money_menu(app_ui::el::key("money")))).kid(text(money.sign(), mid()).ink(t.ink2)).kid(icon("down", 13.0).ink(t.ink3))))));
        // ---- where the time goes ----
        let q = inks(t.dark);
        let (groups, lit) = (d.groups, p.lit);
        let all: f64 = groups.iter().sum();
        let bar = draw(move |b, n| {
            let mut x = n.r.x;
            b.cut(n.r, 5.0);
            for g in Group::ALL { let w = (groups[g as usize] / all.max(1e-9)) as f32 * n.r.w; if w < 0.4 { continue; } b.fill(rect(x, n.r.y, (w - 1.0).max(0.5), n.r.h), 0.0, q.of(g).fade(if lit.is_some_and(|l| l != g) { 0.25 } else { 1.0 })); x += w; }
            b.back();
            b.panel(n.r, 5.0, Color::NONE, 0.5, t.line);
        }).h(26.0).margin(2.0, 0.0, 6.0, 0.0);
        let mut s = section(t, false).kid(head(t, say!("Where the time goes"))).kid(bar);
        for g in Group::ALL.into_iter().filter(|g| groups[*g as usize] >= 0.5) {
            let (sec, on) = (groups[g as usize], p.lock == Some(g));
            let e = row().id(("group", g as usize)).min_h(28.0).margin(0.0, -8.0, 0.0, -8.0).pad(8.0, 0.0).gap(9.0).round(R1).cursor(Cursor::Hand).enter(act(move |a| a.print_light(Some(g)))).leave(act(|a| a.print_light(None))).click(act(move |a| a.print_lock(g)))
                .kid(row().size(12.0, 12.0).round(3.0).shrink(0.0).fill(q.of(g)).rim(0.5, t.line)).kid(line(g.name(), body(), t.ink2).grow(1.0)).kid(text(if sec < 60.0 { Said::measure(format!("{} s", fmt(sec, 0))) } else { hours(sec) }, body().even()).ink(t.ink));
            s = s.kid(if on { e.fill(t.blue_soft) } else { e.hover(t.hover) });
        }
        l.push(s);
    }
    // ---- whether it will work ----
    let mut s = section(t, false).kid(head(t, say!("Will it work?")));
    for c in &d.checks { s = s.kid(check_row(v, c)); }
    l.push(s.maybe(d.tip.as_ref().map(|x| little(t, x.clone()).margin(6.0, 0.0, 0.0, 0.0))));
    // ---- the side that is down ----
    let (all, few, now) = (a.print_ranked(), a.print_few(), a.print_turn());
    let mut s = section(t, false).kid(head(t, say!("Which side down?")).maybe((few.len() > 1).then(|| link(t, say!("Compare"), act(|a| a.print_compare(true))).id("sides-compare"))));
    let ready = a.print_sides().is_some_and(|s| s.ready());
    for q in &few { let (turn, on) = (q.turn, now.is_some_and(|n| q.is(&n))); s = s.kid(side(v, q, ready && all.len() > 1 && all[0].is(&q.turn), false, on, if on { nothing() } else { act(move |a| a.print_take(turn)) })); }
    l.push(s.maybe(trying(v)).maybe(if ready { best_of(t, &all) } else { None }));
    let (main, say) = main_of(a);
    let gcode = a.takes_gcode();
    let foot = col().gap(8.0).maybe(gcode.then(|| little(t, Said::known(app_print::NEW)))).kid(off(btn(t, Some(if gcode { "send" } else { "printer" }), &main, Look::Main, act(|a| a.print_main())).id("print-main").tip(main, "", say), !some || !exact))
        .kid(off(btn(t, None, if gcode { say!("Save the G-code") } else { say!("Look at the G-code") }, Look::Plain, act(move |a| if gcode { a.print_save(true); } else { a.print_code(); })).id("print-look"), !some || !exact));
    frame(t, "print", l, Some(foot))

}

// ---- on the stage ----
/// How far slicing is, once it takes long enough to be noticed.
pub fn busy(v: &V<'_>) -> Option<El> {
    let (a, t) = (v.a, v.t);
    let (share, since) = a.prints()?.slicing()?;
    if a.clock - since < 250.0 { return None; }
    Some(col().abs(Some(16.0), Some(16.0), None, None).w(200.0).pad(12.0, 9.0).gap(7.0).round(R2).floats(t).through()
        .kid(row().justify(Put::Between).gap(10.0).kid(line(say!("Slicing"), size(14.0), t.ink)).kid(text(format!("{} %", fmt(share * 100.0, 0)), size(14.0).even()).ink(t.ink3).shrink(0.0))).kid(line_of(a, t, Some(share as f32), true)))
}

pub fn over(v: &mut V<'_>, plate: &mut Plate) {
    let (a, t) = (v.a, v.t);
    let (Some(p), Some(w)) = (a.prints(), a.work()) else { return };
    let see = |x: Vec3| w.seen_at(x);
    if let Some(c) = &p.compare {
        if w.flight.is_some() { return; }
        for (s, _, lo, hi) in &c.row {
            let m = see(Vec3::new(hi[0], (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0));
            let on = s.is(&c.sel) && c.row.len() > 1;
            let turn = s.turn;
            let words = [Said::known(s.name), if s.support >= 0.05 { say!("{}, {} support", hours(s.time), grams(s.support)) } else { say!("{}, no support", hours(s.time)) }];
            let wide = words.iter().map(|w| app_ui::tongue::shown(w).chars().count()).max().unwrap_or(0) as f32 * 7.4 + 24.0;
            let r = rect((m.x + 34.0).min(w.room.right() - wide - 14.0), m.y - 24.0, wide, 48.0);
            plate.line(vec![m + pt(6.0, 0.0), pt(r.x, m.y)], 1.25, if on { t.blue } else { t.ink3 }, false);
            let e = col().size(r.w, r.h).justify(Put::Center).pad(12.0, 0.0).round(R2).floats(t).solid().cursor(Cursor::Hand).click(act(move |a| a.print_choose(turn))).double(act(move |a| a.print_take(turn))).no_focus()
                .kid(text(words[0].clone(), mid()).ink(if on { t.blue_ink } else { t.ink })).kid(text(words[1].clone(), small().even()).ink(t.ink3));
            plate.set(r, if on { e.rim(1.5, t.blue) } else { e });
        }
        return;
    }
    if p.ring && let Some(g) = p.ring_now(a.print_doc().map_or(0.0, |d| d.turn)) {
        let pts: Vec<Pt> = (0..=96).map(|i| see(g.at(f64::from(i) * 3.75))).collect();
        plate.line(pts, 2.0, t.blue, true);
        let h = see(g.at(g.deg - 32.0));
        plate.line(vec![see(g.mid), h], 1.0, t.blue_line, false);
        let grip = draw(move |b, n| { let m = n.r.mid(); b.disc(m, 9.0, t.field, 2.0, t.blue); b.disc(m, 3.5, t.blue, 0.0, t.blue); }).through();
        plate.set(rect(h.x - 13.0, h.y - 13.0, 26.0, 26.0), grip.size(26.0, 26.0));
        let out = (h - see(g.mid)).unit() * 46.0;
        plate.put(h + out, 78.0, 34.0, row().h(34.0).pad(10.0, 0.0).round(R2).floats(t).solid().justify(Put::Center).kid(a.num_as(own("print turn"), "ring", How::Plain, Some(&|x| Said::measure(format!("{}°", fmt(half(x), 1)))), t.ink)));
    }
    if let Some(s) = &p.spot && w.flight.is_none() && let Some(q) = s.check.at.get(s.no) {
        let m = see(Vec3::new(q[0], q[1], q[2]));
        let words = if s.check.at.len() > 1 { say!("Here, {} of {}", s.no + 1, s.check.at.len()) } else { say!("Here") };
        let wide = app_ui::tongue::shown(&words).chars().count() as f32 * 7.6 + 22.0;
        let c = match s.check.grade { Grade::Bad => t.red, Grade::Warn => t.amber, Grade::Good => t.green };
        let to = m + pt(26.0, -34.0);
        plate.line(vec![m, to], 1.5, c, false);
        plate.set(rect(m.x - 5.0, m.y - 5.0, 10.0, 10.0), draw(move |b, n| b.disc(n.r.mid(), 4.0, c, 1.5, t.field)).size(10.0, 10.0).through());
        plate.set(rect(to.x, to.y - 15.0, wide, 30.0), row().size(wide, 30.0).justify(Put::Center).round(R2).floats(t).through().kid(text(words, mid().even()).ink(t.ink)));
    }
}
