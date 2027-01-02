//! Air and water on the page of `trial.rs`: the question on the left, the answer on the right, the openings and the scale on the stage.
use super::V;
use super::marks::{Ink, Mark, Plate, Stroke, Word};
use super::right::{frame, title};
use super::trial::{choose, done, faces_part, heading, little, n, num, page, ramp, thing, warm_icon, warm_name};
use crate::air::{FANS, Show, amount, chip_name, chips, missing, pascal, rows, share, speed, trust, verdict};
use crate::app::*;
use crate::going::line_of;
use crate::kit::*;
use crate::num::How;
use crate::theme::*;
use crate::trial::{Add, Mood as Say, Page, about3, degrees};
use crate::work::{Work, vec};
use app_doc::trial::{Chip, Does, Finely, Fluid, Mouth, Place, Trial, Warmth, Way};
use app_trial::{Lack, unit_of};
use ecad_say::{Said, say};
use app_ui::el::{Cursor, Put, Side, To, col, draw, icon, row, text};
use app_ui::geom::{pt, rect};

fn mouth_about(m: &Mouth) -> (&'static str, Said) { let a = match m.does { Does::In => Add::In, Does::Out => Add::Out, Does::Fan => Add::Fan }.about(); (a.0, a.1) }
fn plus(t: T, id: &'static str, tip: impl ecad_say::Say, does: Act) -> El { ib_small(t, "plus", false, does).id(id).tip(tip, "", "") }
/// Where the wind goes to, in words of where it comes from.
fn from(w: [f64; 2]) -> Said {
    let d = vec(Way::To(w).dir([0.0; 3]));
    let l = [(say!("From the left"), [1.0, 0.0, 0.0]), (say!("From the right"), [-1.0, 0.0, 0.0]), (say!("From the front"), [0.0, 1.0, 0.0]), (say!("From behind"), [0.0, -1.0, 0.0]), (say!("From above"), [0.0, 0.0, -1.0]), (say!("From below"), [0.0, 0.0, 1.0])];
    let (name, k) = l.into_iter().map(|q| (q.0, vec(q.1).dot(d))).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((Said::default(), 1.0));
    let off = k.clamp(-1.0, 1.0).acos().to_degrees();
    if off < 0.5 { name } else { say!("{name}, {}° off", fmt(off, 0)) }
}
impl App {
    fn flow_way_menu(&mut self) {
        let to = |name: Said, w: [f64; 2]| entry(None, name, act(move |a| { a.trial_set(|t| t.flow.way = w); }));
        let l = vec![to(say!("From the left"), [0.0, 0.0]), to(say!("From the right"), [180.0, 0.0]), to(say!("From the front"), [90.0, 0.0]), to(say!("From behind"), [-90.0, 0.0]), to(say!("From above"), [0.0, -90.0]), to(say!("From below"), [0.0, 90.0])];
        self.open_menu(To::Key(app_ui::el::key("flow-way")), Side::BelowEnd, l);
    }
    /// What can get warm: the parts of the boards, and any face.
    pub fn flow_heat_menu(&mut self, k: u64) {
        let Some(w) = self.work() else { return };
        let mut l = vec![entry(Some("sun"), say!("A face of the case"), act(|a| a.trial_add(Add::Heats)))];
        for b in crate::air::boards(w) {
            l.push(divider());
            for t in chips(&b.board).into_iter().take(12) { let (s, no) = (b.step, t.no); l.push(entry(Some("cpu"), Said::name(t.id.clone()), act(move |a| a.flow_chip(s, no))).value(Said::known(t.name.clone()))); }
        }
        if l.len() == 1 { self.trial_add(Add::Heats); return; }
        self.open_menu(To::Key(k), Side::BelowEnd, l);
    }
    fn fan_menu(&mut self, id: u32) {
        let l = FANS.iter().map(|f| { let (s, p) = (f.1, f.2); entry(Some("fan"), Said::measure(f.0), act(move |a| { a.trial_set(|t| if let Some(m) = t.mouth_mut(id) { (m.size, m.push) = (s, p); }); })).value(say!("{} m³/h, {} Pa", fmt(s, 0), fmt(p, 0))) }).collect();
        self.open_menu(To::Key(app_ui::el::key("fan-size")), Side::BelowEnd, l);
    }
}

fn chip_row(v: &V<'_>, w: &Work, c: &Chip) -> El {
    let t = v.t;
    let id = c.id;
    let on = v.a.test().is_some_and(|p| p.pick == Some(id));
    let (name, what) = chip_name(w, c).unwrap_or((say!("Gone"), say!("The board no longer has it")));
    let e = row().id(("thing", id)).min_h(46.0).margin(0.0, -8.0, 0.0, -8.0).pad(8.0, 4.0).gap(9.0).round(R2).cursor(Cursor::Hand).click(act(move |a| a.trial_look(Some(id))))
        .kid(icon("cpu", 20.0).ink(t.orange)).kid(col().grow(1.0).kid(line(name, mid(), if on { t.blue_ink } else { t.ink })).kid(line(what, small(), t.ink3)))
        .kid(row().gap(4.0).kid(v.a.num(n(id, "size"), "list", How::Plain)).kid(text("W", small()).ink(t.ink3)));
    if on { e.fill(t.blue_soft) } else { e.hover(t.hover).press(t.press) }
}

// ---- left: the question ----
/// Everything below the choice between strength, heat and air.
pub fn left(v: &V<'_>, e: El) -> El {
    let t = v.t;
    let Some((_, tr, w)) = page(v.a) else { return e };
    let f = &tr.flow;
    let (place, air) = (f.place, f.fluid == Fluid::Air);
    let mut s = section(t, false).kid(heading(t, say!("Where it goes"), None)).kid(choose(t, "flow-place", &[(Place::Around, say!("Around it")), (Place::Through, say!("Through it")), (Place::Case, say!("In a case"))], place, |t, k| t.flow.place = k))
        .kid(little(t, match place { Place::Around => say!("It stands in the wind, or moves through still air or water."), Place::Through => say!("A pipe, a duct, a valve: in at one hole, out at another."), Place::Case => say!("Something in it gets warm. A fan blows, or warm air rises out of the slits.") }).margin(6.0, 0.0, 8.0, 0.0))
        .kid(choose(t, "fluid", &[(Fluid::Air, say!("Air")), (Fluid::Water, say!("Water"))], f.fluid, |t, k| t.flow.fluid = k));
    if place == Place::Around {
        s = s.kid(num(v, say!("Speed"), n(0, "flow speed"), "m/s").margin(6.0, 0.0, 0.0, 0.0)).kid(little(t, say!("{} km/h", fmt(about3(f.speed * 3.6), 1))))
            .kid(select(t, "flow-way", None, from(f.way), 32.0, |a, _| a.flow_way_menu()).margin(8.0, 0.0, 0.0, 0.0)).kid(num(v, say!("Turned"), n(0, "flow turn"), "").margin(6.0, 0.0, 0.0, 0.0)).kid(num(v, say!("Tilted up"), n(0, "flow tilt"), ""));
    }
    let mut e = e.kid(s);
    let list = |k: &[Does]| f.mouths.iter().filter(|m| k.contains(&m.does)).collect::<Vec<_>>();
    let some = |m: &Mouth| { let (ic, name) = mouth_about(m); thing(v, w, m.id, ic, t.blue, name, &m.faces, m.does != Does::Out) };
    match place {
        Place::Around => {}
        Place::Through => for (k, add, name, id, none) in [(Does::In, Add::In, say!("Comes in at"), "add-in", say!("Nothing yet. Pick the hole it comes in through.")), (Does::Out, Add::Out, say!("Gets out at"), "add-out", say!("Nothing yet. Pick the hole it leaves through."))] {
            let l = list(&[k]);
            let mut s = section(t, false).kid(heading(t, name, Some(plus(t, id, say!("Add an opening"), act(move |a| a.trial_add(add))))));
            if l.is_empty() { s = s.kid(little(t, none)); }
            for m in l { s = s.kid(some(m)); }
            e = e.kid(s);
        },
        Place::Case => {
            let l = list(&[Does::Fan]);
            let mut s = section(t, false).kid(heading(t, say!("Fans"), Some(plus(t, "add-fan", say!("Add a fan"), act(|a| a.trial_add(Add::Fan))))));
            if l.is_empty() { s = s.kid(little(t, say!("None. Warm air rises by itself and leaves through what is open at the top."))); }
            for m in l { s = s.kid(some(m)); }
            e = e.kid(s);
        }
    }
    let mut s = section(t, false).kid(heading(t, if place == Place::Case { say!("Gets warm") } else { say!("Is warm") }, Some(plus(t, "add-warm", say!("Add something warm"), act(|a| a.flow_heat_menu(app_ui::el::key("add-warm")))))));
    if tr.warms.iter().all(|h| h.kind == Warmth::Covered) && f.chips.is_empty() { s = s.kid(little(t, if place == Place::Case { say!("Nothing yet. Pick a part of the board, or a face.") } else { say!("Nothing. Add it to see how well it is cooled.") })); }
    for c in &f.chips { s = s.kid(chip_row(v, w, c)); }
    for h in tr.warms.iter().filter(|h| h.kind != Warmth::Covered) { s = s.kid(thing(v, w, h.id, warm_icon(h), t.orange, warm_name(h), &h.faces, true)); }
    e = e.kid(s.kid(num(v, if air { say!("The air is") } else { say!("The water is") }, n(0, "air"), "°C")));
    let fine = section(t, false).kid(heading(t, say!("How finely"), None)).kid(choose(t, "finely", &[(Finely::Quick, say!("Quick")), (Finely::Good, say!("Good")), (Finely::Best, say!("Best"))], tr.finely, |t, k| t.finely = k)).kid(little(t, match tr.finely { Finely::Quick => say!("In half a minute"), Finely::Good => say!("In a minute or two"), Finely::Best => say!("In several minutes") }).margin(6.0, 0.0, 0.0, 0.0));
    e.kid(fine)
}

// ---- right: the answer, or what is in hand ----
pub fn mouth_card(v: &V<'_>, p: &Page, tr: &Trial, w: &Work, m: &Mouth) -> El {
    let t = v.t;
    let (id, f) = (m.id, tr.flow.fluid);
    let (ic, name) = mouth_about(m);
    let mut l = vec![title(t, Some(ic), name, None)];
    if m.does != Does::Out {
        let mut s = section(t, true).kid(row().min_h(44.0).gap(6.0).kid(v.a.num(n(id, "size"), "panel", How::Big)).kid(text(unit_of(f), size(18.0)).ink(t.ink2)));
        if m.does == Does::Fan {
            let inward = m.inward;
            s = s.kid(little(t, say!("So much it moves with nothing in its way. Both numbers stand in its data sheet."))).kid(num(v, say!("Most pressure"), n(id, "push"), ecad_say::code("Pa")).margin(6.0, 0.0, 0.0, 0.0)).kid(little(t, say!("1 mm of water is 10 Pa. 0 means that it always moves as much.")))
                .kid(select(t, "fan-size", None, FANS.iter().find(|q| q.1 == m.size && q.2 == m.push).map_or(say!("Take a usual size"), |q| Said::measure(q.0)), 32.0, move |a, _| a.fan_menu(id)).margin(10.0, 0.0, 8.0, 0.0))
                .kid(seg(t, "fan-way", true, [(say!("Blows out"), false), (say!("Blows in"), true)].into_iter().map(|(n, k)| (None, n, inward == k, act(move |a| { a.trial_set(|t| if let Some(m) = t.mouth_mut(id) { m.inward = k; }); }))).collect()));
        } else { s = s.kid(little(t, match f { Fluid::Air => say!("1 m³/h is 17 litres in a minute. A hair dryer blows 60."), Fluid::Water => say!("A kitchen tap gives about 6.") })); }
        l.push(s);
    }
    l.push(faces_part(v, p, w, id, &m.faces).line_top(t.line2));
    if let Some((a, _, true)) = &p.on && let Some(x) = a.flowed.as_ref().and_then(|q| q.mouths.iter().find(|x| x.0 == id)) {
        l.push(section(t, false).kid(kv(t, if m.does == Does::Fan { say!("It moves") } else { say!("Goes through") }, value(t, amount(x.1, f)))).kid(kv(t, if m.does == Does::Fan { say!("It pushes against") } else { say!("Pressure there") }, value(t, pascal(x.2)))).maybe(x.3.map(|c| kv(t, say!("Warm there"), value(t, degrees(c))))));
    }
    frame(t, "trial-mouth", l, done(t, id))
}
pub fn chip_card(v: &V<'_>, p: &Page, w: &Work, c: &Chip) -> El {
    let t = v.t;
    let (name, what) = chip_name(w, c).unwrap_or((say!("Gone"), say!("The board no longer has it. Take it away.")));
    let mut l = vec![title(t, Some("cpu"), name, Some(para(what, body(), t.ink2))),
        section(t, true).kid(row().min_h(44.0).gap(6.0).kid(v.a.num(n(c.id, "size"), "panel", How::Big)).kid(text("W", size(18.0)).ink(t.ink2))).kid(little(t, say!("So much of its power turns into heat. Without a number in the data sheet: what it takes in, volts times amperes, minus what it passes on.")))];
    if let Some((a, _, true)) = &p.on && let Some(x) = a.flowed.as_ref().and_then(|q| q.chips.iter().find(|x| x.0 == c.id)) { l.push(section(t, false).kid(kv(t, say!("Gets"), value(t, say!("{} warm", degrees(x.1)))))); }
    frame(t, "trial-chip", l, done(t, c.id))
}
pub fn answer_card(v: &V<'_>, p: &Page, tr: &Trial) -> El {
    let (a, t) = (v.a, v.t);
    let working = |head: Said, say: Said| vec![title(t, None, head, Some(para(say, body(), t.ink2)))];
    let Some(q) = p.question() else { return frame(t, "trial", working(say!("Working it out"), say!("The first answer is here in a moment.")), None) };
    if let Some(l) = p.lack_of(q) {
        let (head, say, way) = missing(&l, tr.flow.place).unwrap_or_else(|| crate::trial::missing(q, &l));
        let mut e = section(t, true);
        if let Some((name, k)) = way { e = e.kid(btn(t, Some(k.about().0), name, Look::Main, act(move |a| a.trial_add(k)))); }
        if matches!(l, Lack::Still) && tr.flow.place == Place::Case { e = e.kid(btn(t, Some("sun"), say!("Say what gets warm"), Look::Plain, act(|a| a.flow_heat_menu(app_ui::el::key("say-warm")))).id("say-warm").margin(8.0, 0.0, 0.0, 0.0)); }
        if matches!(l, Lack::Unmade) { e = e.kid(btn(t, None, say!("Choose a material"), Look::Main, act(|a| a.open_stock(vec![])))); }
        if matches!(l, Lack::Blocked | Lack::Unsure) && tr.finely != Finely::Best { e = e.kid(btn(t, None, say!("Try it finer"), Look::Main, act(|a| { a.trial_set(|t| t.finely = if t.finely == Finely::Quick { Finely::Good } else { Finely::Best }); }))); }
        return frame(t, "trial", vec![title(t, None, head, Some(para(say, body(), t.ink2))), e], None);
    }
    let bar = p.share().filter(|_| p.on.as_ref().is_none_or(|o| !o.2 || o.0.rough)).map(|s| line_of(a, t, Some(s), true).h(3.0));
    let Some((ans, f)) = p.answer_to(q).and_then(|a| Some((a, a.flowed.as_ref()?))) else { let mut l = working(say!("Working it out"), if p.on.is_some() { say!("The picture still shows the answer before.") } else { say!("The first answer is here in a few seconds.") }); l.push(section(t, true).maybe(bar)); return frame(t, "trial", l, None) };
    let say = verdict(q, ans, f);
    let ink = match say.mood { Say::None => t.ink, Say::Good => t.green, Say::Warn => t.amber, Say::Bad => t.red };
    let top = col().pads(8.0, 16.0, 12.0, 16.0).gap(3.0).kid(para(say.head.clone(), size(21.0).weight(650), ink)).kid(para(say.text.clone(), body(), t.ink)).maybe((!ans.rough).then(|| para(say!("Up to {} more or less.", share(f.unsure)), body(), t.ink2))).kid(bar.unwrap_or_else(|| row().h(3.0)).margin(6.0, 0.0, 0.0, 0.0));
    let mut l = vec![top, section(t, true).kids(rows(q, f).into_iter().map(|(k, s)| row().min_h(30.0).gap(10.0).justify(Put::Between).kid(para(k, body(), t.ink2).shrink(1.0)).kid(value(t, s).shrink(0.0))))];
    if matches!(say.mood, Say::Bad | Say::Warn) {
        let mut e = section(t, false).kid(heading(t, say!("What helps"), None));
        if tr.flow.place == Place::Case {
            if tr.flow.mouths.iter().all(|m| m.does != Does::Fan) { e = e.kid(action(t, "fan", say!("Add a fan"), "", act(|a| a.trial_add(Add::Fan)))); }
            if let Some(id) = a.work().and_then(|w| w.cases().next()).map(|c| c.0) { e = e.kid(action(t, "case", say!("Slits and a place for a fan"), "", act(move |a| { a.close_trial(); a.edit_step(id); }))); }
            e = e.kid(little(t, say!("Let the way from the slits to the fan lead over the hottest part. Slits at the top let warm air out by itself.")));
        } else { e = e.kid(little(t, say!("More surface helps most: fins that stand along the flow."))); }
        l.push(e);
    }
    if f.drag.is_some() { l.push(section(t, false).kid(heading(t, say!("What makes it less"), None)).kid(little(t, say!("Round the front and, more than that, let the back get slimmer slowly. Twice the speed is four times the push.")))); }
    l.push(section(t, false).kid(heading(t, say!("How far to trust it"), None)).kids(trust(q, ans, f).into_iter().map(|s| little(t, s).margin(0.0, 0.0, 6.0, 0.0))));
    frame(t, "trial", l, f.warmest.map(|_| row().kid(btn_key(t, say!("Show the warmest spot"), "W", act(|a| a.trial_weakest())).grow(1.0))))
}

// ---- the stage ----
/// Arrows at the openings or for the wind, and words at what is warm.
pub fn over(plate: &mut Plate, p: &Page, tr: &Trial, w: &Work, list: &mut Vec<Mark>, t: T) {
    let e = w.eye();
    let mut arrow = |a: kern_math::Vec3, b: kern_math::Vec3, wide: f32, c: app_ui::geom::Color| {
        let (x, y) = (w.seen_at(a), w.seen_at(b));
        // straight at the eye there is no line to see
        if (y - x).len() < 9.0 { plate.inks.push(Ink::Dot(y, 7.0, c)); return; }
        let u = (y - x).unit();
        let head = wide * 3.6;
        plate.inks.push(Ink::Line(Stroke { pts: vec![x, y - u * (head * 0.7)], w: wide, c, dash: None }));
        let side = u.side() * (head * 0.55);
        plate.inks.push(Ink::Tip(y, y - u * head + side, y - u * head - side, c));
    };
    let ink = |id: u32| if p.pick == Some(id) { t.blue } else { t.blue_ink };
    if tr.flow.place == Place::Around {
        let b = w.bounds();
        let d = vec(Way::To(tr.flow.way).dir([0.0; 3]));
        let c = b.center();
        let s = b.size();
        let half = 0.5 * ((s.x * d.x).abs() + (s.y * d.y).abs() + (s.z * d.z).abs());
        let m = e.pixel(c);
        let to = c - d * (half + 46.0 * m);
        arrow(to - d * (70.0 * m), to, 5.0, t.blue_ink);
        list.push(Mark::Label { p: to - d * (70.0 * m), d: pt(-20.0, -30.0), words: vec![Word::Told(n(0, "flow speed"), speed)], cut: true });
    } else {
        for m in tr.flow.mouths.iter().filter(|m| (m.does == Does::Fan) == (tr.flow.place == Place::Case)) {
            let Some((_, l)) = p.way(m.id) else { continue };
            for (i, (at, d)) in l.iter().enumerate() {
                let k = e.pixel(*at);
                let inn = m.does == Does::In || m.does == Does::Fan && m.inward;
                let (a, b) = if inn { (*at - *d * (64.0 * k), *at - *d * (6.0 * k)) } else { (*at + *d * (6.0 * k), *at + *d * (64.0 * k)) };
                arrow(a, b, if l.len() > 2 { 3.0 } else { 5.0 }, ink(m.id));
                if i == 0 && m.does != Does::Out { let f = tr.flow.fluid; list.push(Mark::Label { p: if inn { a } else { b }, d: pt(26.0, -26.0), words: vec![Word::Told(n(m.id, "size"), if f == Fluid::Air { |v| say!("{} m³/h", fmt(v, 2)) } else { |v| say!("{} l/min", fmt(v, 2)) })], cut: true }); }
            }
        }
    }
    let now = p.on.as_ref().filter(|o| o.2).and_then(|o| o.0.flowed.as_ref());
    for c in &tr.flow.chips {
        let Some((_, f)) = w.fit_of(c.step) else { continue };
        let Some(th) = w.case_of(c.step).and_then(|q| q.board.thing(c.no)) else { continue };
        let [x, y] = th.middle();
        let at = vec([f.off[0] + x, f.off[1] + y, f.top + th.high()]);
        let say = now.and_then(|f| f.chips.iter().find(|q| q.0 == c.id)).map_or_else(|| say!("{}  {} W", th.id, fmt(c.size, 2)), |q| say!("{}  {}", th.id, degrees(q.1)));
        list.push(Mark::Label { p: at, d: pt(-34.0, -44.0), words: vec![Word::Say(say)], cut: false });
    }
    for h in tr.warms.iter().filter(|h| h.kind != Warmth::Covered) { if let Some(s) = p.seat(h.id) { list.push(Mark::Label { p: vec(s.on), d: pt(-34.0, -40.0), words: vec![Word::Told(n(h.id, "size"), if h.kind == Warmth::Heats { |v| say!("{} W", fmt(v, 2)) } else { |v| say!("{} °C", fmt(v, 1)) })], cut: true }); } }
    // the place where it leaks
    if let Some(Lack::Leaks(q)) = p.question().and_then(|q| p.lack_of(q)) { plate.inks.push(Ink::Dot(w.seen_at(vec(q)), 8.0, t.red)); list.push(Mark::Label { p: vec(q), d: pt(34.0, -40.0), words: vec![Word::Say(say!("Open here"))], cut: false }); }
}
/// The scale of the colours, and what they stand for.
pub fn foot(v: &V<'_>, plate: &mut Plate, p: &Page) {
    let t = v.t;
    let Some((ans, _, fresh)) = &p.on else { return };
    let Some(f) = &ans.flowed else { return };
    let room = plate.room;
    let wide = 300f32.min(room.w - 40.0);
    let (lo, hi) = p.flow_span(f);
    let show = if p.show == Show::Warmth && f.skins.is_none() { Show::Pressure } else { p.show };
    let mut l = vec![(Show::Speed, say!("Speed")), (Show::Pressure, say!("Pressure"))];
    if f.skins.is_some() { l.push((Show::Warmth, say!("Warmth"))); }
    let pick = seg_words(t, "flow-show", l.into_iter().map(|(k, n)| (None, n, k == show, act(move |a| a.flow_show(k)))).collect()).w(wide);
    let less = if show == Show::Speed { crate::air::PALE } else { 0.0 };
    let bar = draw(move |b, n| { let r = n.r; let m = 60; for i in 0..m { b.part(rect(r.x + r.w * i as f32 / m as f32, r.y + 5.0, r.w / m as f32 + 0.5, 9.0), 0.0, 0, ramp(((i as f32 + 0.5) / m as f32 + less) / (1.0 + less))); } }).size(wide, 18.0);
    let under = row().w(wide).kid(text(p.flow_says(f, lo), small().even()).ink(t.ink2)).kid(gap()).kid(text(p.flow_says(f, hi), small().even()).ink(t.ink2));
    let high = 96.0;
    let mut e = col().gap(2.0).pad(14.0, 8.0).round(R3).fill(t.float.fade(0.9)).ring(0.5, t.line).solid().kid(pick).kid(bar).kid(under);
    if !fresh { e = e.alpha(0.55); }
    plate.set(rect(room.mid().x - wide / 2.0 - 14.0, room.bottom() - high - 12.0, wide + 28.0, high), e.w(wide + 28.0));
}
