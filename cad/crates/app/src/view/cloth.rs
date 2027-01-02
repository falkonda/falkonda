//! The page that lays curved faces flat: what is covered and its pieces on the left, colours and seams on the part or the flat pieces in the
//! middle, how far the stuff follows and what is added on the right.
use ecad_say::{Said, Say, say};
use super::V;
use super::marks::{Mark, Plate, Word};
use super::right::{frame, title};
use super::trial::ramp;
use crate::app::*;
use crate::cloth::{Done, Hand, Page, Pick, covers, numbers, points};
use crate::kit::*;
use crate::num::{How, N};
use crate::theme::*;
use app_doc::cloth::Thread;
use app_flat::{KINDS, Paper, file};
use app_ui::el::{Cursor, Put, Side, To, col, draw, row, stack, text};
use app_ui::geom::{Color, Pt, pt, rect, rgb};
use kern_math::{Vec2, Vec3};

fn little(t: T, s: impl Say) -> El { para(s, size(14.0), t.ink3) }
fn number(v: &V<'_>, name: Said, k: &'static str, u: &str) -> El { row().min_h(34.0).gap(10.0).justify(Put::Between).kid(line(name, body(), v.t.ink2)).kid(row().gap(5.0).kid(v.a.num(N::Own(k), "panel", How::Plain)).maybe((!u.is_empty()).then(|| text(u.to_string(), body()).ink(v.t.ink3)))) }
/// What is asked of a place, from -1 (shrunk as far as it goes) to 1 (stretched as far).
fn shade(v: f32) -> Color { ramp(0.5 + 0.5 * v.clamp(-1.0, 1.0)) }

// ---- above ----
pub fn strip(v: &V<'_>, r: El, tool: &dyn Fn(&'static str, Said, bool, Act) -> El, rule: &dyn Fn() -> El) -> El {
    let (Some(p), Some(w)) = (v.a.cloths(), v.a.work()) else { return r };
    let on = |h: Hand| !p.flat && p.hand == h;
    r.kid(tool("left", say!("Back to the part"), false, act(|a| a.close_cloth())).id("cloth-back").tip(say!("Back to the part"), "Esc", "")).kid(rule())
        .kid(tool("flatten", say!("Flat pieces"), p.flat, act(|a| { let f = a.cloths().is_some_and(|p| p.flat); a.cloth_flat(!f); })).id("cloth-flat").tip(say!("Flat pieces"), "Space", say!("The pieces as they are cut out, or the shape they cover"))).kid(rule())
        .kid(tool("onit", say!("Faces"), on(Hand::Faces), act(|a| a.cloth_hand(Hand::Faces))).id("cloth-faces").tip(say!("Faces"), "F", say!("Click the faces that shall be covered")))
        .kid(tool("sew", say!("Seams"), on(Hand::Seams), act(|a| a.cloth_hand(Hand::Seams))).id("cloth-seams").tip(say!("Seams"), "S", say!("Click an edge to make it a seam. Click a seam to take it away")))
        .kid(tool("line", say!("Draw a seam"), on(Hand::Draw), act(|a| a.cloth_hand(Hand::Draw))).id("cloth-draw").tip(say!("Draw a seam"), "D", say!("From one place on the shape to another"))).kid(rule())
        .kid(tool("section", say!("Section"), w.cut.open, act(|a| a.start("section"))).tip(say!("Section"), "X", say!("Cut the view open")))
        .kid(tool("info", say!("How to"), false, act(|a| a.open_guide("parts/patterns.md"))).tip(say!("How to"), "F1", say!("From a curved shape to pieces of fabric, step by step")))
}
pub fn hint(a: &App) -> Said {
    let Some(p) = a.cloths() else { return Said::default() };
    if p.flat { return if matches!(p.sel, Some(Pick::Seam(_))) { say!("**Delete** takes this seam away, **Esc** lets go of it") } else { say!("**Click** a seam to see where its other side is, **wheel** zooms, **Space** shows the shape") }; }
    match p.hand {
        Hand::Faces => say!("**Click** the faces that shall be covered, **Space** shows the flat pieces"),
        Hand::Seams => say!("**Click** an edge to make it a seam, **click** a green seam to take it away"),
        Hand::Draw => if p.from.is_some() { say!("**Click** where the seam ends, **Esc** begins again") } else { say!("**Click** where a seam begins") },
    }
}

// ---- left: what is covered, and its pieces ----
pub fn left(v: &mut V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let (Some(p), Some(w), Some(q)) = (a.cloths(), a.work(), a.cloth_asked()) else { return row() };
    let mut e = col().id("left").scroll().pads(0.0, 0.0, 16.0, 0.0);
    let mut s = section(t, true).kid(head(t, say!("What is covered")));
    if let Some((b, l)) = covers(w) {
        let whole = q.faces.is_empty();
        let several = w.shown.iter().filter(|s| s.solid.body.mesh().is_none() && !w.part.look(s.solid.id).hide).count() > 1;
        s = s.kid(para(if whole { say!("All of it, {n} face|All of it, {n} faces", n = l.len()) } else { say!("{n} face|{n} faces", n = l.len()) }, mid(), t.ink)).maybe(several.then(|| little(t, w.body_name(w.shown[b].solid.id))));
        s = s.kid(if whole { little(t, say!("Click a face to cover only that one, then others to add them.")).margin(4.0, 0.0, 0.0, 0.0) } else {
            col().gap(7.0).margin(8.0, 0.0, 0.0, 0.0).align(Put::Start).kid(link(t, say!("Add what joins smoothly"), act(|a| a.cloth_smooth())).id("cloth-smooth")).kid(link(t, say!("Whole body"), act(|a| a.cloth_all())).id("cloth-whole"))
        });
    }
    e = e.kid(s);
    let Some(d) = &p.done else { return e };
    let mut s = section(t, false).kid(head(t, say!("Pieces")));
    for (i, c) in d.sewn.cloths.iter().enumerate().take(60) {
        let (b, load) = (c.cut.bounds().size(), d.worst(i));
        let on = p.sel == Some(Pick::Piece(i));
        let r = row().id(("cloth-piece", i)).min_h(32.0).margin(0.0, -9.0, 0.0, -9.0).pad(9.0, 2.0).gap(9.0).round(R2).cursor(Cursor::Hand).click(act(move |a| a.cloth_pick(if on { None } else { Some(Pick::Piece(i)) })))
            .kid(row().size(13.0, 13.0).round(3.0).shrink(0.0).fill(shade(load))).kid(line(say!("Piece {}", c.name), body(), t.ink).grow(1.0)).kid(text(Said::measure(format!("{} × {}", fmt(b.x, 0), fmt(b.y, 0))), small().even()).ink(t.ink3));
        s = s.kid(if on { r.fill(t.blue_soft) } else { r.hover(t.hover) });
    }
    for _ in 0..d.laid.p.stuck() { s = s.kid(row().min_h(32.0).gap(9.0).kid(sign(t, Mood::Bad)).kid(line(say!("Cannot lie flat yet"), body(), t.ink2))); }
    e = e.kid(s);
    if d.sewn.seams.is_empty() { return e; }
    let mut s = section(t, false).kid(head(t, say!("Seams")));
    for (i, c) in d.sewn.seams.iter().enumerate().take(100) {
        let on = p.sel == Some(Pick::Seam(i));
        let name = |of: usize| d.cloth(of).map_or("?", |c| &d.sewn.cloths[c].name);
        let between = if c.of[0] == c.of[1] { say!("in piece {}", name(c.of[0])) } else { say!("{} to {}", name(c.of[0]), name(c.of[1])) };
        let r = row().id(("cloth-seam", i)).min_h(30.0).margin(0.0, -9.0, 0.0, -9.0).pad(9.0, 1.0).gap(9.0).round(R2).cursor(Cursor::Hand).click(act(move |a| a.cloth_pick(if on { None } else { Some(Pick::Seam(i)) })))
            .kid(text(c.name.clone(), mid()).ink(if on { t.blue_ink } else { t.ink }).w(22.0)).kid(line(between, body(), t.ink2).grow(1.0)).kid(text(say!("{} mm", fmt(c.long[0], 1)), small().even()).ink(t.ink3));
        s = s.kid(if on { r.fill(t.blue_soft) } else { r.hover(t.hover) });
        if on { s = s.kid(row().pads(2.0, 0.0, 8.0, 22.0).kid(btn(t, None, say!("Take it away"), Look::Plain, act(move |a| a.cloth_drop(i))).id("cloth-drop"))); }
    }
    e.kid(s)
}

// ---- right: whether it goes, and what is added ----
pub fn right(v: &mut V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let (Some(p), Some(q)) = (a.cloths(), a.cloth_asked()) else { return row() };
    let k = a.cloth_kind();
    let mut l = vec![];
    if let Some(e) = p.fault() { l.push(title(t, Some("flatten"), say!("It does not go"), Some(para(e, body(), t.ink2)))); }
    else if let Some(d) = &p.done {
        let n = d.laid.p.laid.len();
        l.push(title(t, Some("flatten"), if p.busy() { say!("Laying it flat") } else { say!("{n} piece|{n} pieces") }, Some(para(say!("{}, {} mm thick", k.name, fmt(numbers(q)[0], 2)), body(), t.ink2))));
        l.push(result(v, p, d));
    } else { l.push(title(t, Some("flatten"), if q.own { say!("Laying it flat") } else { say!("Looking for the best seams") }, Some(para(say!("It tries many ways to cut the shape open. That takes a few seconds."), body(), t.ink2)))); }
    // the seams
    let sharp = q.sharp;
    let mut s = section(t, false).kid(head(t, say!("Seams")));
    s = s.kid(if q.own { col().gap(7.0).align(Put::Start).kid(little(t, say!("These are your own."))).kid(btn(t, None, say!("Let the program propose them"), Look::Plain, act(|a| a.cloth_propose())).id("cloth-propose").tip(say!("Let the program propose them"), "P", say!("As few and as short as this stuff allows"))) } else { little(t, say!("Proposed: as few and as short as this stuff allows. Change them with Seams and Draw a seam above.")) });
    let across = |n: Said, d: Vec3| (None, n, false, act(move |a: &mut App| a.cloth_slice(d)));
    s = s.kid(label(t, if p.from.is_some() { say!("A seam all around, through the place") } else { say!("A seam all around, across") })).kid(seg_words(t, "cloth-slice", vec![across(Said::name("X"), Vec3::X), across(Said::name("Y"), Vec3::Y), across(Said::name("Z"), Vec3::Z)]));
    if !q.own { s = s.kid(switch(t, say!("Every sharp edge is a seam"), sharp, act(move |a| a.cloth_put(|q| q.sharp = !sharp))).id("cloth-sharp").margin(6.0, 0.0, 0.0, 0.0).tip(say!("Every sharp edge is a seam"), "", say!("Else the stuff may be folded over an edge, which saves a seam"))); }
    l.push(s);
    // the stuff
    let inside = q.inside;
    let own = q.thick >= 0.0 || q.give >= 0.0 || q.lean >= 0.0;
    let mut s = section(t, false).kid(head(t, say!("Made of"))).kid(select(t, "cloth-stuff", None, &k.name, 32.0, |a, k| a.cloth_stuff_menu(k))).kid(little(t, &k.say).margin(6.0, 0.0, 6.0, 0.0))
        .kid(seg_words(t, "cloth-side", vec![(None, say!("Outside"), !inside, act(|a| a.cloth_put(|q| q.inside = false))), (None, say!("As a lining"), inside, act(|a| a.cloth_put(|q| q.inside = true)))]))
        .kid(number(v, say!("Thickness"), "cloth thick", "mm").tip(say!("Thickness"), "", say!("The pattern is made for the middle of the stuff, so thick stuff on the outside gets a little larger")))
        .kid(number(v, say!("May stretch"), "cloth give", "").tip(say!("May stretch"), "", say!("So much it gives without a fold, and shrinks as well. Pull a strip of yours and measure it")));
    if !k.law.even { s = s.kid(number(v, say!("Threads may lean"), "cloth lean", "").tip(say!("Threads may lean"), "", say!("Woven stuff pulled slanted becomes a rhomb. So far it goes before it folds"))); }
    if own { s = s.kid(row().margin(6.0, 0.0, 0.0, 0.0).kid(link(t, say!("Usual numbers again"), act(|a| a.cloth_put(|q| (q.thick, q.give, q.lean) = (-1.0, -1.0, -1.0)))).id("cloth-usual"))); }
    l.push(s);
    let along = |n: Said, d: Thread| (None, n, q.thread == d, act(move |a: &mut App| a.cloth_put(|q| q.thread = d)));
    l.push(section(t, false).kid(head(t, if k.id == "veneer" { say!("Grain") } else { say!("Thread") })).kid(label(t, say!("It runs along")).margin(0.0, 0.0, 5.0, 0.0)).kid(seg_words(t, "cloth-thread", vec![along(say!("Longest"), Thread::Long), along(Said::name("X"), Thread::X), along(Said::name("Y"), Thread::Y), along(Said::name("Z"), Thread::Z)]))
        .kid(number(v, say!("Turned by"), "cloth turn", "").tip(say!("Turned by"), "", say!("45° lays woven stuff on the bias: it then goes around curves much better")))
        .maybe((!k.thread).then(|| little(t, say!("This stuff has no thread. The arrow on the pieces only says which way is up.")))));
    // what is added
    l.push(section(t, false).kid(head(t, say!("Edges and marks")))
        .kid(number(v, say!("Seam allowance"), "cloth allow", "mm").tip(say!("Seam allowance"), "", say!("Added along every seam, for the stitches or the glue")))
        .kid(number(v, say!("Hem"), "cloth hem", "mm").tip(say!("Hem"), "", say!("Added where nothing is sewn on, to be folded over")))
        .kid(number(v, say!("A mark every"), "cloth marks", "mm").tip(say!("A mark every"), "", say!("Short lines on both sides of a seam. They meet when it is sewn right. 0 makes none"))));
    let paper = a.cloth_paper();
    let foot = p.done.as_ref().map(|_| {
        let save = |n: &str, end: &'static str| chip(t, None, n, act(move |a| a.cloth_save(end))).id(("cloth-save", end));
        col().gap(8.0)
            .kid(row().gap(8.0).kid(select(t, "cloth-paper", None, Said::known(paper.name()), 34.0, |a, k| a.cloth_paper_menu(k)).grow(1.0)).kid(btn(t, None, say!("Save PDF"), Look::Main, act(|a| a.cloth_save("pdf"))).id("cloth-pdf").tip(say!("Save PDF"), "", say!("In true size over as many pages as it takes, with marks to glue them together and a line to check the size"))))
            .kid(row().gap(8.0).kid(save("DXF", "dxf")).kid(save("SVG", "svg")).kid(chip(t, Some("nest"), say!("Lay on sheets"), act(|a| a.cloth_nest())).id("cloth-nest")))
    });
    frame(t, "cloth", l, foot)
}
fn result(v: &V<'_>, p: &Page, d: &Done) -> El {
    let (a, t) = (v.a, v.t);
    let (q, k) = (&d.laid.p, a.cloth_kind());
    let (most, least) = q.strain();
    let mut s = section(t, true);
    let notes = points(d, k);
    if notes.is_empty() && q.load().is_finite() { s = s.kid(check(t, Mood::Good, if 100.0 * most.max(-least) < 0.1 { say!("It unrolls without any stretch") } else { say!("{} goes around this", k.name) }, None)); }
    for n in notes { s = s.kid(check(t, if n.bad { Mood::Bad } else { Mood::Warn }, n.say, None)).kid(little(t, n.why).margin(0.0, 0.0, 6.0, 27.0)); }
    if !q.lost.is_empty() { s = s.kid(note(t, Mood::Warn, say!("{n} drawn seam lies where nothing is covered.|{n} drawn seams lie where nothing is covered.", n = q.lost.len()), vec![chip(t, None, say!("Take away"), act(|a| a.cloth_lost()))]).margin(8.0, 0.0, 0.0, 0.0)); }
    let pc = |v: f64| Said::measure(format!("{} %", fmt(100.0 * v, if v.abs() < 0.01 { 2 } else { 1 })));
    s = s.kid(kv(t, say!("Largest stretch"), value(t, pc(most))).tip(say!("Largest stretch"), "", say!("At the worst place. The colours on the shape show where"))).kid(kv(t, say!("Largest shrink"), value(t, pc(-least))).tip(say!("Largest shrink"), "", say!("There the stuff is too wide and has to be pressed together")));
    if !d.how().law.even { s = s.kid(kv(t, say!("Threads lean"), value(t, Said::measure(format!("{}°", fmt(q.slant().to_degrees(), 1)))))); }
    if !d.sewn.seams.is_empty() {
        s = s.kid(kv(t, say!("Seams"), value(t, Said::measure(format!("{} m", fmt(d.sewn.seam_long() / 1000.0, 2))))).tip(say!("Seams"), "", say!("All of them together")))
            .kid(kv(t, say!("Sides of a seam differ"), value(t, say!("{} mm", fmt(d.sewn.uneven(), 2)))).tip(say!("Sides of a seam differ"), "", say!("At most. What is sewn together has to be equally long")));
    }
    let area: f64 = d.sewn.cloths.iter().map(|c| c.cut.area().abs() - c.holes.iter().map(|h| h.area().abs()).sum::<f64>()).sum();
    s = s.kid(kv(t, say!("Stuff in the pieces"), value(t, Said::measure(format!("{} m²", fmt(area / 1e6, 3))))).tip(say!("Stuff in the pieces"), "", say!("With what is added for seams and hems, without what is left over. Lay on sheets says how much to buy")));
    if let Some(Pick::Seam(i)) = p.sel && let Some(c) = d.sewn.seams.get(i) { s = s.kid(kv(t, say!("Seam {}", c.name), value(t, say!("{} and {} mm", fmt(c.long[0], 2), fmt(c.long[1], 2))))); }
    s
}
impl App {
    pub fn cloth_stuff_menu(&mut self, k: u64) {
        let now = self.cloth_kind().id;
        let l = KINDS.iter().map(|q| { let id = q.id; entry(None, &q.name, act(move |a| a.cloth_stuff(id))).hint(say!("May stretch {} %", fmt(q.give, 1))).on(id == now) }).collect();
        self.open_menu(To::Key(k), Side::Below, l);
    }
    pub fn cloth_paper_menu(&mut self, k: u64) {
        let now = self.cloth_paper();
        let l = Paper::ALL.into_iter().map(|p| { let n = self.cloths().and_then(|q| q.done.as_ref()).map_or(0, |d| file::pages(&d.sewn, p).1.len()); entry(None, Said::known(p.name()), act(move |a| a.cloth_put(|q| q.paper = p.name().into()))).hint(say!("{n} page|{n} pages")).on(p == now) }).collect();
        self.open_menu(To::Key(k), Side::Below, l);
    }
}

// ---- on the part ----
pub fn over(v: &mut V<'_>, plate: &mut Plate) {
    let (a, t) = (v.a, v.t);
    let (Some(p), Some(w)) = (a.cloths(), a.work()) else { return };
    if let Some(d) = &p.done { scale(t, plate, d); }
    if p.busy() { plate.els.push(working(a, t)); }
    if w.flight.is_some() || w.tool.is_some() { return; }
    let mut l = vec![];
    if let Some(d) = &p.done && p.hand == Hand::Faces && a.grab.is_none() && d.sewn.cloths.len() > 1 {
        let z = w.scene.cam.eye(1.0, 1.0, w.bounds()).z;
        // only on what looks this way, or the numbers lie in front of other pieces
        for c in d.sewn.cloths.iter().take(30) { if let Some(q) = d.laid.middle(c.of) && let Some(n) = d.laid.p.skin.nearest(q).map(|x| x.2) && n.dot(z) > 0.15 { l.push(Mark::Label { p: q, d: pt(0.0, 0.0), words: vec![Word::Say(Said::name(c.name.clone()))], cut: false }); } }
    }
    plate.marks(v, l);
    if let Some(f) = p.from {
        let (r, c) = (plate.room, t.green);
        let (q, to) = (w.seen_at(f), a.at);
        plate.els.push(draw(move |b, _| { let _ = r; if let Some(to) = to { b.dashes(&[q, to], 2.0, [7.0, 5.0], c); } b.disc(q, 5.5, c, 2.0, rgb(0xffffff)); }).cover().through());
    }
    if let (Some(s), Some(at), None) = (&p.read, a.at, a.grab) {
        plate.under_pointer(at, s.clone(), t);
    }
}
/// What the colours say.
fn legend(t: T, d: &Done, wide: f32) -> El {
    let give = fmt(100.0 * d.how().give, 1);
    let bar = draw(move |b, n| { let r = n.r; for i in 0..60 { b.part(rect(r.x + r.w * i as f32 / 60.0, r.y + 2.0, r.w / 60.0 + 0.5, 9.0), 0.0, 0, ramp((i as f32 + 0.5) / 60.0)); } }).size(wide, 13.0);
    col().gap(2.0).kid(bar).kid(row().w(wide).justify(Put::Between).kid(text(say!("shrinks {give} %"), small().even()).ink(t.ink2)).kid(text(say!("fits"), small()).ink(t.ink2)).kid(text(say!("stretches {give} %"), small().even()).ink(t.ink2)))
        .justify(Put::Center).w(wide + 28.0).h(50.0).pad(14.0, 8.0).round(R3).fill(t.float.fade(0.9)).ring(0.5, t.line).solid()
}
fn scale(t: T, plate: &mut Plate, d: &Done) {
    let room = plate.room;
    let wide = 320f32.min(room.w - 40.0);
    plate.set(rect(room.mid().x - wide / 2.0 - 14.0, room.bottom() - 62.0, wide + 28.0, 50.0), legend(t, d, wide));
}
fn working(a: &App, t: T) -> El {
    let own = a.cloth_asked().is_some_and(|q| q.own);
    let s = a.cloth_since().unwrap_or(0.0);
    let say = if own || s < 1.0 { say!("Laying it flat") } else { say!("Trying seams, {} s", fmt(s.floor(), 0)) };
    row().abs(Some(12.0), Some(12.0), None, None).h(34.0).pad(12.0, 0.0).gap(10.0).round(9.0).fill(t.float.fade(0.94)).ring(0.5, t.line).solid().kid(text(say, small().even()).ink(t.ink2))
}

// ---- the flat pieces ----
pub fn stage(v: &mut V<'_>) -> (El, Vec<El>) {
    let (a, t) = (v.a, v.t);
    let Some(p) = a.cloths() else { return (stack(), vec![]) };
    let mut e = stack().round(R3).clip().kid(row().cover().fill(t.well));
    match &p.done {
        Some(d) if !d.sewn.cloths.is_empty() => e = e.kid(paint(v, p, d)),
        _ => { let (big, say) = if p.busy() { (say!("Laying it flat"), say!("The pieces show here in a moment.")) } else { (say!("No piece lies flat yet"), say!("The shape is closed in itself. It needs a seam, so go back to it with Space.")) }; e = e.kid(col().cover().through().justify(Put::Center).align(Put::Center).gap(6.0).kid(text(big, size(17.0).weight(600)).ink(t.ink2)).kid(para(say, body(), t.ink3).w(360.0))); }
    }
    let cursor = if p.hot.is_some() { Cursor::Hand } else { Cursor::Arrow };
    e = e.kid(row().cover().id("stage").cursor(cursor).raw(|r, _| Some(act(move |a| a.on_stage(r)))));
    if let Some(d) = &p.done { let r = a.stage(); let wide = 320f32.min(r.w - 160.0); e = e.kid(row().abs(Some((r.w - wide - 28.0) / 2.0), None, None, Some(12.0)).kid(legend(t, d, wide))); }
    e = e.kid(col().abs(None, Some(12.0), Some(12.0), None).pad(3.0, 3.0).round(9.0).fill(t.float.fade(0.9)).ring(0.5, t.line).solid().kid(ib_of(t, "fit", 32.0, 19.0, false, act(|a| a.cloth_fit())).h(31.0).id("cloth-fit").tip(say!("All pieces"), "F6", "")));
    if p.busy() { e = e.kid(working(a, t)); }
    (e.kid(row().cover().round(R3).rim(0.5, t.line).through()), vec![])
}
fn paint(v: &V<'_>, p: &Page, d: &std::sync::Arc<Done>) -> El {
    let (a, t) = (v.a, v.t);
    let (o, eye) = (a.cloth_seen(Vec2::ZERO), a.cloth_eye().k);
    let (hot, sel, d) = (p.hot, p.sel, d.clone());
    let plain = if t.dark { rgb(0x4b545c) } else { rgb(0xffffff) };
    draw(move |b, _| {
        let at = |q: Vec2| pt(o.x + q.x as f32 * eye, o.y - q.y as f32 * eye);
        let seen = b.seen();
        for i in 0..d.sewn.cloths.len() {
            let bb = d.sewn.cloths[i].cut.bounds();
            let (lo, hi) = (at(pt2(bb.lo + d.at[i], bb.hi + d.at[i], false)), at(pt2(bb.lo + d.at[i], bb.hi + d.at[i], true)));
            if hi.x < seen.x || lo.x > seen.right() || hi.y < seen.y || lo.y > seen.bottom() { continue; }
            for q in &d.ground[i] { let [x, y, z] = q.map(at); b.triangle(x, y, z, plain); }
            for (q, s) in &d.fill[i] { let [x, y, z] = wider(q.map(at), 0.5); b.triangle(x, y, z, shade((s[0] + s[1] + s[2]) / 3.0)); }
            let mine = hot == Some(i) || sel == Some(Pick::Piece(i));
            for (on, l) in &d.lines[i] {
                let l: Vec<Pt> = l.iter().map(|q| at(*q)).collect();
                let (w, c) = match *on { file::CUT => (if mine { 2.5 } else { 1.5 }, if mine { t.blue } else { t.ink }), file::SEW => (1.0, t.ink.fade(0.55)), file::MARK => (1.5, t.ink), _ => (1.25, rgb(0x101418)) };
                if *on == file::SEW { b.dashes(&l, w, [5.0, 4.0], c); } else { b.lines(&l, w, c); }
            }
            if let Some(Pick::Seam(k)) = sel { for (_, l) in d.sides[i].iter().filter(|s| s.0 == k) { let l: Vec<Pt> = l.iter().map(|q| at(*q)).collect(); b.lines(&l, 4.0, t.blue); } }
        }
    }).cover().through()
}
/// The upper left or the lower right corner in the window, where y runs down.
fn pt2(lo: Vec2, hi: Vec2, end: bool) -> Vec2 { if end { Vec2::new(hi.x, lo.y) } else { Vec2::new(lo.x, hi.y) } }
/// All sides moved out a little, so that no light line stays between two triangles.
use super::nest::wider;
