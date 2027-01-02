//! The page of a shaft, a bearing, a bolted joint or a spring: what it has to do, what it is, and how well that holds.
use super::Asm;
use super::duty::{self, Drawn, Pick, Row, Thing, Told};
use super::machines::{Mach, What, num};
use crate::app::*;
use crate::kit::*;
use crate::theme::*;
use crate::view::V;
use crate::view::right::{frame, title};
use ecad_say::{Said, Say, say, word};
use app_bear::{bolt, spring, stuff};
use app_doc::machine::{AskBearing, AskBolt, AskShaft, AskSpring, Asks, Clamped, Clean, Ends, Rolls, Seat, Sits, Stretch, Winds};
use app_ui::el::{Put, Side, To, col, draw, key, row};
use app_ui::geom::{pt, rect};

/// What every page ends with.
pub const NO_ENGINEER: &str = word!("These are sums by public formulas, with what you typed in. They replace no engineer who checks it and signs for it.");

/// The four pages as a menu, for the button above the stage.
pub fn menu(a: &mut App, to: To) {
    let now = a.asm().and_then(Asm::asked).map(What::of);
    let l = What::ALL.into_iter().map(|w| entry(Some(w.icon()), w.name(), act(move |a| a.open_mach(w))).hint(w.say()).on(now == Some(w))).collect();
    a.open_menu(to, Side::Below, l);
}

/// A line with a name on the left and a menu of choices on the right.
fn choose(t: T, name: impl Say, k: &'static str, now: impl Say, list: Vec<(Said, Said, bool, Act)>) -> El {
    row().min_h(34.0).gap(8.0).justify(Put::Between).kid(line(name, body(), t.ink2)).kid(select(t, k, None, now, 30.0, move |a, k| {
        let l = list.iter().map(|(n, h, on, f)| entry(None, n.clone(), f.clone()).hint(h.clone()).on(*on)).collect();
        a.open_menu(To::Key(k), Side::BelowEnd, l);
    }).max_w(210.0))
}
fn ask(f: impl Fn(&mut Asks) + 'static) -> Act { act(move |a| a.mach_ask(|q| f(q))) }
fn shaft(f: impl Fn(&mut AskShaft) + Clone + 'static) -> Act { ask(move |q| if let Asks::Shaft(q) = q { f(q); }) }
fn bearing(f: impl Fn(&mut AskBearing) + Clone + 'static) -> Act { ask(move |q| if let Asks::Bearing(q) = q { f(q); }) }
fn bolted(f: impl Fn(&mut AskBolt) + Clone + 'static) -> Act { ask(move |q| if let Asks::Bolt(q) = q { f(q); }) }
fn sprung(f: impl Fn(&mut AskSpring) + Clone + 'static) -> Act { ask(move |q| if let Asks::Spring(q) = q { f(q); }) }

struct Page<'a> { t: T, app: &'a App, a: &'a Asm, p: &'a Mach, told: &'a Told }
impl Page<'_> {
    fn n(&self, name: impl Say, k: &'static str, i: usize) -> El { kv(self.t, name, self.app.anum(num(k, i), "panel")) }
    fn tip(&self, name: Said, k: &'static str, i: usize, say: Said) -> El { self.n(name.clone(), k, i).tip(name, "", say) }
    fn more(&self, e: El, l: impl FnOnce() -> Vec<El>) -> El {
        let on = self.p.more;
        let e = e.kid(row().margin(4.0, 0.0, 4.0, 0.0).kid(link(self.t, if on { say!("Less") } else { say!("More to set") }, act(|a| { if let Some(p) = a.mach_page() { p.more = !p.more; } a.dirty = true; })).id("mach-more")));
        if on { e.kids(l()) } else { e }
    }
}

pub fn panel(v: &V<'_>, a: &Asm) -> El {
    let (t, app) = (v.t, v.a);
    let (Some(p), Some(q)) = (&a.mach.page, a.asked()) else { return row() };
    let Some(told) = a.mach_told() else { return row() };
    let w = What::of(q);
    let g = Page { t, app, a, p, told: &told };
    let under = match (p.of, p.on.first()) { (Some(k), _) => a.duty(k).and_then(|d| d.on.first().map(|c| (d.on.len(), *c))).map(|(n, c)| if n > 1 { say!("{} and {} more like it", a.name(app_doc::app_joint::CompId::new(c)), n - 1) } else { a.name(app_doc::app_joint::CompId::new(c)) }), (None, Some(c)) => Some(say!("{}, as it is now", a.name(app_doc::app_joint::CompId::new(*c)))), _ => None };
    // its own name again says nothing
    let under = under.filter(|n| *n != w.name());
    let mut l = vec![title(t, Some(w.icon()), w.name(), Some(para(under.unwrap_or_else(|| w.say()), body(), t.ink2)))];
    l.extend(match q { Asks::Shaft(q) => of_shaft(&g, q), Asks::Bearing(q) => of_bearing(&g, q), Asks::Bolt(q) => of_bolt(&g, q), Asks::Spring(q) => of_spring(&g, q) });
    l.push(answer(&g, w));
    if !told.picks.is_empty() { l.push(picks(&g, w)); }
    if w == What::Shaft && p.of.is_some() { l.push(stages(&g)); }
    let mut e = section(t, false).kid(para(Said::known(NO_ENGINEER), small(), t.ink3).margin(4.0, 0.0, 6.0, 0.0));
    if p.of.is_some() { e = e.kid(link(t, say!("Don't look after it any more"), act(|a| a.mach_forget())).tip(say!("The part stays"), "", say!("Only what was asked of it goes"))); }
    l.push(e);
    // what a shaft needs next
    let free = w == What::Shaft && p.of.is_some_and(|k| (0..told.carries.len()).any(|i| a.bearing_at(k, i as u32).is_none()));
    // the first of those that would do
    let mend = told.picks.iter().find(|k| !k.on).filter(|_| (p.of.is_some() || !p.on.is_empty()) && told.none.is_none() && told.holds() == Some(false)).cloned();
    let free = free && mend.is_none();
    let close = btn(t, None, if p.of.is_some() { say!("Done") } else { say!("Close") }, if p.of.is_some() && !free && mend.is_none() { Look::Main } else { Look::Plain }, act(|a| { a.close_mach(); })).id("mach-close");
    // the verdict stays in view, however far down one reads
    let (m, say) = match (&told.none, told.holds()) { (Some(_), _) => (Mood::Bad, say!("Nothing holds yet")), (None, Some(false)) => (Mood::Bad, say!("Too weak: {}", told.is)), (None, None) => (Mood::Plain, told.is.clone()), (None, Some(true)) => (Mood::Good, told.is.clone()) };
    let verdict = row().gap(8.0).kid(sign(t, m)).kid(para(say, mid(), if m == Mood::Bad { t.red } else { t.ink }).grow(1.0)).id("mach-verdict");
    let foot = row().gap(8.0).kid(if free || mend.is_some() { close } else { close.even() }).maybe((p.of.is_none()).then(|| {
        let name = if w == What::Bolt && p.on.is_empty() { say!("Put them in") } else if p.on.is_empty() { say!("Put it in") } else { say!("Look after it") };
        off(btn(t, None, name, Look::Main, act(|a| a.mach_put(None))).id("mach-put").even(), told.thing.is_none())
    }))
        .maybe(free.then(|| btn(t, None, say!("Add bearings"), Look::Main, act(|a| a.mach_bearings(Rolls::Deep))).id("mach-bearings").even().tip(say!("Add bearings"), "", say!("Deep groove ball bearings that last 10\u{202f}000 hours with what this shaft does, each in its place and joined so that it turns. Click one in the list to change it"))))
        .maybe(mend.map(|k| { let tip = say!("It becomes {}", k.name); btn(t, None, say!("Make it hold"), Look::Main, act(move |a| a.mach_take(&k))).id("mach-mend").even().tip(say!("Make it hold"), "", tip) }));
    frame(t, ("right-mach", p.of, w), l, Some(col().kid(verdict).kid(foot)))
}

// ---- what it comes to ----
fn line_of(t: T, r: &Row, how: bool) -> El {
    col().pad(0.0, 4.0).kid(row().gap(8.0).align(Put::Start).kid(sign(t, r.mood).margin(1.0, 0.0, 0.0, 0.0)).kid(para(r.name.clone(), body(), t.ink).grow(1.0)).kid(line(r.value.clone(), mid(), if r.mood == Mood::Bad { t.red } else { t.ink }).shrink(0.0)))
        .maybe((!r.why.is_empty()).then(|| para(r.why.clone(), small(), t.ink2).margin(1.0, 0.0, 0.0, 26.0)))
        .maybe((how && !r.how.is_empty()).then(|| para(r.how, small(), t.ink3).margin(1.0, 0.0, 0.0, 26.0)))
}
fn answer(g: &Page<'_>, w: What) -> El {
    let (t, told) = (g.t, g.told);
    let now = g.p.of.is_some() || !g.p.on.is_empty();
    let mut e = section(t, false).kid(row().min_h(32.0).pads(8.0, 0.0, 4.0, 0.0).gap(8.0).kid(line(if now { say!("Does it hold?") } else { say!("Proposed") }, size(14.0).weight(600), t.ink2).grow(1.0)).maybe((!told.rows.is_empty()).then(|| { let on = g.p.how; link(t, if on { say!("Hide formulas") } else { say!("Show formulas") }, act(move |a| { if let Some(p) = a.mach_page() { p.how = !on; } a.dirty = true; })) })));
    if !told.is.is_empty() { e = e.kid(para(told.is.clone(), size(16.0).weight(600), t.ink).margin(0.0, 0.0, 6.0, 0.0).id("mach-is")); }
    e = match (&told.none, told.holds()) {
        (Some(why), _) => e.kid(note(t, Mood::Bad, why, vec![])),
        (None, Some(false)) => e.kid(note(t, Mood::Bad, say!("Too weak. {}", told.worst().unwrap_or_default()), vec![])),
        (None, Some(true)) => e.kid(note(t, Mood::Good, if told.rows.iter().any(|r| r.mood == Mood::Warn) { say!("It does what you ask. Look at what is marked") } else { say!("By these sums it does what you ask") }, vec![])),
        _ => e,
    };
    if let Some(d) = &told.drawn { e = e.kid(picture(t, d)); }
    if w == What::Shaft && let Some(k) = g.p.of { e = e.kid(rides(g, k)); }
    e = e.kids(told.rows.iter().map(|r| line_of(t, r, g.p.how)));
    e
}
/// The bearings of a shaft: what each has to take, and which one stands there.
fn rides(g: &Page<'_>, k: u32) -> El {
    let t = g.t;
    let mut e = col().kid(head(t, say!("Its bearings")));
    for (i, c) in g.told.carries.iter().enumerate() {
        let n = i as u32;
        let has = g.a.bearing_at(k, n);
        let (name, mood) = match has.and_then(|b| g.a.mach.told.get(&b)) { Some(b) => (b.2.is.clone(), if b.2.holds() == Some(false) { Mood::Bad } else { Mood::Good }), None => (say!("None yet"), Mood::Plain) };
        let say = say!("At {} mm: {} N across, {} N along, on ⌀{}", fmt(c[0], 1), duty::three(c[2]), duty::three(c[3]), fmt(c[4], 1));
        e = e.kid(row().margin(0.0, -9.0, 0.0, -9.0).pad(9.0, 3.5).gap(8.0).round(R2).click(act(move |a| a.mach_bearing(k, n))).cursor(app_ui::el::Cursor::Hand).hover(t.hover).kid(sign(t, mood)).kid(col().grow(1.0).kid(line(name, mid(), t.ink)).kid(para(say, small(), t.ink2))).kid(app_ui::el::icon("right", 15.0).ink(t.ink3)).id(("mach-ride", i)));
    }
    e.kid(btn(t, None, say!("Grooves for the rings that hold them"), Look::Quiet, act(|a| a.mach_rings())).margin(2.0, 0.0, 0.0, 0.0).tip(say!("Grooves for rings"), "", say!("Beside each bearing, for a ring as in DIN 471. Each groove weakens the shaft, and that is counted")))
}
/// The shaft from the side: what sits where, how much it bends along the way, and where it is weakest.
fn picture(t: T, d: &Drawn) -> El {
    let d = d.clone();
    col().kid(draw(move |b, n| {
        let r = n.r;
        let k = ((r.w - 12.0) / d.long.max(1e-6) as f32).min(42.0 / d.thick.max(1e-6) as f32);
        let (x0, y) = (r.x + (r.w - d.long as f32 * k) / 2.0, r.y + 30.0);
        let x = |v: f64| x0 + v as f32 * k;
        for (i, (a, q)) in d.stages.iter().enumerate() {
            let e = d.stages.get(i + 1).map_or(d.long, |s| s.0);
            let h = (*q as f32 * k).max(2.0);
            b.panel(rect(x(*a), y - h / 2.0, (e - a) as f32 * k, h), 1.0, t.well, 1.0, t.ink3);
        }
        // how much it bends, below
        let (y1, h) = (r.y + 62.0, 34.0);
        b.fill(rect(x0, y1, d.long as f32 * k, 1.0), 0.0, t.line);
        let steps = (d.long as f32 * k / 2.0).max(2.0) as usize;
        for i in 0..steps {
            let at = d.long * (i as f64 + 0.5) / steps as f64;
            let j = d.bends.partition_point(|p| p.0 < at).clamp(1, d.bends.len().max(2) - 1);
            let (Some(p), Some(q)) = (d.bends.get(j - 1), d.bends.get(j)) else { continue };
            let f = if q.0 > p.0 { ((at - p.0) / (q.0 - p.0)).clamp(0.0, 1.0) } else { 0.0 };
            let v = (p.1 + (q.1 - p.1) * f) as f32 * h;
            b.fill(rect(x(at) - 1.0, y1 + 1.0, 1.6, v.max(0.5)), 0.0, t.blue.fade(0.45));
        }
        for v in &d.holds { let c = x(*v); b.lines(&[pt(c - 5.0, y + 29.0), pt(c, y + 21.0), pt(c + 5.0, y + 29.0), pt(c - 5.0, y + 29.0)], 1.5, t.ink2); }
        for v in &d.loads { let c = x(*v); b.lines(&[pt(c, r.y), pt(c, r.y + 8.0)], 1.5, t.teal); b.lines(&[pt(c - 3.0, r.y + 5.0), pt(c, r.y + 9.0), pt(c + 3.0, r.y + 5.0)], 1.5, t.teal); }
        if let Some(w) = d.weak { let c = x(w); b.fill(rect(c - 0.75, r.y + 4.0, 1.5, 92.0), 0.0, t.orange); }
    }).h(100.0)).kid(para(say!("Triangles are its bearings, arrows what acts on it. Blue is how much it bends, orange where it is weakest."), small(), t.ink3).margin(2.0, 0.0, 6.0, 0.0))
}
fn picks(g: &Page<'_>, w: What) -> El {
    let t = g.t;
    let mut e = section(t, false).kid(head(t, match w { What::Shaft => say!("Instead of it"), What::Spring => say!("Of another wire"), What::Bolt => say!("Of each strength"), What::Bearing => say!("These hold, the smallest first") }));
    for (i, p) in g.told.picks.iter().enumerate() {
        let Pick { name, why, on, .. } = p.clone();
        let pick = p.clone();
        e = e.kid(row().margin(0.0, -9.0, 0.0, -9.0).pad(9.0, 3.5).gap(8.0).round(R2).cursor(app_ui::el::Cursor::Hand).click(act(move |a| a.mach_take(&pick))).hover(t.hover).press(t.press).kid(col().grow(1.0).kid(para(name, mid(), if on { t.blue_ink } else { t.ink })).kid(para(why, small(), t.ink2))).maybe(on.then(|| app_ui::el::icon("check", 17.0).ink(t.blue))).id(("mach-pick", i)));
    }
    e
}

// ---- what it has to do ----
fn sits(s: &Sits) -> (Said, Said) { match s { Sits::Bearing => (say!("Bearing"), say!("Carries the shaft. It is pressed on")), Sits::Keyed => (say!("Wheel with a key"), say!("A gear, a pulley or a fan. The groove for its key is made")), Sits::Pressed => (say!("Wheel pressed on"), say!("Holds by pressing, without a key")), Sits::End => (say!("End with a key"), say!("For a coupling or a crank at the end of the shaft")) } }
fn loads(g: &Page<'_>) -> El {
    let t = g.t;
    let ran = g.app.mach_ran();
    col().kid(row().wrap().gap(4.0).margin(6.0, 0.0, 0.0, 0.0)
        .kid(off(chip(t, Some("motor"), say!("Loads from Simulate"), act(|a| a.mach_loads())).id("mach-loads").tip(say!("Loads from Simulate"), "", if ran { say!("The most that pushed it in the last run") } else { say!("Let the assembly run with Simulate first") }), !ran)))
}
fn of_shaft(g: &Page<'_>, q: &AskShaft) -> Vec<El> {
    let t = g.t;
    let steel = stuff::find(&q.steel).map_or_else(|| Said::name("?"), |s| Said::known(s.name));
    let mut e = section(t, true).kid(head(t, say!("What it has to do"))).kid(g.n(say!("Speed, rpm"), "speed", 0))
        .kid(choose(t, say!("Steel"), "mach-steel", steel, stuff::ALL.iter().map(|s| (Said::known(s.name), say!("Breaks at {} N/mm², gives at {}", fmt(s.breaks, 0), fmt(s.yields, 0)), s.key == q.steel, shaft(move |q| q.steel = s.key.into()))).collect()))
        .kid(choose(t, say!("The twist"), "mach-swings", if q.swings < 0.25 { say!("Steady") } else if q.swings < 0.75 { say!("On and off") } else { say!("To and fro") }, [(0.0, say!("Steady"), say!("Runs for hours without a stop")), (0.5, say!("On and off"), say!("It is switched on and off often. The usual way to count")), (1.0, say!("To and fro"), say!("Turns left and right under load"))].into_iter().map(|(v, n, h)| (n, h, (q.swings - v).abs() < 0.25, shaft(move |q| q.swings = v))).collect()));
    e = g.more(e, || vec![
        g.tip(say!("Shocks"), "shock", 0, say!("1 for an electric motor that drives a fan, 1.25 for usual machines, 1.75 and more for presses and crushers")),
        g.tip(say!("Once in a while, ×"), "peak", 0, say!("The most that ever acts, such as when it starts, as so many times the load. It may not stay bent from that")),
        g.tip(say!("Safety"), "safe", 0, say!("1.2 where load and steel are known well, 1.5 as usual, 2 and more where somebody could get hurt")),
        g.tip(say!("Sags at most, 1/"), "sag", 0, say!("Of the way between its bearings. 1/3000 as usual, 1/5000 for machine tools")),
        g.tip(say!("Roughness Rz, µm"), "rough", 0, say!("Ground is 1.6 to 6.3, turned 10 to 40")),
        switch(t, say!("It turns under its loads"), q.turns, shaft(|q| q.turns = !q.turns)).tip(say!("It turns under its loads"), "", say!("Off for an axle that stands still, where the loads only come and go")),
    ]);
    let mut l = vec![e];
    let mut e = section(t, false).kid(head(t, say!("What sits on it, from left to right")));
    let mut order: Vec<usize> = (0..q.seats.len()).collect();
    order.sort_by(|a, b| q.seats[*a].at.total_cmp(&q.seats[*b].at));
    for i in order {
        let s = &q.seats[i];
        let open = g.p.seat == Some(i);
        let mut say = vec![say!("{} mm wide", fmt(s.wide, 1))];
        if s.across != 0.0 { say.push(say!("{} N across", duty::three(s.across))); }
        if s.along != 0.0 { say.push(say!("{} N along", duty::three(s.along))); }
        if s.twist != 0.0 { say.push(say!("{} Nm", duty::three(s.twist))); }
        if s.mass != 0.0 { say.push(say!("{} kg", fmt(s.mass, 2))); }
        if s.fixed { say.push(say!("holds it along")); }
        let mut r = col().margin(0.0, -9.0, 2.0, -9.0).pad(9.0, 2.0).round(R2).kid(row().min_h(38.0).gap(8.0).cursor(app_ui::el::Cursor::Hand).click(act(move |a| { if let Some(p) = a.mach_page() { p.seat = if open { None } else { Some(i) }; } a.dirty = true; })).kid(app_ui::el::icon(if open { "down" } else { "right" }, 14.0).ink(t.ink3)).kid(col().grow(1.0).kid(line(say!("{} at {} mm", sits(&s.sits).0, fmt(s.at, 1)), mid(), t.ink)).kid(para(Said::join(say, ", "), small(), t.ink2))).id(("mach-seat", i)));
        if open {
            let now = s.sits.clone();
            r = r.fill(t.well).kid(choose(t, say!("What"), "mach-sits", sits(&s.sits).0, [Sits::Bearing, Sits::Keyed, Sits::Pressed, Sits::End].into_iter().map(|k| { let (n, h) = sits(&k); (n, h, k == now, shaft(move |q| if let Some(s) = q.seats.get_mut(i) { s.sits = k.clone(); if k == Sits::Bearing { (s.across, s.along, s.twist) = (0.0, 0.0, 0.0); } })) }).collect()))
                .kid(g.n(say!("Middle, mm from the left"), "at", i)).kid(g.n(say!("Width, mm"), "wide", i));
            if s.sits == Sits::Bearing { r = r.kid(switch(t, say!("Holds the shaft along"), s.fixed, shaft(move |q| if let Some(s) = q.seats.get_mut(i) { s.fixed = !s.fixed; })).tip(say!("Holds the shaft along"), "", say!("One bearing holds it, the other one lets it grow when it gets warm"))); }
            else {
                r = r.kid(g.n(say!("Force across, N"), "across", i)).kid(g.tip(say!("In the direction, °"), "toward", i, say!("Around the shaft. What matters is how the directions of several forces differ")))
                    .kid(g.tip(say!("Push along, N"), "along", i, say!("To the right is above zero"))).kid(g.tip(say!("Torque, Nm"), "twist", i, say!("What goes in here. Below zero it goes out. Where you leave one place at 0, the rest goes out there by itself")))
                    .kid(g.n(say!("Mass, kg"), "mass", i));
            }
            r = r.kid(g.tip(say!("Exactly ⌀, mm"), "d", i, say!("0 lets it be found")));
            if q.seats.len() > 2 { r = r.kid(row().kid(link(t, say!("Take it away"), act(move |a| { if let Some(p) = a.mach_page() { p.seat = None; } a.mach_ask(|q| if let Asks::Shaft(q) = q && i < q.seats.len() { q.seats.remove(i); }); })))); }
        }
        e = e.kid(r);
    }
    let end = q.seats.iter().map(|s| s.at + s.wide / 2.0).fold(0.0, f64::max);
    let n = q.seats.len();
    let add = move |s: Sits| act(move |a| { let s = s.clone(); a.mach_ask(|q| if let Asks::Shaft(q) = q { q.seats.push(Seat { sits: s, at: end + 15.0, wide: 20.0, ..Seat::default() }); }); if let Some(p) = a.mach_page() { p.seat = Some(n); } });
    let mut r = row().wrap().gap(4.0).margin(4.0, 0.0, 0.0, 0.0).kid(chip(t, Some("plus"), say!("Add"), act(move |a| { let l = [Sits::Keyed, Sits::Pressed, Sits::End, Sits::Bearing].into_iter().map(|k| { let (n, h) = sits(&k); entry(None, n, add(k)).hint(h) }).collect(); a.open_menu(To::Key(key("mach-add")), Side::Below, l); })).id("mach-add"));
    if g.p.of.is_some() || !g.p.on.is_empty() { r = r.kid(chip(t, Some("asm"), say!("Read from the assembly"), act(|a| a.mach_read())).id("mach-read").tip(say!("Read from the assembly"), "", say!("Where everything that is fixed to this shaft sits, how wide it is and what it weighs"))); }
    l.push(e.kid(r).kid(loads(g)));
    l
}
/// The pieces of a shaft that is there, to change by hand.
fn stages(g: &Page<'_>) -> El {
    let t = g.t;
    let mut e = section(t, false).kid(head(t, say!("Its pieces, from left to right")));
    let Some(Thing::Bar(b, _)) = g.app.mach_is() else { return e };
    for i in 0..b.stages.len() { e = e.kid(row().min_h(32.0).gap(8.0).kid(line(Said::measure(format!("{}", i + 1)), body(), t.ink3).w(14.0)).kid(line(Said::name("⌀"), body(), t.ink2)).kid(g.app.anum(num("stage d", i), "panel")).kid(line(say!("long"), body(), t.ink2)).kid(g.app.anum(num("stage long", i), "panel"))); }
    e.kid(para(say!("Change them, and above you see whether it still holds."), small(), t.ink3).margin(2.0, 0.0, 4.0, 0.0))
}

/// Its name without "bearing", where that is clear.
fn short(r: &Rolls) -> Said { match r { Rolls::Deep => say!("Deep groove ball"), Rolls::Slanted => say!("Angular contact"), Rolls::Roller => say!("Cylindrical roller"), Rolls::Taper => say!("Tapered roller"), Rolls::Thrust => say!("Thrust ball") } }
fn of_bearing(g: &Page<'_>, q: &AskBearing) -> Vec<El> {
    let t = g.t;
    let kind = |r: &Rolls| match r { Rolls::Deep => say!("For most things. Quiet, fast and cheap"), Rolls::Slanted => say!("Takes much along the shaft one way. Two work together"), Rolls::Roller => say!("Takes much across, nothing along"), Rolls::Taper => say!("Takes much both ways. Two work together"), Rolls::Thrust => say!("Only along the shaft") };
    let mut e = section(t, true).kid(head(t, say!("What it has to do")))
        .kid(choose(t, say!("Kind"), "mach-rolls", short(&q.rolls), Rolls::ALL.iter().map(|r| { let k = r.clone(); (Said::known(duty::rolls_name(r)), kind(r), *r == q.rolls, bearing(move |q| q.rolls = k.clone())) }).collect()));
    let on = g.a.duty(q.shaft).and_then(|d| Some((q.shaft, g.a.name(app_doc::app_joint::CompId::new(*d.on.first()?)), g.a.mach.told.get(&q.shaft)?.2.carries.get(q.nth as usize).copied()?)));
    if let Some((k, name, c)) = on {
        let speed = if let Some(Asks::Shaft(s)) = g.a.duty(k).map(|d| &d.asks) { s.speed } else { 0.0 };
        e = e.kid(note(t, Mood::Plain, say!("It sits on {name}, and its loads come from there: {} N across, {} N along, {} rpm, on ⌀{}", duty::three(c[2]), duty::three(c[3]), duty::three(speed), fmt(c[4], 1)), vec![chip(t, Some("shaft"), say!("To the shaft"), act(move |a| a.open_duty(k))).id("mach-to-shaft"), chip(t, None, say!("Loads of its own"), bearing(|q| q.shaft = 0))]));
    } else {
        for (i, s) in q.stretches.iter().enumerate() {
            if q.stretches.len() > 1 { e = e.kid(row().min_h(30.0).gap(8.0).margin(6.0, 0.0, 0.0, 0.0).kid(line(say!("Stretch {}", i + 1), mid(), t.ink).grow(1.0)).kid(ib_small(t, "close", false, bearing(move |q| if q.stretches.len() > 1 && i < q.stretches.len() { q.stretches.remove(i); })))).kid(g.tip(say!("Share of the time"), "share", i, say!("Against the other stretches: 1 and 3 is a quarter and three quarters"))); }
            let _ = s;
            e = e.kid(g.n(say!("Speed, rpm"), "speed", i)).kid(g.n(say!("Force across, N"), "across", i)).kid(g.n(say!("Push along, N"), "along", i));
        }
        e = e.kid(row().margin(2.0, 0.0, 4.0, 0.0).kid(link(t, say!("Add a stretch with other loads"), bearing(|q| { let s = q.stretches.last().cloned().unwrap_or_default(); q.stretches.push(Stretch { ..s }); }))));
        e = e.kid(g.tip(say!("Shaft ⌀, mm"), "bore", 0, say!("0 when it does not matter")));
    }
    e = e.kid(g.tip(say!("Lasts, hours"), "hours", 0, say!("A tool by hand 1000, a machine for eight hours a day 20 000, one that never stops 50 000")));
    vec![g.more(e, || {
        let clean = |c: &Clean| match c { Clean::Very => (say!("Very clean"), say!("Sealed for life, fine filter")), Clean::Usual => (say!("Clean as usual"), say!("With seals or shields, greased")), Clean::Some => (say!("Some dirt"), say!("Open, no seals")), Clean::Bad => (say!("Dirty"), say!("Chips, dust or water get in")) };
        let c = clean(&q.clean);
        vec![
            g.tip(say!("Outside at most, mm"), "outer", 0, say!("0 when it does not matter")),
            g.tip(say!("Shocks"), "shock", 0, say!("1 to 1.2 for quiet machines, 1.2 to 1.5 as usual, up to 3 with blows")),
            g.tip(say!("So surely, %"), "sure", 0, say!("90 is how catalogues count: one of ten fails before. Up to 99.9")),
            g.n(say!("At rest across, N"), "worst", 0), g.n(say!("At rest along, N"), "worst", 1),
            choose(t, say!("How clean"), "mach-clean", c.0, [Clean::Very, Clean::Usual, Clean::Some, Clean::Bad].into_iter().map(|k| { let (n, h) = clean(&k); (n, h, k == q.clean, bearing(move |q| q.clean = k.clone())) }).collect()),
            switch(t, say!("Greased"), q.grease, bearing(|q| q.grease = !q.grease)),
            g.tip(say!("Oil at 40 °C, mm²/s"), "oil", 0, say!("Also the oil in the grease: 100 in most")), g.n(say!("Gets as warm as, °C"), "warm", 0),
            switch(t, say!("Count good oil in full"), q.believes, bearing(|q| q.believes = !q.believes)).tip(say!("Count good oil in full"), "", say!("With clean thick oil ISO 281 promises a far longer life. Off: that only counts when it makes the life shorter")),
        ]
    })]
}

fn of_bolt(g: &Page<'_>, q: &AskBolt) -> Vec<El> {
    let t = g.t;
    let on = g.p.of.is_some() || !g.p.on.is_empty();
    let mut e = section(t, true).kid(head(t, say!("What it has to do"))).kid(g.n(say!("How many"), "count", 0));
    if q.count > 1 { e = e.kid(g.n(say!("On a circle of ⌀, mm"), "circle", 0)); }
    e = e.kid(g.tip(say!("Pull at most, N"), "pull", 0, say!("On all of them together, in the direction of the bolts. Below zero it presses"))).kid(g.tip(say!("Pull at least, N"), "pull", 1, say!("When it goes up and down, the bolt has to last that for ever. The same as the most when it stands still")))
        .kid(g.tip(say!("Force across, N"), "shove", 0, say!("What shoves the parts on each other"))).kid(g.tip(say!("Torque, Nm"), "twist", 0, say!("Around the middle of the circle"))).kid(g.tip(say!("Tilts it, Nm"), "tilt", 0, say!("Pulls on one side and presses on the other")))
        .kid(loads(g));
    let strengths = || bolt::GRADES.iter().map(|k| (Said::name(k.name), say!("Gives at {} N/mm²", fmt(k.yields, 0)), k.name == q.grade, bolted(move |q| q.grade = k.name.into()))).collect::<Vec<_>>();
    e = e.kid(choose(t, say!("Strength"), "mach-grade", Said::name(q.grade.clone()), strengths()));
    if !on { e = e.kid(choose(t, say!("Head"), "mach-head", if q.hex { say!("Hexagon") } else { say!("Socket cap") }, vec![(say!("Socket cap"), Said::name("ISO 4762"), !q.hex, bolted(|q| q.hex = false)), (say!("Hexagon"), Said::name("ISO 4017"), q.hex, bolted(|q| q.hex = true))])); }
    let e = g.more(e, || vec![
        g.tip(say!("Tightening α_A"), "scatter", 0, say!("1.2 by angle or yield, 1.4 to 1.6 with a good torque wrench, 2.5 and more by feel")),
        g.tip(say!("Friction in the thread"), "rubs", 0, say!("And under the head. 0.08 with MoS₂, 0.12 oiled, 0.14 dry")),
        g.tip(say!("Friction of the parts"), "parts rub", 0, say!("0.1 oiled steel, 0.15 dry, 0.2 and more sandblasted")),
        g.tip(say!("Stays pressed, N"), "keep", 0, say!("In each, as for a seal")),
        g.tip(say!("Where the pull enters, n"), "enters", 0, say!("1 under the head, 0 in the gap, 0.5 when nobody knows")),
        g.n(say!("Roughness Rz, µm"), "rough", 0), g.n(say!("Bolt gets warmer, °C"), "hotter", 0), g.n(say!("Parts get warmer, °C"), "hotter", 1),
    ]);
    let stuffs = |k: &str, f: fn(&mut AskBolt, usize, &str), i: usize| bolt::PARTS.iter().map(|m| (Said::known(m.name), Said::default(), m.key == k, bolted(move |q| f(q, i, m.key)))).collect::<Vec<_>>();
    let name = |k: &str| bolt::part(k).map_or_else(|| Said::name("?"), |m| Said::known(m.name));
    let mut c = section(t, false).kid(head(t, say!("What it holds, from the head on")));
    const KEYS: [&str; 6] = ["mach-l0", "mach-l1", "mach-l2", "mach-l3", "mach-l4", "mach-l5"];
    for (i, s) in q.layers.iter().enumerate().take(6) {
        c = c.kid(row().min_h(34.0).gap(8.0).kid(line(Said::measure(format!("{}", i + 1)), body(), t.ink3).w(14.0)).kid(choose(t, Said::default(), KEYS[i], name(&s.of), stuffs(&s.of, |q, i, k| if let Some(l) = q.layers.get_mut(i) { l.of = k.into(); }, i)).grow(1.0)).maybe((q.layers.len() > 1).then(|| ib_small(t, "close", false, bolted(move |q| if i < q.layers.len() { q.layers.remove(i); })))))
            .kid(g.n(say!("Thickness, mm"), "thick", i).margin(0.0, 0.0, 0.0, 22.0)).kid(g.tip(say!("Width around it, mm"), "outer", i, say!("As far as it reaches around the bolt on its narrow side")).margin(0.0, 0.0, 0.0, 22.0));
    }
    if q.layers.len() < 6 { c = c.kid(row().margin(2.0, 0.0, 4.0, 0.0).kid(link(t, say!("Add a part"), bolted(|q| { let l = q.layers.last().cloned().unwrap_or_default(); q.layers.push(Clamped { ..l }); })))); }
    c = c.kid(switch(t, say!("With a nut"), q.nut, bolted(|q| q.nut = !q.nut)));
    if !q.nut { c = c.kid(choose(t, say!("Thread in"), "mach-into", name(&q.into), stuffs(&q.into, |q, _, k| q.into = k.into(), 0))); if !on { c = c.kid(g.tip(say!("Goes in by, mm"), "deep", 0, say!("0 for twice its width"))); } }
    vec![e, c]
}

fn of_spring(g: &Page<'_>, q: &AskSpring) -> Vec<El> {
    let t = g.t;
    let twist = q.winds == Winds::Twist;
    let set = |w: Winds| sprung(move |q| { if q.winds == w { return; } let was = q.winds == Winds::Twist; let is = w == Winds::Twist; q.winds = w.clone(); if is && !was { (q.low, q.high, q.travel) = (200.0, 1000.0, 60.0); } else if was && !is { (q.low, q.high, q.travel) = (10.0, 50.0, 10.0); } });
    let fixed = g.p.of.is_some() || !g.p.on.is_empty();
    let mut e = section(t, true);
    if !fixed { e = e.kid(seg_words(t, "mach-winds", [(Winds::Push, say!("To push")), (Winds::Pull, say!("To pull")), (Winds::Twist, say!("To twist"))].into_iter().map(|(w, n)| (None, n, q.winds == w, set(w))).collect()).margin(4.0, 0.0, 4.0, 0.0)); }
    e = e.kid(head(t, say!("What it has to do"))).kid(g.n(if twist { say!("Low torque, Nmm") } else { say!("Low force, N") }, "low", 0)).kid(g.n(if twist { say!("High torque, Nmm") } else { say!("High force, N") }, "high", 0))
        .kid(g.tip(if twist { say!("Turns between them, °") } else { say!("Way between them, mm") }, "travel", 0, say!("How far it moves from the low to the high force")))
        .kid(g.tip(say!("How often"), "often", 0, say!("Below 10 000 times it counts as standing still, from 10 million on as for ever")));
    let wire = match &*q.wire { "SL" | "SM" | "SH" => say!("Spring steel {}", Said::name(q.wire.clone())), k => spring::wire(k).map_or_else(|| Said::name("?"), |w| Said::known(w.name)) };
    e = e.kid(choose(t, say!("Wire"), "mach-wire", wire, spring::WIRES.iter().map(|w| (Said::known(w.name), Said::default(), w.key == q.wire, sprung(move |q| q.wire = w.key.into()))).collect()));
    let e = g.more(e, || {
        let mut l = vec![];
        if !twist { l.push(g.tip(say!("In a tube of ⌀, mm"), "tube", 0, say!("0 for none"))); }
        l.push(g.tip(say!("Over a rod of ⌀, mm"), "rod", 0, say!("0 for none")));
        match q.winds {
            Winds::Push => {
                l.push(g.tip(say!("Long under the high force, mm"), "length", 0, say!("0 when it does not matter")));
                let end = |e: &Ends| match e { Ends::Ground => (say!("Flat and ground"), say!("Stands straight. The usual")), Ends::Closed => (say!("Flat"), say!("For thin wire, cheaper")), Ends::Open => (say!("Open"), say!("Stands on one point")) };
                l.push(choose(t, say!("Ends"), "mach-ends", end(&q.ends).0, [Ends::Ground, Ends::Closed, Ends::Open].into_iter().map(|k| { let (n, h) = end(&k); (n, h, k == q.ends, sprung(move |q| q.ends = k.clone())) }).collect()));
                let stand = [(0.0, say!("Led"), say!("A rod or a tube keeps it straight")), (0.5, say!("On two flat faces"), say!("The usual")), (0.7, say!("One end on a pivot"), Said::default()), (1.0, say!("Both ends on pivots"), Said::default())];
                let now = stand.iter().min_by(|a, b| (a.0 - q.stands).abs().total_cmp(&(b.0 - q.stands).abs())).map_or_else(Said::default, |s| s.1.clone());
                l.push(choose(t, say!("Stands"), "mach-stands", now.clone(), stand.into_iter().map(|(v, n, h)| { let on = n == now; (n, h, on, sprung(move |q| q.stands = v)) }).collect()));
            }
            Winds::Twist => l.extend([g.n(say!("First leg, mm"), "legs", 0), g.n(say!("Second leg, mm"), "legs", 1)]),
            Winds::Pull => {}
        }
        l.push(switch(t, say!("Shot peened"), q.peened, sprung(|q| q.peened = !q.peened)).tip(say!("Shot peened"), "", say!("Small balls are shot at the wire. It lasts longer under swinging loads")));
        l
    });
    vec![e]
}

/// What the panel of a component says about what it has to do. None where there is nothing to say.
pub fn of_comp(t: T, a: &Asm, c: app_doc::app_joint::CompId, is: Thing) -> Option<El> {
    if let Some(k) = a.duty_of(c, None) {
        let told = &a.mach.told.get(&k)?.2;
        let w = What::of(&a.duty(k)?.asks);
        let (m, say) = match told.holds() { Some(false) => (Mood::Bad, say!("Too weak. {}", told.worst().unwrap_or_default())), Some(true) => (Mood::Good, say!("By the sums it does what you ask")), None => return None };
        return Some(section(t, true).kid(note(t, m, say, vec![chip(t, Some(w.icon()), say!("Look at it"), act(move |a| a.open_duty(k))).id("mach-look")])));
    }
    let w = match is { Thing::Bar(..) => What::Shaft, Thing::Coil(..) => What::Spring, Thing::Norm(n, _) if Rolls::of(&n.of).is_some() => What::Bearing, Thing::Norm(n, _) if super::machines::BOLTS.contains(&&*n.of) => What::Bolt, _ => return None };
    Some(section(t, true).kid(btn(t, Some(w.icon()), say!("Does it hold?"), Look::Plain, act(move |a| a.open_mach(w))).id("mach-does").tip(say!("Does it hold?"), "", say!("Say what it has to do, and see whether it is strong enough"))))
}
/// A line for each that is too weak, among the checks of the whole assembly.
pub fn checks(t: T, a: &Asm, mut e: El) -> El {
    let mut good = 0;
    for (k, d) in &a.doc.duties {
        let Some(told) = a.mach.told.get(k) else { continue };
        let Some(c) = d.on.first() else { continue };
        let k = *k;
        match told.2.holds() { Some(false) => e = e.kid(check(t, Mood::Bad, say!("{} is too weak. {}", a.name(app_doc::app_joint::CompId::new(*c)), told.2.worst().unwrap_or_default()), Some(link(t, say!("Look at it"), act(move |a| a.open_duty(k)))))), Some(true) => good += 1, None => {} }
    }
    if good > 0 { e = e.kid(check(t, Mood::Good, say!("{good} machine part does what is asked of it|{good} machine parts do what is asked of them"), None)); }
    e
}
/// What is under the bar at the bottom while the page is open.
pub fn hint(a: &Asm) -> Option<Said> { a.mach.page.as_ref().map(|p| if p.of.is_some() { say!("Change a number, and see whether it still holds. **Esc** when done") } else { say!("Say what it has to do. **Esc** to leave") }) }

// ---- as a step of a part ----
/// The card of a shaft in a part: its pieces, and what is cut into it.
pub fn bar_fields(v: &V<'_>, b: &app_doc::machine::Bar, bore: El) -> El {
    use super::machines::PIECES;
    use crate::num::{How, N};
    use app_doc::Does;
    let t = v.t;
    let own = |k: &'static str| v.a.num(N::Own(k), "tool", How::Plain);
    let bar = |f: fn(&mut app_doc::machine::Bar, usize), i: usize| crate::view::tool::set(move |d| if let Does::Shaft(b) = d { f(b, i); });
    let mut e = section(t, true).kid(head(t, say!("Its pieces, from left to right")));
    for (i, k) in PIECES.iter().enumerate().take(b.stages.len()) {
        e = e.kid(row().min_h(32.0).gap(7.0).kid(line(Said::measure(format!("{}", i + 1)), body(), t.ink3).w(14.0)).kid(line(Said::name("⌀"), body(), t.ink2)).kid(own(k[0])).kid(line(say!("long"), body(), t.ink2)).kid(own(k[1])).maybe((b.stages.len() > 1).then(|| ib_small(t, "close", false, bar(|b, i| { let at: f64 = b.stages[..i].iter().map(|s| s.long).sum(); let long = b.stages.remove(i).long; b.slots.retain(|s| s.at < at || s.at > at + long); b.grooves.retain(|s| s.at < at || s.at > at + long); for s in &mut b.slots { if s.at > at { s.at -= long; } } for s in &mut b.grooves { if s.at > at { s.at -= long; } } }, i)).tip(say!("Take it away"), "", ""))));
        let step = b.stages.get(i + 1).is_some_and(|n| (n.d - b.stages[i].d).abs() > 1e-9);
        if step { e = e.kid(row().min_h(28.0).gap(7.0).margin(0.0, 0.0, 0.0, 21.0).kid(line(say!("Radius at the step"), small(), t.ink3)).kid(own(k[2]))); }
    }
    if b.stages.len() < PIECES.len() { e = e.kid(row().margin(3.0, 0.0, 3.0, 0.0).kid(link(t, say!("Add a piece"), bar(|b, _| { let s = b.stages.last().cloned().unwrap_or_default(); b.stages.push(s); }, 0)))); }
    for (i, s) in b.slots.iter().enumerate() { e = e.kid(row().min_h(30.0).gap(8.0).kid(line(say!("Groove for a key, {} × {} at {} mm", fmt(s.wide, 1), fmt(s.long, 1), fmt(s.at, 1)), body(), t.ink).grow(1.0)).kid(ib_small(t, "close", false, bar(|b, i| { b.slots.remove(i); }, i)))); }
    for (i, s) in b.grooves.iter().enumerate() { e = e.kid(row().min_h(30.0).gap(8.0).kid(line(say!("Groove for a ring, {} wide at {} mm", fmt(s.wide, 2), fmt(s.at, 1)), body(), t.ink).grow(1.0)).kid(ib_small(t, "close", false, bar(|b, i| { b.grooves.remove(i); }, i)))); }
    e.kid(kv(t, say!("Bevel at its ends"), own("bar bevel"))).kid(bore).kid(asks(t, What::Shaft))
}
fn asks(t: T, w: What) -> El { btn(t, Some(w.icon()), say!("Does it hold?"), Look::Plain, act(move |a| { a.leave_tool(true); a.open_mach(w); })).id("mach-does").margin(8.0, 0.0, 4.0, 0.0).tip(say!("Does it hold?"), "", say!("Say in an assembly what it has to do, and see whether it is strong enough")) }
pub fn coil_fields(t: T, c: &app_doc::machine::Coil, num: &dyn Fn(&'static str) -> El) -> El {
    use app_doc::Does;
    let coil = |f: fn(&mut app_doc::machine::Coil)| crate::view::tool::set(move |d| if let Does::Spring(c) = d { f(c); });
    let mut e = section(t, true).kid(seg(t, "coil-winds", true, vec![(None, say!("To push"), c.winds == Winds::Push, coil(|c| c.winds = Winds::Push)), (None, say!("To pull"), c.winds == Winds::Pull, coil(|c| c.winds = Winds::Pull)), (None, say!("To twist"), c.winds == Winds::Twist, coil(|c| c.winds = Winds::Twist))]).margin(8.0, 0.0, 4.0, 0.0)).kid(num("wire")).kid(num("middle")).kid(num("turns"));
    if c.winds == Winds::Push {
        e = e.kid(num("free"));
        e = e.kid(label(t, say!("Ends"))).kid(seg(t, "coil-ends", true, vec![(None, say!("Ground"), c.ends == Ends::Ground, coil(|c| c.ends = Ends::Ground)), (None, say!("Flat"), c.ends == Ends::Closed, coil(|c| c.ends = Ends::Closed)), (None, say!("Open"), c.ends == Ends::Open, coil(|c| c.ends = Ends::Open))]));
    }
    e.kid(num("moved")).kid(switch(t, say!("Wound to the left"), c.left, coil(|c| c.left = !c.left))).kid(asks(t, What::Spring))
}
