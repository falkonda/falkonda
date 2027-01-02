//! Beside the plate of the printer: bodies with their colours, places where something is different, heights, and the small prints that set up a filament.
use ecad_say::{Said, Word, say};
use super::V;
use super::right::{frame, title};
use crate::going::line_of;
use crate::kit::*;
use crate::num::{How, N};
use crate::spools::{FOUND, MOST, color, row_key};
use crate::theme::*;
type E = El;
use app_doc::names::Body as Name;
use app_doc::print::{Here, Hold, Seam};
use app_print::{Trial, hours};
use app_ui::el::{Cursor, Put, col, icon, key, row, text};
use app_ui::geom::Color;

fn num(v: &V<'_>, k: &'static str) -> E { v.a.num(N::Own(k), "panel", How::Plain) }
fn unit(t: T, s: impl ecad_say::Say) -> E { text(s, body()).ink(t.ink3) }
fn little(t: T, s: impl ecad_say::Say) -> E { para(s, size(14.0), t.ink3) }
fn wide(t: T, name: Said, e: E) -> E { row().min_h(34.0).gap(10.0).justify(Put::Between).kid(line(name, body(), t.ink2)).kid(e) }
fn dot(t: T, c: Color) -> E { row().size(13.0, 13.0).round(6.5).shrink(0.0).fill(c).rim(1.0, t.edge()) }
/// A small button that stands for a colour and opens the others.
fn dye(t: T, id: (&'static str, usize), c: [u8; 3], open: impl Fn(&mut crate::app::App, u64) + 'static) -> E {
    let k = key(id);
    row().id(id).h(28.0).pad(7.0, 0.0).gap(4.0).shrink(0.0).round(R1).cursor(Cursor::Hand).hover(t.hover).press(t.press).click(act(move |a| open(a, k))).kid(row().size(16.0, 16.0).round(8.0).fill(color(c)).rim(1.0, t.edge())).kid(icon("down", 13.0).ink(t.ink3)).tip(say!("Colour"), "", say!("The filament it is printed with"))
}
fn gone(t: T, id: (&'static str, usize), does: Act) -> E { ib_of(t, "close", 24.0, 14.0, false, does).id(id).tip(say!("Take it away"), "", "") }

/// What lies on the plate.
pub fn bodies(v: &V<'_>) -> Option<E> {
    let (a, t) = (v.a, v.t);
    let d = a.print_doc()?;
    let all = a.print_bodies();
    let on = all.iter().filter(|b| b.2).count();
    let mut s = section(t, true).kid(head(t, say!("On the plate")));
    if all.len() > 1 {
        let open = a.prints().and_then(|p| p.unfolded);
        // one of them, or several that one step made: the letters of a name are switched and dyed together
        let row_of = |i: usize, l: &[(Name, Said, bool, [u8; 3])], inside: bool| {
            let (ids, is): (Vec<Name>, bool) = (l.iter().map(|b| b.0).collect(), l.iter().all(|b| b.2));
            let (with, many, step) = (ids.clone(), l.len() > 1, l[0].0.step);
            let e = row().id(("print-with", i, many)).min_h(32.0).gap(8.0).grow(1.0).shrink(1.0).cursor(Cursor::Hand).click(act(move |a| a.print_with(&with))).kid(knob(t, is)).kid(line(l[0].1.clone(), body(), if is { t.ink } else { t.ink3 }).grow(1.0));
            let more = many.then(|| link(t, say!("{} bodies", l.len()), act(move |a| if let Some(p) = a.print.as_mut() { p.unfolded = (p.unfolded != Some(step)).then_some(step); })).id(("bodies-of", i)).tip(say!("One by one"), "", say!("Shows each of them, to leave some out or give them colours of their own")));
            row().gap(4.0).pads(0.0, 0.0, 0.0, if inside { 16.0 } else { 0.0 }).kid(e).maybe(more).maybe(l.iter().any(|b| b.2).then(|| dye(t, (if many { "dye-all" } else { "dye" }, i), l.iter().find(|b| b.2).map_or([0; 3], |b| b.3), move |a, k| a.print_dye_menu(k, ids.clone()))))
        };
        let mut i = 0;
        for l in all.chunk_by(|a, b| a.0.step == b.0.step) {
            if l.len() > 2 { s = s.kid(row_of(i, l, false)); }
            if l.len() < 3 || open == Some(l[0].0.step) { for (k, b) in l.iter().enumerate() { s = s.kid(row_of(i + k, std::slice::from_ref(b), l.len() > 2)); } }
            i += l.len();
        }
        if on > 1 {
            let apart = d.apart;
            s = s.kid(seg_words(t, "apart", vec![(None, say!("As in the part"), !apart, act(|a| a.print_put(|p| p.apart = false))), (None, say!("Side by side"), apart, act(|a| a.print_put(|p| p.apart = true)))]).margin(6.0, 0.0, 4.0, 0.0));
        }
    }
    Some(s.kid(wide(t, say!("Copies"), num(v, "print copies")).tip(say!("Copies"), "", say!("All of it so many times next to each other, as near to the middle as it goes"))))
}

pub fn hold(v: &V<'_>) -> E {
    let t = v.t;
    let now = v.a.print_doc().map_or(Hold::Best, |d| d.hold);
    let trees = v.a.prints().and_then(|p| p.done.as_ref()).filter(|d| d.print.sum(app_print::Kind::Support).vol > 0.0).map(|d| d.print.trees);
    let l = [(Hold::Best, say!("Best")), (Hold::Trees, say!("Trees")), (Hold::Pillars, say!("Pillars"))].map(|(h, n)| (None, n, h == now, act(move |a: &mut crate::app::App| a.print_put(|p| p.hold = h)))).to_vec();
    let mut e = seg_words(t, "hold", l);
    for (k, s) in e.kids.iter_mut().zip([say!("The one that takes less time and plastic here"), say!("They stand on the plate, branch out and touch the part only at their tips"), say!("They go straight up and hold large flat places well")]) { k.on.tip = None; *k = std::mem::replace(k, row()).tip("", "", s); }
    col().kid(e.margin(4.0, 0.0, 4.0, 0.0)).maybe((now == Hold::Best).then_some(trees).flatten().map(|b| little(t, if b { say!("Trees are better here.") } else { say!("Pillars are better here.") })))
}

/// How high the layers are in other places.
pub fn bands(v: &V<'_>) -> E {
    let (a, t) = (v.a, v.t);
    let Some(d) = a.print_doc() else { return row() };
    let vary = d.vary;
    let mut e = col().kid(switch(t, say!("Thinner where it leans"), vary, act(move |a| a.print_put(|p| p.vary = !vary))).tip(say!("Thinner where it leans"), "", say!("Thin layers on slopes and rounds, so that no steps show, and thick ones where it is upright")));
    for i in 0..d.bands.len().min(MOST) {
        e = e.kid(row().min_h(32.0).gap(5.0).kid(num(v, row_key("band", i, "from"))).kid(unit(t, say!("to", as "between two heights"))).kid(num(v, row_key("band", i, "to"))).kid(unit(t, Said::same("mm:"))).kid(num(v, row_key("band", i, "layer"))).kid(gap()).kid(gone(t, ("band-off", i), act(move |a| a.print_put(|p| { p.bands.remove(i); })))));
    }
    e.maybe((d.bands.len() < MOST).then(|| row().margin(4.0, 0.0, 0.0, 0.0).kid(link(t, say!("Other layers at some heights"), act(|a| a.print_band())).id("band-add"))))
}

/// How the surface comes out.
pub fn skin(v: &V<'_>) -> E {
    let t = v.t;
    let (seam, iron) = v.a.print_doc().map_or((Seam::Hidden, false), |d| (d.seam, d.iron));
    let l = [(Seam::Hidden, say!("Hidden")), (Seam::Back, say!("At the back")), (Seam::Scattered, say!("Scattered"))].map(|(h, n)| (None, n, h == seam, act(move |a: &mut crate::app::App| a.print_put(|p| p.seam = h)))).to_vec();
    section(t, false).kid(head(t, say!("Surface"))).kid(col().kid(text(say!("Seam"), body()).ink(t.ink2).margin(2.0, 0.0, 6.0, 0.0)).kid(seg_words(t, "seam", l)).tip(say!("Seam"), "", say!("Every loop begins somewhere, and a small mark stays there. Hidden puts it into corners")))
        .kid(switch(t, say!("Smooth the tops"), iron, act(move |a| a.print_put(|p| p.iron = !iron))).margin(6.0, 0.0, 0.0, 0.0).tip(say!("Smooth the tops"), "", say!("The hot nozzle goes over flat tops once more. It takes longer")))
}

fn here(h: Here) -> (Said, Said) { match h { Here::Fill => (say!("Infill"), say!("Denser or looser inside of a ball, for a screw or a load")), Here::Support => (say!("Support"), say!("What hangs in this ball is held from below")), Here::Free => (say!("No support"), say!("Nothing is put below what hangs in this ball")), Here::Seam => (say!("Seam"), say!("The loops begin here")) } }
/// Places that were picked on the part.
pub fn places(v: &V<'_>) -> E {
    let (a, t) = (v.a, v.t);
    let Some(d) = a.print_doc() else { return row() };
    let on = a.prints().and_then(|p| p.placing).map(|p| p.0);
    let mut s = section(t, false).kid(head(t, say!("Only at one place")));
    for (i, q) in d.spots.iter().enumerate().take(MOST) {
        let c = match q.does { Here::Fill => crate::plate::inks(t.dark).fill, Here::Support => crate::plate::inks(t.dark).hold, Here::Free => t.red, Here::Seam => t.blue };
        s = s.kid(row().min_h(32.0).gap(6.0).kid(dot(t, c)).kid(line(here(q.does).0, body(), t.ink2).grow(1.0)).maybe((q.does == Here::Fill).then(|| num(v, row_key("spot", i, "fill")))).kid(unit(t, Said::same("R"))).kid(num(v, row_key("spot", i, "r"))).kid(gone(t, ("spot-off", i), act(move |a| a.print_put(|p| { p.spots.remove(i); })))));
    }
    if d.spots.len() >= MOST { return s; }
    let b = |h: Here| { let (n, say) = here(h); let e = chip(t, None, n.clone(), act(move |a| a.print_placing(Some(h)))).id(("place", h as usize)).tip(n, "", say); if on == Some(h) { e.fill(t.blue_soft).ink(t.blue_ink) } else { e } };
    s.kid(row().gap(6.0).wrap().margin(4.0, 0.0, 0.0, 0.0).kids([Here::Fill, Here::Support, Here::Free, Here::Seam].map(b))).kid(little(t, if on.is_some() { say!("Now click the place on the part.") } else { say!("Choose one, then click the place on the part.") }).margin(6.0, 0.0, 0.0, 0.0))
}

/// Colours that change with the height, and who changes them.
pub fn colors(v: &V<'_>) -> E {
    let (a, t) = (v.a, v.t);
    let Some(d) = a.print_doc() else { return row() };
    let mut s = section(t, false).kid(head(t, say!("Colours")));
    let all = a.print_spools();
    for (i, c) in d.changes.iter().enumerate().take(MOST) {
        let rgb = all.change.iter().filter(|q| q.0 == c.at).find_map(|q| all.rgb.get(q.1 as usize)).copied().unwrap_or([128; 3]);
        s = s.kid(row().min_h(32.0).gap(5.0).kid(text(say!("From"), body()).ink(t.ink2)).kid(num(v, row_key("change", i, "at"))).kid(unit(t, Said::same("mm"))).kid(gap()).kid(dye(t, ("redye", i), rgb, move |a, k| a.print_change_menu(k, i))).kid(gone(t, ("change-off", i), act(move |a| a.print_put(|p| { p.changes.remove(i); })))));
    }
    if d.changes.len() < MOST { s = s.kid(row().margin(4.0, 0.0, 0.0, 0.0).kid(link(t, say!("Another colour from here up"), act(|a| a.print_recolor())).id("change-add").tip(say!("Another colour from here up"), "", say!("From the layer that shows now. Drag the scale at the right edge first")))); }
    if all.rgb.len() > 1 {
        let own = d.swaps;
        s = s.kid(switch(t, say!("Printer changes it itself"), own, act(move |a| a.print_put(|p| p.swaps = !own))).margin(4.0, 0.0, 0.0, 0.0).tip(say!("Printer changes it itself"), "", say!("For printers with several filaments loaded, such as an MMU or an AMS. A small tower beside the part cleans the nozzle"))).kid(little(t, if own { say!("Load them in this order:") } else { say!("The printer stops and waits for you to change the filament.") }));
        if own { s = s.kid(row().gap(10.0).wrap().margin(4.0, 0.0, 0.0, 0.0).kids(all.rgb.iter().enumerate().map(|(i, c)| row().gap(5.0).kid(dot(t, color(*c))).kid(text(Said::measure(format!("{}", i + 1)), small().even()).ink(t.ink2))))); }
    }
    s
}

/// What small prints have found about this filament.
pub fn found(v: &V<'_>) -> E {
    let (a, t) = (v.a, v.t);
    let l: Vec<Said> = FOUND.iter().filter(|f| a.takes_gcode() || f.0 == "hole").filter_map(|(k, n, _)| Some(say!("{} {}", n.clone().inside(), crate::spools::found_say(k, a.print_found(k)?)))).collect();
    col().margin(6.0, 0.0, 0.0, 0.0).gap(4.0).maybe((!l.is_empty()).then(|| little(t, say!("Yours: {}", Said::join(l, ", "))))).kid(row().kid(link(t, say!("Set it up with a test print"), act(|a| { let t = a.print_tests()[0]; a.print_test(Some(t)); })).id("test-open")))
}

/// The list of the small prints, in the place of the settings.
pub fn tests(v: &V<'_>) -> E {
    let (a, t) = (v.a, v.t);
    let now = a.prints().and_then(|p| p.test.as_ref()).map(|q| q.tower.kind);
    let (m, f) = (a.printer(), a.filament());
    let mut s = section(t, true).kid(little(t, say!("Every filament is a little different. Print one of these in {} on the {}, look at it, and say what you see. From then on all your prints use it.", Word(f.name), m.short)).margin(0.0, 0.0, 8.0, 0.0));
    for (i, k) in a.print_tests().into_iter().enumerate() {
        let on = now == Some(k);
        let had = a.print_found_of(k);
        let e = col().id(("test", i)).margin(0.0, -8.0, 0.0, -8.0).pad(8.0, 7.0).round(R2).cursor(Cursor::Hand).click(act(move |a| a.print_test(Some(k))))
            .kid(row().gap(7.0).kid(line(k.name(), mid(), if on { t.blue_ink } else { t.ink }).grow(1.0)).maybe(had.map(|h| text(h, body().even()).ink(t.green)))).kid(para(k.say(), small(), t.ink3));
        s = s.kid(if on { e.fill(t.blue_soft) } else { e.hover(t.hover).press(t.press) });
    }
    if !a.takes_gcode() { s = s.kid(little(t, say!("Bambu Studio has tests of its own for the other values, under Calibration.")).margin(8.0, 0.0, 0.0, 0.0)); }
    let pick = section(t, false).kid(label(t, say!("Printer"))).kid(select(t, "printer", None, Said::same(m.name), 32.0, |a, k| a.printer_menu(k))).kid(label(t, say!("Filament"))).kid(select(t, "filament", Some(super::print::rgb(f.ink)), Said::known(f.name), 32.0, |a, k| a.filament_menu(k)));
    col().id("left").scroll().pads(0.0, 0.0, 16.0, 0.0).kid(row().min_h(44.0).pads(6.0, 10.0, 2.0, 16.0).gap(4.0).kid(line(say!("Test prints"), size(16.0).weight(600), t.ink).grow(1.0)).kid(ib_small(t, "close", false, act(|a| a.print_test(None))).id("test-close").tip(say!("Back to the part"), "Esc", ""))).kid(s).kid(pick)
}
/// The small print that lies there: what to do with it, and its answer.
pub fn test(v: &V<'_>, main: E) -> Option<E> {
    let (a, t) = (v.a, v.t);
    let p = a.prints()?;
    let q = p.test.as_ref()?;
    let (k, had) = (q.tower.kind, a.print_found_of(q.tower.kind));
    let head_of = p.done.as_ref().map(|d| (hours(d.print.time), say!("{} of {}", grams(d.print.grams()), Word(a.filament().name))));
    let mut l = vec![title(t, Some("printer"), k.name(), Some(para(head_of.as_ref().map_or_else(|| say!("Laying the strands"), |h| say!("{}, {}", h.0, h.1)), body(), t.ink2)))];
    if head_of.is_none() { l.push(section(t, true).kid(line_of(a, t, p.slicing().map(|s| s.0 as f32), true))); }
    l.push(section(t, true).kid(head(t, say!("1. Print it"))).kid(main));
    let floor = q.tower.floors.get((q.answer.round() as usize).saturating_sub(1));
    let learned = app_print::learn(&q.tower, q.answer).map(|l| match l { app_print::Learned::Nozzle(v) => ("nozzle", v), app_print::Learned::Pull(v) => ("pull", v), app_print::Learned::Press(v) => ("press", v), app_print::Learned::Feed(v) => ("feed", v), app_print::Learned::Hole(v) => ("hole", v) });
    let ask = match k { Trial::Flow => say!("A wall is"), Trial::Holes => say!("The 5 mm hole is"), _ => say!("Best floor, from below") };
    let mut s = section(t, false).kid(head(t, say!("2. Look at it"))).kid(para(k.ask(), body(), t.ink2)).kid(wide(t, ask, row().gap(5.0).kid(num(v, "print answer")).maybe(k.measured().then(|| unit(t, Said::same("mm"))))).margin(6.0, 0.0, 0.0, 0.0));
    s = match learned { Some((w, x)) => s.kid(kv(t, FOUND.iter().find(|f| f.0 == w).map_or(Said::default(), |f| f.1.clone()), value(t, crate::spools::found_say(w, x)))), None => s.kid(note(t, Mood::Warn, say!("This number cannot be right. Measure it once more"), vec![])) };
    if let (Some(_), false) = (floor, k.measured()) { s = s.kid(little(t, say!("Count the floors from the plate upwards, or read the number on them.")).margin(4.0, 0.0, 0.0, 0.0)); }
    s = s.kid(off(btn(t, None, say!("Use it from now on"), Look::Main, act(|a| a.print_learn())).id("test-learn"), learned.is_none()).margin(10.0, 0.0, 0.0, 0.0));
    if let Some(h) = had { s = s.kid(row().margin(10.0, 0.0, 0.0, 0.0).gap(8.0).kid(little(t, say!("Now in use: {h}")).grow(1.0)).kid(link(t, say!("Forget it"), act(move |a| a.print_forget(k))).id("test-forget"))); }
    l.push(s);
    if let Some(d) = &p.done { let bad: Vec<E> = d.checks.iter().filter(|c| c.grade == app_print::Grade::Bad).map(|c| note(t, Mood::Bad, c.say.clone(), vec![])).collect(); if !bad.is_empty() { l.push(section(t, false).kids(bad)); } }
    Some(frame(t, "test", l, Some(col().kid(btn(t, None, say!("Back to the part"), Look::Plain, act(|a| a.print_test(None))).id("test-back")))))
}
