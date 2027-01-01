//! The page that asks whether a part can be made: the four ways on the left, the reasons and repairs on the right, colours on the part.
use ecad_say::{Said, say};
use super::V;
use super::marks::{Mark, Plate, Word};
use super::right::{frame, title};
use super::trial::ramp;
use crate::app::*;
use crate::kit::*;
use crate::make::{facts, mend, mood, numbers, reached, spot, sum};
use crate::theme::*;
use crate::trial::Mood as Say;
use crate::work::{Work, swatch};
use app_doc::tables::material;
use app_make::{Grade, Point, RESINS, See, Way};
use app_ui::el::{Cursor, Put, Side, To, col, draw, icon, row, text};
use app_ui::geom::{pt, rect};
use kern_math::Vec3;

fn little(t: T, s: impl ecad_say::Say) -> El { para(s, size(14.0), t.ink3) }
fn pic(w: Way) -> &'static str { match w { Way::Print => "printer", Way::Mill => "mill", Way::Sheet => "flat", Way::Mould => "mould" } }
fn see_of(s: See, w: Way) -> (&'static str, Said, &'static str, Said) {
    match s {
        See::Points => ("make", say!("Problems"), "P", say!("Orange can be made but costs more, red cannot be made like this")),
        See::Walls => ("shell", say!("Wall thickness"), "T", say!("How thick the material is behind every place")),
        See::Reach => if w == Way::Print { ("draft", say!("Overhangs"), "U", say!("What leans so far that it needs support")) } else { ("draft", say!("Undercuts"), "U", if w == Way::Mould { say!("What neither half of the mould lets go of") } else { say!("What a straight cutter does not get to") }) },
        See::Rounds => ("round", say!("Inner fillets"), "R", say!("How tight the corners inside are. Red lines have no radius at all.")) ,
    }
}
fn ink(t: T, m: Say) -> app_ui::geom::Color { match m { Say::None => t.ink, Say::Good => t.green, Say::Warn => t.amber, Say::Bad => t.red } }
fn kind(g: Grade) -> Mood { match g { Grade::Bad => Mood::Bad, Grade::Warn => Mood::Warn, Grade::Good => Mood::Good } }

// ---- left: the ways ----
pub fn left(v: &mut V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let (Some(p), Some(w)) = (a.makes(), a.work()) else { return row() };
    let now = a.make_way();
    let mut s = section(t, true).kid(head(t, say!("Can it be made?")));
    for way in Way::ALL {
        let on = way == now;
        let q = p.verdict(way);
        let e = row().id(("make-way", way.name())).min_h(50.0).margin(0.0, -8.0, 0.0, -8.0).pad(8.0, 5.0).gap(10.0).round(R2).cursor(Cursor::Hand).click(act(move |a| a.make_as(way)))
            .kid(icon(pic(way), 22.0).ink(if on { t.blue_ink } else { t.ink2 }))
            .kid(col().grow(1.0).kid(line(Said::known(way.name()), mid(), if on { t.blue_ink } else { t.ink })).kid(line(q.map_or(say!("Looking …"), |q| match q.grade() { Grade::Bad => say!("Not like this"), Grade::Warn => say!("Yes, with care"), Grade::Good => say!("Yes") }), small(), t.ink3)))
            .maybe(q.map(|q| sign(t, kind(q.grade()))));
        s = s.kid(if on { e.fill(t.blue_soft) } else { e.hover(t.hover).press(t.press) });
    }
    let mut e = col().id("left").scroll().pads(0.0, 0.0, 16.0, 0.0).kid(s);
    let body = a.make_body();
    let several = w.shown.iter().filter(|s| !s.solid.body.sheet && !w.part.look(s.solid.id).hide).count() > 1;
    if let (true, Some(b)) = (several, body) { e = e.kid(section(t, false).kid(head(t, say!("Which body"))).kid(select(t, "make-body", None, &w.body_name(b), 32.0, |a, k| a.make_body_menu(k)))); }
    let stuff = |e: El| {
        let Some(b) = body else { return e };
        let m = w.part.material_of(b);
        e.kid(select(t, "make-material", Some(swatch(m)), crate::stock::called(material(m)), 32.0, move |a, _| a.open_stock(if several { vec![b] } else { vec![] })))
    };
    let mut s = section(t, false);
    s = match now {
        Way::Print => { let (p, f) = (a.printer(), a.filament()); s.kid(head(t, say!("Printer"))).kid(select(t, "make-printer", None, Said::same(p.name), 32.0, |a, k| a.printer_menu(k))).kid(label(t, say!("Filament"))).kid(select(t, "make-filament", Some(super::print::rgb(f.ink)), Said::same(f.name), 32.0, |a, k| a.filament_menu(k))).kid(link(t, say!("Get it ready to print"), act(|a| a.open_print())).margin(12.0, 0.0, 0.0, 0.0)) }
        Way::Mill => stuff(s.kid(head(t, say!("Material")))).kid(little(t, say!("Metal holds thinner walls than plastic.")).margin(6.0, 0.0, 0.0, 0.0)),
        Way::Sheet => stuff(s.kid(head(t, say!("Material")))).kid(little(t, say!("It decides how tightly the sheet can be bent.")).margin(6.0, 0.0, 0.0, 0.0)),
        Way::Mould => {
            let r = a.make_resin();
            let pull = p.pull;
            let along = |name: Said, d: Option<Vec3>| (None, name, pull == d, act(move |a: &mut App| a.make_pull(d)));
            s.kid(head(t, say!("Plastic"))).kid(select(t, "make-resin", None, Said::known(r.name), 32.0, |a, k| a.resin_menu(k))).kid(label(t, say!("The mould opens along")))
                .kid(seg_words(t, "make-pull", vec![along(say!("Best"), None), along(Said::same("X"), Some(Vec3::X)), along(Said::same("Y"), Some(Vec3::Y)), along(Said::same("Z"), Some(Vec3::Z))]))
                .maybe(p.verdict(Way::Mould).filter(|_| pull.is_none()).and_then(|v| v.facts.iter().find(|f| f.0 == "Opens along")).map(|f| little(t, say!("{} needs the fewest moving pieces.", f.1)).margin(6.0, 0.0, 0.0, 0.0)))
        }
    };
    if !p.chosen() { s = s.kid(little(t, say!("{} is looked at first because of the material. Pick another way above.", Said::known(now.name()))).margin(12.0, 0.0, 0.0, 0.0)); }
    e.kid(s)
}
impl App {
    pub fn resin_menu(&mut self, k: u64) {
        let now = self.make_resin().id;
        let l = RESINS.iter().map(|r| { let id = r.id; entry(None, Said::known(r.name), act(move |a| a.make_of(id))).hint(say!("Walls of {} to {} mm", fmt(r.min, 1), fmt(r.max, 1))).on(id == now) }).collect();
        self.open_menu(To::Key(k), Side::Below, l);
    }
    pub fn make_body_menu(&mut self, k: u64) {
        let now = self.make_body();
        let Some(w) = self.work() else { return };
        let l = w.shown.iter().filter(|s| !s.solid.body.sheet && !w.part.look(s.solid.id).hide).map(|s| { let id = s.solid.id; entry(None, w.body_name(id), act(move |a| a.make_which(id))).on(Some(id) == now) }).collect();
        self.open_menu(To::Key(k), Side::Below, l);
    }
}

// ---- right: the reasons ----
pub fn right(v: &mut V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let (Some(p), Some(w)) = (a.makes(), a.work()) else { return row() };
    let way = a.make_way();
    if let Some(e) = p.fault() { return frame(t, "make", vec![title(t, Some("make"), say!("It cannot be looked at"), Some(para(e, body(), t.ink2)))], None); }
    let Some(q) = p.verdict(way) else {
        let none = a.make_body().is_none();
        return frame(t, "make", vec![title(t, Some(pic(way)), if none { say!("Nothing solid") } else { say!("Looking at the part") }, Some(para(if none { say!("Show a solid body, or go back and build one.") } else { say!("The answer is here in a moment.") }, body(), t.ink2)))], None);
    };
    let (big, rest) = sum(q);
    let mut l = vec![col().pads(8.0, 16.0, 10.0, 16.0).gap(3.0).kid(line(Said::known(way.name()), small(), t.ink3)).kid(para(big, size(21.0).weight(650), ink(t, mood(q.grade())))).maybe(rest.map(|r| para(r, body(), t.ink)))];
    let open = |g: bool| q.points.iter().enumerate().filter(move |p| (p.1.grade == Grade::Good) == g);
    if open(false).next().is_some() {
        let mut s = col().pads(4.0, 8.0, 10.0, 8.0).line_top(t.line2);
        for (i, k) in open(false) { s = s.kid(point(v, w, i, k, p.pick == Some(i))); }
        l.push(s);
    }
    if open(true).next().is_some() { let mut s = section(t, false); for (_, k) in open(true) { s = s.kid(check(t, Mood::Good, &k.say, None)); } l.push(s); }
    let mut s = section(t, false).kid(head(t, say!("Numbers")));
    for (k, x) in facts(q).into_iter().chain(p.look().map_or(vec![], |l| numbers(l).into_iter().filter(|n| !q.facts.iter().any(|f| f.0 == n.0)).collect())) { s = s.kid(kv(t, k, value(t, x))); }
    l.push(s);
    let from = match way {
        Way::Print => say!("The part was really sliced for this printer, on the side that lies best."),
        Way::Mill => say!("These are the limits of ordinary shops with three and more axes. A shop can often do more for more money."),
        Way::Sheet => say!("These are the usual limits of shops that bend sheets. The tools of your shop have the last word."),
        Way::Mould => say!("These are the usual limits of mould makers. Yours has the last word, above all about ribs and where the plastic flows in."),
    };
    l.push(section(t, false).kid(head(t, say!("How far to trust it"))).kid(little(t, from)));
    let first = open(false).next().is_some();
    frame(t, "make", l, first.then(|| row().kid(btn_key(t, if p.pick.is_some() { say!("Show the next one") } else { say!("Show it on the part") }, "W", act(|a| { a.make_key("W"); })).grow(1.0))))
}
fn point(v: &V<'_>, w: &Work, i: usize, q: &Point, on: bool) -> El {
    let t = v.t;
    let shows = q.at.is_some();
    let fix = v.a.make_body().and_then(|b| mend(w, b, q.fix.as_ref()?)).map(|m| m.0);
    let go = act(move |a: &mut App| { let on = a.makes().is_some_and(|p| p.pick == Some(i)); a.make_point(if on { None } else { Some(i) }); });
    let mut e = col().id(("make-point", i)).pad(8.0, 7.0).gap(4.0).round(R2)
        .kid(row().align(Put::Start).gap(9.0).kid(sign(t, kind(q.grade)).margin(1.0, 0.0, 0.0, 0.0)).kid(col().grow(1.0).gap(3.0).kid(para(&q.say, mid(), if on { t.blue_ink } else { t.ink })).maybe((!q.why.is_empty()).then(|| little(t, &q.why)))));
    if let Some(name) = fix { e = e.kid(row().pads(4.0, 0.0, 2.0, 27.0).kid(btn(t, None, &name, if on { Look::Main } else { Look::Plain }, act(move |a| a.make_mend(i))).id(("make-mend", i)))); }
    if shows { e = e.cursor(Cursor::Hand).click(go); }
    if on { e.fill(t.blue_soft) } else { e.hover(t.hover) }
}

// ---- the strip and the stage ----
pub fn strip(v: &V<'_>, r: El, tool: &dyn Fn(&'static str, Said, bool, Act) -> El, rule: &dyn Fn() -> El) -> El {
    let (Some(p), Some(w)) = (v.a.makes(), v.a.work()) else { return r };
    let way = v.a.make_way();
    let mut r = r.kid(tool("left", say!("Back to the part"), false, act(|a| a.close_make())).id("make-back").tip(say!("Back to the part"), ecad_say::code("Esc"), "")).kid(rule());
    for s in [See::Points, See::Walls, See::Reach, See::Rounds] {
        if s == See::Reach && way == Way::Sheet { continue; }
        let (ic, name, key, how) = see_of(s, way);
        r = r.kid(tool(ic, name.clone(), p.see == s, act(move |a| a.make_see(s))).id(("make-see", s)).tip(name, key, how));
    }
    r.kid(rule()).kid(tool("section", say!("Section"), w.cut.open, act(|a| a.start("section"))).tip(say!("Section"), "X", say!("Cut the view open")))
        .kid(tool("info", say!("How to"), false, act(|a| a.open_guide("parts/can-it-be-made.md"))).tip(say!("How to"), "F1", say!("What each way of making asks of a part")))
}

/// The scale, and words where they belong.
pub fn over(v: &mut V<'_>, plate: &mut Plate) {
    let (a, t) = (v.a, v.t);
    let (Some(p), Some(w)) = (a.makes(), a.work()) else { return };
    let way = a.make_way();
    if let Some(s) = &p.on {
        let room = plate.room;
        let dot = |c: app_ui::geom::Color, name: Said| row().gap(7.0).kid(row().size(12.0, 12.0).round(3.0).fill(c).shrink(0.0)).kid(text(name, small()).ink(t.ink2));
        let (e, wide, high) = match p.see {
            See::Points => { let l = [(0.72, say!("Costs more")), (0.95, say!("Cannot be made"))]; (row().gap(18.0).kids(l.into_iter().map(|(x, n)| dot(ramp(x), n))), 240.0, 34.0) }
            See::Reach => { let l = reached(way); (row().gap(18.0).kids(l.iter().map(|r| dot(ramp(r.shade()), Said::known(r.name(way))))), if l.len() == 4 { 420.0 } else if l.len() == 3 { 360.0 } else { 250.0 }, 34.0) }
            See::Walls | See::Rounds => {
                let wide = 300f32.min(room.w - 40.0);
                let bar = draw(move |b, n| { let r = n.r; for i in 0..60 { b.part(rect(r.x + r.w * i as f32 / 60.0, r.y + 2.0, r.w / 60.0 + 0.5, 9.0), 0.0, 0, ramp(1.0 - (i as f32 + 0.5) / 60.0)); } }).size(wide, 13.0);
                (col().gap(2.0).kid(bar).kid(row().w(wide).kid(text(if p.see == See::Walls { say!("thin") } else { say!("tight") }, small()).ink(t.ink2)).kid(gap()).kid(text(say!("{} mm and more", fmt(s.top, 1)), small().even()).ink(t.ink2))), wide, 50.0)
            }
        };
        let r = rect(room.mid().x - wide / 2.0 - 14.0, room.bottom() - high - 12.0, wide + 28.0, high);
        plate.set(r, e.justify(Put::Center).w(wide + 28.0).h(high).pad(14.0, 8.0).round(R3).fill(t.float.fade(0.9)).ring(0.5, t.line).solid());
    }
    if w.flight.is_some() || w.tool.is_some() { return; }
    if let Some((at, say)) = spot(p, way) {
        let side = if w.seen_at(at).x + 260.0 > plate.room.right() - 90.0 { -44.0 } else { 44.0 };
        plate.marks(v, vec![Mark::Label { p: at, d: pt(side, -46.0), words: vec![Word::Say(say)], cut: false }]);
    } else if let (Some(s), Some(at), None) = (&p.read, a.at, a.grab) {
        let r = plate.room;
        plate.els.push(row().abs(Some(at.x - r.x + 16.0), Some(at.y - r.y + 14.0), None, None).h(24.0).pad(8.0, 0.0).round(R1).fill(t.main).through().kid(text(s.clone(), small().even()).ink(t.main_ink)));
    }
}
pub fn hint(a: &App) -> Said {
    let Some(p) = a.makes() else { return Said::default() };
    if p.pick.is_some() { return say!("**W** shows the next one, **Enter** mends it, **Esc** leaves it"); }
    match p.see { See::Points => say!("**Click** a coloured face to see what is wrong with it, **W** goes through all points"), See::Walls => say!("**Point** at the part to read how thick it is"), See::Reach => say!("**Point** at the part to read how it is reached"), See::Rounds => say!("**Point** at a fillet to read its radius") }
}
