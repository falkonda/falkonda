//! The page that asks what a part stands: the question on the left, the answer on the right, arrows, colours and their scale on the part.
use ecad_say::{Said, say};
use super::V;
use super::marks::{Ink, Mark, Plate, Stroke, Word};
use super::right::{frame, title};
use crate::about::{face_name, up};
use crate::app::*;
use crate::going::line_of;
use crate::kit::*;
use crate::num::{How, N};
use crate::theme::*;
use crate::trial::{Add, Hand, Mood as Say, Page, beside, degrees, faces_name, grip_name, missing, mpa, newton, push_name, rows, stronger, trust, verdict};
use crate::work::{Sel, Work, swatch, vec};
use app_doc::trial::{Asks, Finely, Grip, Push, Trial, Warm, Warmth, Way};
use app_doc::{Face, tables::material};
use app_ui::el::{Cursor, Put, Side, To, col, draw, icon, row, text};
use app_ui::geom::{Color, Pt, pt, rect};
use kern_math::Vec3;

fn page(a: &App) -> Option<(&Page, &Trial, &Work)> { let w = a.work()?; Some((a.test()?, &w.part.trial, w)) }
fn n(id: u32, k: &'static str) -> N { N::Trial(id, k) }
fn unit(t: &Trial, id: u32) -> &'static str { match t.push(id).map(|l| l.push) { Some(Push::Force) => "N", Some(Push::Pressure) => ecad_say::code("MPa"), Some(Push::Twist) => ecad_say::code("Nm"), None => if t.warm(id).is_some_and(|w| w.kind == Warmth::Kept) { "°C" } else { "W" } } }
fn num(v: &V<'_>, name: impl ecad_say::Say, q: N, unit: &str) -> El { row().min_h(34.0).gap(10.0).justify(Put::Between).kid(line(name, body(), v.t.ink2)).kid(row().gap(5.0).kid(v.a.num(q, "panel", How::Plain)).maybe((!unit.is_empty()).then(|| text(unit, body()).ink(v.t.ink3)))) }
fn little(t: T, s: impl ecad_say::Say) -> El { para(s, size(14.0), t.ink3) }
fn warm_name(w: &Warm) -> Said { match w.kind { Warmth::Heats => say!("Heat source"), Warmth::Kept => say!("Kept at"), Warmth::Covered => say!("Covered") } }
fn warm_icon(w: &Warm) -> &'static str { match w.kind { Warmth::Heats => Add::Heats, Warmth::Kept => Add::Kept, Warmth::Covered => Add::Covered }.about().0 }
fn push_icon(p: Push) -> &'static str { match p { Push::Force => Add::Force, Push::Pressure => Add::Pressure, Push::Twist => Add::Twist }.about().0 }

// ---- left: the question ----
fn plus(t: T, id: &'static str, tip: impl ecad_say::Say, does: Act) -> El { ib_small(t, "plus", false, does).id(id).tip(tip, "", "") }
fn heading(t: T, name: impl ecad_say::Say, more: Option<El>) -> El { row().min_h(36.0).pads(8.0, 0.0, 2.0, 0.0).kid(line(name, size(14.0).weight(600), t.ink2).grow(1.0)).maybe(more) }
/// Something that holds, pushes or warms, with its number where it can be changed at once.
fn thing(v: &V<'_>, w: &Work, id: u32, ic: &'static str, c: Color, name: impl ecad_say::Say, faces: &[Face], number: bool) -> El {
    let t = v.t;
    let on = v.a.test().is_some_and(|p| p.pick == Some(id));
    let gone = !faces.iter().any(|f| w.find_face(f).is_some());
    let e = row().id(("thing", id)).min_h(46.0).margin(0.0, -8.0, 0.0, -8.0).pad(8.0, 4.0).gap(9.0).round(R2).cursor(Cursor::Hand).click(act(move |a| a.trial_look(Some(id))))
        .kid(icon(ic, 20.0).ink(c)).kid(col().grow(1.0).kid(line(name, mid(), if on { t.blue_ink } else { t.ink })).kid(line(faces_name(w, faces), small(), if gone { t.red } else { t.ink3 })))
        .maybe(number.then(|| row().gap(4.0).kid(v.a.num(n(id, "size"), "list", How::Plain)).kid(text(unit(&w.part.trial, id), small()).ink(t.ink3))));
    if on { e.fill(t.blue_soft) } else { e.hover(t.hover).press(t.press) }
}
fn choose<K: PartialEq + Copy + 'static>(t: T, id: &'static str, list: &[(K, ecad_say::Said)], now: K, set: impl Fn(&mut Trial, K) + Copy + 'static) -> El {
    seg_words(t, id, list.iter().map(|(k, n)| { let k = *k; (None, n.clone(), k == now, act(move |a| { a.trial_set(|p| set(p, k)); })) }).collect())
}

pub fn left(v: &mut V<'_>) -> El {
    let (a, t) = (v.a, v.t);
    let Some((p, tr, w)) = page(a) else { return row() };
    let heat = tr.asks == Asks::Heat;
    let ask = col().pads(12.0, 16.0, 12.0, 16.0).gap(8.0)
        .kid(seg(t, "asks", true, vec![(None, say!("Strength"), !heat, act(|a| a.trial_asks(Asks::Strength))), (None, say!("Heat"), heat, act(|a| a.trial_asks(Asks::Heat)))]))
        .kid(little(t, if heat { say!("How hot does it get, and how fast?") } else { say!("Does it hold, and how far does it bend?") }));
    let mut e = col().id("left").scroll().pads(0.0, 0.0, 16.0, 0.0).kid(ask);
    if heat {
        let mut s = section(t, false).kid(heading(t, say!("What warms it"), Some(plus(t, "add-heat", say!("Add a heat source"), act(|a| a.trial_add(Add::Heats))))));
        if tr.warms.is_empty() { s = s.kid(little(t, say!("Nothing yet. Pick the face under a chip, a motor or a heater."))); }
        for h in &tr.warms { s = s.kid(thing(v, w, h.id, warm_icon(h), if h.kind == Warmth::Covered { t.ink3 } else { t.orange }, warm_name(h), &h.faces, h.kind != Warmth::Covered)); }
        let dull = tr.dull;
        let air = section(t, false).kid(heading(t, say!("The air around it"), None)).kid(num(v, say!("Temperature"), n(0, "air"), "°C"))
            .kid(choose(t, "wind", &[(0.0, say!("Still")), (1.0, say!("Draught")), (4.0, say!("Fan"))], tr.wind, |t, k| t.wind = k).margin(4.0, 0.0, 4.0, 0.0)).maybe((tr.wind > 0.0).then(|| num(v, say!("Wind"), n(0, "wind"), "m/s")))
            .kid(switch(t, say!("Painted or anodised"), dull, act(move |a| { a.trial_set(|t| t.dull = !dull); })).tip(say!("Painted or anodised"), "", say!("Such a surface gives off much more heat than blank metal")));
        e = e.kid(s).kid(air);
    } else {
        let now = tr.case().map(|c| c.id);
        let mut s = section(t, false).kid(heading(t, say!("Load cases"), Some(plus(t, "add-case", say!("Add a load case"), act(|a| { a.trial_look(None); a.trial_set(|t| { t.case_mut(); t.add_case(None) }); })))));
        if tr.cases.len() < 2 { s = s.kid(little(t, say!("One is enough to begin. Add more for loads that come at different times."))); }
        else { for c in &tr.cases {
            let id = c.id;
            let q = p.questions().iter().find(|q| q.case == id);
            let told = q.filter(|q| p.lack_of(q).is_none()).and_then(|q| p.answer_to(q).map(|a| (a, q))).and_then(|(a, q)| Some((a.strain.as_ref()?.holds / q.ask.times(), verdict(q, a).mood)));
            let e = row().id(("case", id)).min_h(36.0).margin(0.0, -8.0, 0.0, -8.0).pads(0.0, 2.0, 0.0, 8.0).gap(6.0).round(R2).cursor(Cursor::Hand).click(act(move |a| { a.trial_look(None); a.trial_set(|t| t.now = id); }))
                .kid(if matches!(a.naming.as_ref().map(|n| &n.what), Some(Named::Case(c)) if *c == id) { super::left::naming(v) } else { line(c.name.clone(), if now == Some(id) { bold() } else { body() }, if now == Some(id) { t.blue_ink } else { t.ink }).grow(1.0) })
                .maybe(told.map(|(r, m)| text(format!("{} ×", if r > 1000.0 { "1000".into() } else { fmt(r, if r < 10.0 { 1 } else { 0 }) }), mid().even()).ink(mood_ink(t, m))))
                .kid(ib_small(t, "more", false, act(move |a| a.case_menu(id))).id(("case-more", id)));
            s = s.kid(if now == Some(id) { e.fill(t.blue_soft) } else { e.hover(t.hover).press(t.press) });
        } }
        e = e.kid(s);
        let mut s = section(t, false).kid(heading(t, say!("Pulls on it"), Some(plus(t, "add-load", say!("Add a load"), act(|a| a.add_menu(app_ui::el::key("add-load")))))));
        let loads = tr.case().map_or(&[][..], |c| &c.loads[..]);
        let weight = tr.case().is_some_and(|c| c.weight);
        if loads.is_empty() && !weight { s = s.kid(little(t, say!("Nothing yet. Add a force, a pressure or a twist."))); }
        for l in loads { s = s.kid(thing(v, w, l.id, push_icon(l.push), t.orange, push_name(l.push), &l.faces, true)); }
        s = s.kid(switch(t, say!("Its own weight"), weight, act(move |a| { a.trial_set(|t| t.case_mut().weight = !weight); })));
        if !tr.warms.is_empty() { let both = tr.both; s = s.kid(switch(t, say!("Warmth bends it, too"), both, act(move |a| { a.trial_set(|t| t.both = !both); })).tip(say!("Warmth bends it, too"), "", say!("What gets warm grows. Where it cannot, it pushes. The heat is the one of the page Heat."))); }
        e = e.kid(s);
        let mut s = section(t, false).kid(heading(t, say!("Holds it"), Some(plus(t, "add-hold", say!("Add a hold"), act(|a| a.trial_add(Add::Hold))))));
        if tr.holds.is_empty() { s = s.kid(little(t, say!("Nothing yet. Pick the faces that are screwed down or sit in a bearing."))); }
        for h in &tr.holds { s = s.kid(thing(v, w, h.id, "hold", t.teal, grip_name(h.grip).0, &h.faces, false)); }
        e = e.kid(s);
    }
    let one = if w.shown.len() == 1 { Some(w.shown[0].solid.id) } else { None };
    let mut s = section(t, false).kid(heading(t, say!("Material"), None));
    for b in w.shown.iter().filter(|b| !w.part.look(b.solid.id).hide) {
        let (id, m) = (b.solid.id, w.part.material_of(b.solid.id));
        let k = ("trial-material", id);
        let pick = row().id(k).min_h(32.0).pad(9.0, 0.0).gap(8.0).round(R2).fill(t.field).ring(0.5, t.line).cursor(Cursor::Hand).hover_ring(1.0, t.blue_line).click(act(move |a| a.open_stock(if one.is_some() { vec![] } else { vec![id] })))
            .kid(row().size(13.0, 13.0).shrink(0.0).round(6.5).fill(swatch(m))).kid(line(Said::known(material(m).name), body(), t.ink).grow(1.0)).kid(icon("down", 15.0).ink(t.ink3));
        s = s.maybe(one.is_none().then(|| label(t, &w.body_name(id)))).kid(pick);
    }
    let fine = section(t, false).kid(heading(t, say!("How finely"), None)).kid(choose(t, "finely", &[(Finely::Quick, say!("Quick")), (Finely::Good, say!("Good")), (Finely::Best, say!("Best"))], tr.finely, |t, k| t.finely = k)).kid(little(t, match tr.finely { Finely::Quick => say!("In a second or two"), Finely::Good => say!("In a few seconds"), Finely::Best => say!("Up to a minute") }).margin(6.0, 0.0, 0.0, 0.0));
    e.kid(s).kid(fine)
}
impl App {
    pub fn case_menu(&mut self, id: u32) {
        let many = self.trial_doc().is_some_and(|t| t.cases.len() > 1);
        let l = vec![entry(Some("copy"), say!("Make a copy"), act(move |a| { a.trial_look(None); a.trial_set(|t| t.add_case(Some(id))); })), entry(Some("text"), say!("Rename"), act(move |a| a.rename(Named::Case(id)))),
            entry(Some("trash"), say!("Delete"), act(move |a| { a.trial_look(None); a.trial_set(|t| t.cases.retain(|c| c.id != id)); a.tell_done(say!("The load case is deleted")); })).off(!many)];
        self.open_menu(To::Key(app_ui::el::key(("case-more", id))), Side::BelowEnd, l);
    }
    pub fn add_menu(&mut self, k: u64) {
        let l = [Add::Force, Add::Pressure, Add::Twist].map(|q| { let (ic, name, key, _) = q.about(); entry(Some(ic), name, act(move |a| a.trial_add(q))).key(key) }).into();
        self.open_menu(To::Key(k), Side::BelowEnd, l);
    }
    pub fn way_menu(&mut self, id: u32) {
        let to = |name: Said, w: Way| entry(None, name, act(move |a| { a.trial_set(|t| if let Some(l) = t.push_mut(id) { l.way = w; }); }));
        let l = vec![to(say!("Straight into the face"), Way::Into), to(say!("Straight out of it"), Way::Out), divider(), to(say!("Down"), Way::To([0.0, -90.0])), to(say!("Up"), Way::To([0.0, 90.0])), to(say!("Right"), Way::To([0.0, 0.0])), to(say!("Left"), Way::To([180.0, 0.0])), to(say!("Front"), Way::To([-90.0, 0.0])), to(say!("Back"), Way::To([90.0, 0.0]))];
        self.open_menu(To::Key(app_ui::el::key("way")), Side::BelowEnd, l);
    }
}
fn mood_ink(t: T, m: Say) -> Color { match m { Say::None => t.ink, Say::Good => t.green, Say::Warn => t.amber, Say::Bad => t.red } }

/// A direction in words.
fn way_name(w: Way, d: Vec3) -> Said {
    match w { Way::Into => return say!("Straight into the face"), Way::Out => return say!("Straight out of it"), Way::To(_) => {} }
    let l = [(say!("Right"), Vec3::X), (say!("Left"), -Vec3::X), (say!("Back"), Vec3::Y), (say!("Front"), -Vec3::Y), (say!("Up"), Vec3::Z), (say!("Down"), -Vec3::Z)];
    let (name, k) = l.into_iter().map(|q| (q.0, q.1.dot(d))).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((Said::default(), 1.0));
    let off = k.clamp(-1.0, 1.0).acos().to_degrees();
    if off < 0.5 { name } else { say!("{name}, {}° off", fmt(off, 0)) }
}

// ---- right: the answer, or what is in hand ----
pub fn right(v: &mut V<'_>) -> El {
    let a = v.a;
    let Some((p, tr, w)) = page(a) else { return row() };
    if let Some(Hand::Add(k)) = p.hand { return add_card(v, k); }
    if let Some(id) = p.pick { if tr.hold(id).is_some() { return hold_card(v, p, tr, w, id); } if tr.push(id).is_some() { return load_card(v, p, tr, w, id); } if let Some(q) = tr.warm(id) { return warm_card(v, p, w, q); } }
    if let Some(Sel::Face(f)) = w.one().map(|p| &p.what) { return face_card(v, p, tr, w, f); }
    answer_card(v, p, tr)
}
fn add_card(v: &V<'_>, k: Add) -> El {
    let t = v.t;
    let (ic, name, _, how) = k.about();
    let more = match k { Add::Hold => say!("Bolt holes, a bearing seat, a surface that is glued or lies on something solid."), Add::Force => say!("Its direction can be turned with the arrow afterwards."), Add::Pressure => say!("Air, water or something that lies on the whole face."), Add::Twist => say!("A shaft or a round face turns around its own axis by itself."), Add::Heats => say!("The data sheet of a chip or a motor says how many watts it loses."), Add::Kept => say!("Such as a cooling plate, or a hot pipe."), Add::Covered => say!("Where something lies on it, no heat gets into the air.") };
    frame(t, "trial-add", vec![title(t, Some(ic), name, None), section(t, true).kid(pick_field(t, "trial-face", if k == Add::Hold { t.teal } else { t.orange }, &say!("Click {how}"), true, true, nothing(), None)).kid(little(t, more).margin(10.0, 0.0, 0.0, 0.0))], Some(row().kid(btn(t, None, say!("Cancel"), Look::Plain, act(|a| a.trial_look(None))).grow(1.0))))
}
/// The faces of something, and how to change them.
fn faces_part(v: &V<'_>, p: &Page, w: &Work, id: u32, faces: &[Face]) -> El {
    let t = v.t;
    let on = p.hand == Some(Hand::Faces(id));
    let alike = v.a.trial_alike(id);
    let mut e = section(t, true).kid(label(t, if faces.len() == 1 { say!("Face") } else { say!("Faces") })).kid(pick_field(t, "trial-face", t.blue, &faces_name(w, faces), false, on, act(move |a| { if let Some(p) = &mut a.test { p.hand = if on { None } else { Some(Hand::Faces(id)) }; } a.dirty = true; }), None))
        .kid(little(t, if on { say!("Click more faces to add them, or one of them again to leave it out. Enter when done.") } else { say!("Click here to add faces or take some out.") }).margin(6.0, 0.0, 0.0, 0.0));
    if !alike.is_empty() { let k = alike.len() + 1; e = e.kid(btn(t, Some("alike"), &say!("Take all {k} alike"), Look::Plain, act(move |a| { let l = alike.clone(); a.trial_set(|t| if let Some(f) = t.faces_mut(id) { f.extend(l); }); })).margin(10.0, 0.0, 0.0, 0.0)); }
    e
}
fn done(t: T, id: u32) -> Option<El> { Some(row().gap(8.0).kid(btn(t, None, say!("Done"), Look::Main, act(|a| a.trial_look(None))).grow(1.0)).kid(btn(t, Some("trash"), say!("Take away"), Look::Plain, act(move |a| a.trial_remove(id))).tip(say!("Take it away"), "Del", ""))) }

fn hold_card(v: &V<'_>, p: &Page, tr: &Trial, w: &Work, id: u32) -> El {
    let t = v.t;
    let Some(h) = tr.hold(id) else { return row() };
    let grip = h.grip;
    let mut l = vec![title(t, Some("hold"), say!("Hold"), None), faces_part(v, p, w, id, &h.faces),
        section(t, false).kid(heading(t, say!("How it holds"), None)).kid(seg(t, "grip", true, [Grip::Fixed, Grip::Slides, Grip::Turns].into_iter().map(|g| (None, grip_name(g).0, g == grip, act(move |a| { a.trial_set(|t| if let Some(h) = t.hold_mut(id) { h.grip = g; }); }))).collect())).kid(little(t, grip_name(grip).1).margin(6.0, 0.0, 0.0, 0.0))];
    if let Some((a, k, true)) = &p.on && let Some((_, f, m)) = a.strain.as_ref().and_then(|s| s.taken.iter().find(|q| q.0 == id)) {
        let long = |q: &[f64; 3]| q.iter().map(|v| v * v).sum::<f64>().sqrt() * k;
        l.push(section(t, false).kid(kv(t, say!("It carries"), value(t, newton(long(f))))).maybe((long(m) > 1.0).then(|| kv(t, say!("and a twist of"), value(t, crate::trial::sized(Push::Twist, long(m) / 1000.0))))));
    }
    frame(t, "trial-hold", l, done(t, id))
}
fn load_card(v: &V<'_>, p: &Page, tr: &Trial, w: &Work, id: u32) -> El {
    let t = v.t;
    let Some(l) = tr.push(id) else { return row() };
    let seat = p.seat(id);
    let round = seat.is_some_and(|s| s.round.is_some());
    let like = match l.push {
        Push::Force => say!("The weight of {} kg.", fmt(crate::trial::about3(l.size / 9.81), 2)),
        Push::Twist => say!("Like {} kg on a lever 1 m long.", fmt(crate::trial::about3(l.size / 9.81), 2)),
        Push::Pressure => { let bar = fmt(l.size * 10.0, 2); seat.map_or_else(|| say!("That is {bar} bar."), |s| say!("That is {bar} bar, together {} on this face.", newton(l.size * s.area))) }
    };
    let mut out = vec![title(t, Some(push_icon(l.push)), push_name(l.push), None),
        section(t, true).kid(row().min_h(44.0).gap(6.0).kid(v.a.num(n(id, "size"), "panel", How::Big)).kid(text(unit(tr, id), size(18.0)).ink(t.ink2))).kid(little(t, like)), faces_part(v, p, w, id, &l.faces).line_top(t.line2)];
    if l.push != Push::Pressure && let Some((d, _)) = p.way(id) {
        let twist = l.push == Push::Twist;
        let way = l.way;
        out.push(section(t, false).kid(heading(t, if twist { say!("Turns around") } else { say!("Direction") }, None)).kid(select(t, "way", None, &if twist && round && way == Way::Into { say!("Its own axis") } else { way_name(if round && matches!(way, Way::Into | Way::Out) { Way::To([0.0; 2]) } else { way }, d) }, 32.0, move |a, _| a.way_menu(id)))
            .kid(num(v, say!("Turned"), n(id, "turn"), "").margin(6.0, 0.0, 0.0, 0.0)).kid(num(v, say!("Tilted up"), n(id, "tilt"), ""))
            .kid(link(t, say!("Turn it around"), act(move |a| { a.trial_set(|t| if let Some(l) = t.push_mut(id) { l.way = Way::of([-d.x, -d.y, -d.z].map(|v| if v == 0.0 { 0.0 } else { v })); }); })).margin(6.0, 0.0, 0.0, 0.0)));
    }
    if l.push == Push::Force && round { let even = l.even; out.push(section(t, false).kid(heading(t, say!("In the round hole it"), None)).kid(seg(t, "even", true, [(say!("Leans like a pin"), false), (say!("Pulls evenly"), true)].into_iter().map(|(n, k)| (None, n, even == k, act(move |a| { a.trial_set(|t| if let Some(l) = t.push_mut(id) { l.even = k; }); }))).collect()))); }
    frame(t, "trial-load", out, done(t, id))
}
fn warm_card(v: &V<'_>, p: &Page, w: &Work, q: &Warm) -> El {
    let t = v.t;
    let id = q.id;
    let mut l = vec![title(t, Some(warm_icon(q)), warm_name(q), None)];
    let say = match q.kind { Warmth::Heats => say!("This much heat goes in here all the time."), Warmth::Kept => say!("Something strong keeps it at this temperature."), Warmth::Covered => say!("No heat gets into the air here.") };
    l.push(section(t, true).maybe((q.kind != Warmth::Covered).then(|| row().min_h(44.0).gap(6.0).kid(v.a.num(n(id, "size"), "panel", How::Big)).kid(text(unit(&w.part.trial, id), size(18.0)).ink(t.ink2)))).kid(little(t, say)));
    l.push(faces_part(v, p, w, id, &q.faces).line_top(t.line2));
    if let Some((a, _, true)) = &p.on && let Some(x) = a.warmed.as_ref().and_then(|h| h.into.iter().find(|x| x.0 == id)) && q.kind == Warmth::Kept { l.push(section(t, false).kid(kv(t, if x.1 >= 0.0 { say!("It gives") } else { say!("It takes") }, value(t, format!("{} W", fmt(x.1.abs(), 2)))))); }
    frame(t, "trial-warm", l, done(t, id))
}
fn face_card(v: &V<'_>, p: &Page, tr: &Trial, w: &Work, f: &Face) -> El {
    let t = v.t;
    let heat = tr.asks == Asks::Heat;
    let mut l = vec![title(t, None, up(face_name(w, f)), None)];
    if let (Some((a, k, _)), Some((b, i))) = (&p.on, w.find_face(f)) && let Some((lo, hi)) = (0..a.drawn.len()).find(|q| p.body(*q) == b).and_then(|q| a.drawn[q].as_ref()?.span(i as u32)) {
        let s = section(t, true);
        l.push(if heat { s.kid(kv(t, say!("Warmest here"), value(t, degrees(hi * k)))).kid(kv(t, say!("Coolest here"), value(t, degrees(lo * k)))) } else { s.kid(kv(t, say!("Highest stress here"), value(t, mpa(hi * k)))) });
    }
    let list: &[(Add, Said)] = if heat { &[(Add::Heats, say!("Heat goes in here")), (Add::Kept, say!("Keep it at a temperature")), (Add::Covered, say!("Something covers it"))] } else { &[(Add::Hold, say!("Hold it here")), (Add::Force, say!("Pull or push on it")), (Add::Pressure, say!("Press on it")), (Add::Twist, say!("Twist it"))] };
    l.push(col().pads(6.0, 7.0, 10.0, 7.0).line_top(t.line2).kids(list.iter().map(|(k, name)| { let k = *k; let q = k.about(); action(t, q.0, name, q.2, act(move |a| a.trial_add(k))) })));
    frame(t, "trial-face", l, None)
}
fn answer_card(v: &V<'_>, p: &Page, tr: &Trial) -> El {
    let (a, t) = (v.a, v.t);
    let heat = tr.asks == Asks::Heat;
    let working = |head: Said, say: Said| vec![title(t, None, head, Some(para(say, body(), t.ink2)))];
    let Some(q) = p.question() else { return frame(t, "trial", working(say!("Working it out"), say!("The first answer is here in a moment.")), None) };
    if let Some(l) = p.lack_of(q) {
        let (head, say, way) = missing(&l, heat);
        let mut e = section(t, true);
        if let Some((name, k)) = way { e = e.kid(btn(t, Some(k.about().0), name, Look::Main, act(move |a| a.trial_add(k)))); }
        if matches!(l, app_trial::Lack::Unmade) { e = e.kid(btn(t, None, say!("Choose a material"), Look::Main, act(|a| a.open_stock(vec![])))); }
        if matches!(l, app_trial::Lack::NoLoad) { e = e.kid(link(t, say!("Only its own weight"), act(|a| { a.trial_set(|t| t.case_mut().weight = true); })).margin(10.0, 0.0, 0.0, 0.0)); }
        let mut l = vec![title(t, None, head, Some(para(say, body(), t.ink2))), e];
        if matches!(p.lack_of(q), Some(app_trial::Lack::NoHold)) { l.push(section(t, false).kid(heading(t, say!("Three steps"), None)).kid(para(say!("1. Click what holds the part.\n2. Click what pulls on it, and say how much.\n3. Read here whether it holds."), body(), t.ink2))); }
        return frame(t, "trial", l, None);
    }
    let bar = p.share().filter(|_| p.on.as_ref().is_none_or(|o| !o.2 || o.0.rough)).map(|s| line_of(a, t, Some(s), true).h(3.0));
    let Some(ans) = p.answer_to(q) else { let mut l = working(say!("Working it out"), if p.on.is_some() { say!("The colours still show the answer before.") } else { say!("The first answer is here in a moment.") }); l.push(section(t, true).maybe(bar)); return frame(t, "trial", l, None) };
    let say = verdict(q, ans);
    let top = col().pads(8.0, 16.0, 12.0, 16.0).gap(3.0).kid(para(say.head.clone(), size(21.0).weight(650), mood_ink(t, say.mood))).kid(para(say.text.clone(), body(), t.ink)).kid(bar.unwrap_or_else(|| row().h(3.0)).margin(6.0, 0.0, 0.0, 0.0));
    let mut l = vec![top];
    let mut e = section(t, true);
    for (k, s) in rows(q, ans) { e = e.kid(row().min_h(30.0).gap(10.0).justify(Put::Between).kid(para(k, body(), t.ink2).shrink(1.0)).kid(value(t, s).shrink(0.0))); }
    if !heat { e = e.kid(kv(t, say!("Mass"), value(t, grams(ans.grams)))).kid(num(v, say!("You want at least"), n(0, "want"), "×")); }
    l.push(e);
    if matches!(say.mood, Say::Bad | Say::Warn) {
        let mut e = section(t, false).kid(heading(t, say!("What helps"), None));
        if heat {
            if !tr.dull { e = e.kid(action(t, "sun", say!("Paint or anodise it"), "", act(|a| { a.trial_set(|t| t.dull = true); }))); }
            if tr.wind == 0.0 { e = e.kid(action(t, "redo", say!("Let a fan blow on it"), "", act(|a| { a.trial_set(|t| t.wind = 4.0); }))); }
            e = e.kid(little(t, say!("More surface helps most: fins, or a larger plate screwed on.")));
        } else {
            let list = stronger(q, ans);
            for (m, r, g) in &list { let id = m.id; e = e.kid(row().id(("better", id)).min_h(40.0).margin(0.0, -8.0, 0.0, -8.0).pad(8.0, 3.0).gap(10.0).round(R2).cursor(Cursor::Hand).hover(t.hover).press(t.press).click(act(move |a| a.set_material(&[], id))).kid(row().size(13.0, 13.0).shrink(0.0).round(6.5).fill(swatch(id))).kid(col().grow(1.0).kid(line(Said::known(m.name), mid(), t.ink)).kid(line(say!("{} × as strong as needed, {}", fmt(*r, 1), grams(*g)), small(), t.ink3)))); }
            if tr.both && !tr.warms.is_empty() { e = e.kid(little(t, say!("Let it grow: a face that slides instead of being fixed takes the push away.")).margin(0.0, 0.0, 6.0, 0.0)); }
            e = e.kid(little(t, if matches!(ans.strain.as_ref().map(|s| s.peak.trust), Some(app_trial::Trust::Sharp)) { say!("Fillet the sharp corner at the weakest spot, that costs almost nothing. Then make it thicker there.") } else { say!("Make it thicker at the weakest spot, or hold it closer to the load.") }));
        }
        l.push(e);
    }
    l.push(section(t, false).kid(heading(t, say!("How far to trust it"), None)).kids(trust(q, ans).into_iter().map(|s| little(t, s).margin(0.0, 0.0, 6.0, 0.0))));
    frame(t, "trial", l, Some(row().kid(btn_key(t, if heat { say!("Show the warmest spot") } else { say!("Show the weakest spot") }, "W", act(|a| a.trial_weakest())).grow(1.0))))
}

// ---- the strip and the stage ----
pub fn strip(v: &V<'_>, r: El, tool: &dyn Fn(&'static str, Said, bool, Act) -> El, rule: &dyn Fn() -> El) -> El {
    let Some((p, tr, w)) = page(v.a) else { return r };
    let mut r = r.kid(tool("left", say!("Back to the part"), false, act(|a| a.close_trial())).id("trial-back").tip(say!("Back to the part"), "Esc", say!("What holds and pulls stays with the part"))).kid(rule());
    for k in if tr.asks == Asks::Heat { &Add::HEAT[..] } else { &Add::STRENGTH[..] } { let k = *k; let (ic, name, key, how) = k.about(); r = r.kid(tool(ic, name.clone(), p.hand == Some(Hand::Add(k)), act(move |a| a.trial_add(k))).id(("trial-tool", k)).tip(name, key, say!("Click {how}"))); }
    r.kid(rule()).kid(tool("section", say!("Section"), w.cut.open, act(|a| a.start("section"))).tip(say!("Section"), "X", say!("Cut the view open")))
        .kid(tool("info", say!("How to"), false, act(|a| a.open_guide("parts/strength-and-heat.md"))).tip(say!("How to"), "F1", say!("Strength and heat, step by step")))
}

/// The same colours as on the part, `v` from 0 to 1.
pub fn ramp(v: f32) -> Color {
    let l = [[0.10, 0.20, 0.42], [0.22, 0.50, 0.72], [0.86, 0.89, 0.82], [0.96, 0.62, 0.22], [0.72, 0.10, 0.10f32]];
    let x = v.clamp(0.0, 1.0) * 4.0;
    let i = (x as usize).min(3);
    let k = x - i as f32;
    let c = |j: usize| l[i][j] + (l[i + 1][j] - l[i][j]) * k;
    Color([c(0), c(1), c(2), 1.0])
}

/// Arrows, words and the scale on the part.
pub fn over(v: &mut V<'_>, plate: &mut Plate) {
    let (a, t) = (v.a, v.t);
    let Some((p, tr, w)) = page(a) else { return };
    foot(v, plate, p, tr, w);
    if w.flight.is_some() || w.tool.is_some() { return; }
    let mut list = vec![];
    if tr.asks == Asks::Heat {
        for h in tr.warms.iter().filter(|h| h.kind != Warmth::Covered) { if let Some(s) = p.seat(h.id) { list.push(Mark::Label { p: vec(s.on), d: pt(-34.0, -40.0), words: vec![if h.kind == Warmth::Heats { Word::Told(n(h.id, "size"), |v| say!("{} W", fmt(v, 2))) } else { Word::Told(n(h.id, "size"), |v| say!("{} °C", fmt(v, 1))) }], cut: true }); } }
    } else {
        for l in tr.case().into_iter().flat_map(|c| &c.loads) { arrow(plate, p, w, l, &mut list, t); }
        for h in &tr.holds { if let Some(s) = p.seat(h.id).filter(|_| p.on.is_none() || p.pick == Some(h.id)) { list.push(Mark::Label { p: vec(s.on), d: pt(-34.0, 40.0), words: vec![Word::Say(grip_name(h.grip).0)], cut: false }); } }
    }
    // the hardest or the warmest place
    if let (Some((ans, k, _)), Some(q)) = (&p.on, a.trial_peak()) && p.pick.is_none() && p.hand.is_none() {
        let say = if tr.asks == Asks::Heat { ans.warmed.as_ref().map(|h| say!("Warmest {}", degrees(h.most.1))) } else { ans.strain.as_ref().map(|s| say!("Highest {}", mpa(s.peak.stress * k))) };
        if let Some(s) = say {
            let at = p.moved(p.body(q.body), vec(q.at));
            // not under the buttons at the right edge
            let (side, up) = if w.seen_at(at).x + 44.0 + 130.0 > plate.room.right() - 90.0 { (-44.0, -88.0) } else { (44.0, -46.0) };
            list.push(Mark::Label { p: at, d: pt(side, up), words: vec![Word::Say(s)], cut: false });
        }
    }
    plate.marks(v, list);
    // what the picture says under the pointer
    if let (Some(x), Some(at), None) = (p.read, a.at, a.grab) {
        let s = if tr.asks == Asks::Heat { Said::from(degrees(x)) } else { mpa(x) };
        let r = plate.room;
        plate.els.push(row().abs(Some(at.x - r.x + 16.0), Some(at.y - r.y + 14.0), None, None).h(24.0).pad(8.0, 0.0).round(R1).fill(t.main).through().kid(text(s, small().even()).ink(t.main_ink)));
    }
}
fn arrow(plate: &mut Plate, p: &Page, w: &Work, l: &app_doc::trial::Load, list: &mut Vec<Mark>, t: T) {
    let (Some(s), Some((d, spots))) = (p.seat(l.id), p.way(l.id)) else { return };
    let e = w.eye();
    let c = if p.pick == Some(l.id) { t.blue } else { t.orange };
    let id = l.id;
    let ink = |plate: &mut Plate, pts: Vec<Pt>, wide: f32| {
        let Some([b, q]) = pts.last_chunk::<2>().copied() else { return };
        let u = (q - b).unit();
        let head = wide * 3.6;
        let mut pts = pts;
        let far = (q - b).len();
        if far > head * 0.7 { if let Some(z) = pts.last_mut() { *z = q - u * (head * 0.7); } }
        plate.inks.push(Ink::Line(Stroke { pts, w: wide, c, dash: None }));
        let side = u.side() * (head * 0.55);
        plate.inks.push(Ink::Tip(q, q - u * head + side, q - u * head - side, c));
    };
    let body = p.which_of(w, &l.faces);
    // a pin sits in the middle of its hole
    let base = p.moved(body, vec(if s.round.is_some() { s.mid } else { s.on }));
    let long = 74.0 + 40.0 * (l.size.abs().max(1.0).log10() / 4.0).clamp(0.0, 1.0);
    let mpx = e.pixel(base);
    let seen = |q: Vec3| w.seen_at(q);
    match l.push {
        Push::Pressure => {
            for (q, n) in spots { let q = p.moved(body, *q); ink(plate, vec![seen(q + *n * (mpx * 34.0)), seen(q + *n * (mpx * 2.0))], 2.2); }
            list.push(Mark::Label { p: base + vec(s.out) * (mpx * 34.0), d: pt(34.0, -34.0), words: vec![Word::Told(n(id, "size"), |v| say!("{} MPa", fmt(v, 3)))], cut: true });
        }
        Push::Twist => {
            let mid = p.moved(body, vec(s.mid));
            let u = d.any_perp().unwrap_or(Vec3::X);
            let q = d.cross(u);
            let r = mpx * 46.0;
            let pts: Vec<Vec3> = (0..=40).map(|i| { let a = (-0.2 + i as f64 / 40.0 * 1.45) * std::f64::consts::PI; mid + (u * a.cos() + q * a.sin()) * r }).collect();
            ink(plate, pts.iter().map(|q| seen(*q)).collect(), 4.0);
            let end = mid + d * (mpx * long);
            plate.inks.push(Ink::Line(Stroke { pts: vec![seen(mid), seen(end)], w: 1.5, c, dash: Some([6.0, 4.0]) }));
            if p.pick == Some(id) { plate.els.push(knob(plate, seen(end), id, mid, false, long, t)); }
            list.push(Mark::Label { p: pts[20], d: beside(seen(pts[20]) - seen(mid)), words: vec![Word::Told(n(id, "size"), |v| say!("{} Nm", fmt(v, 3)))], cut: true });
        }
        Push::Force => {
            // a load that points into the material pushes from outside, all others pull away from it
            let push = d.dot(vec(s.out)) < -0.45;
            let end = base + if push { -d } else { d } * (mpx * long);
            let (from, to) = if push { (end, base) } else { (base, end) };
            let (x, y) = (seen(from), seen(to));
            // straight at the eye there is no line to see
            if (y - x).len() < 9.0 { plate.inks.push(Ink::Dot(y, 7.0, c)); } else { ink(plate, vec![x, y], 5.0); }
            if p.pick == Some(id) { plate.els.push(knob(plate, seen(end), id, base, push, long, t)); }
            list.push(Mark::Label { p: end, d: beside(seen(end) - seen(base)), words: vec![Word::Told(n(id, "size"), |v| say!("{} N", wide(v)))], cut: true });
        }
    }
}
fn knob(plate: &Plate, m: Pt, id: u32, base: Vec3, flip: bool, long: f64, t: T) -> El {
    let r = plate.room;
    draw(move |b, n| { let k = if n.hover { 1.18 } else { 1.0 }; b.disc(n.r.mid(), 7.5 * k, t.field, 2.5 * k, t.blue); }).id(("knob", id)).size(34.0, 34.0).round(17.0).cursor(Cursor::Grab).drag(move |d| Some(act(move |a| a.trial_turn(id, base, flip, long, d)))).tip(say!("Turn it"), "", say!("It catches on straight directions. With Alt it goes anywhere.")).abs(Some(m.x - 17.0 - r.x), Some(m.y - 17.0 - r.y), None, None)
}
/// The scale of the colours, and how the bending is drawn.
fn foot(v: &V<'_>, plate: &mut Plate, p: &Page, tr: &Trial, w: &Work) {
    let t = v.t;
    let Some((ans, k, fresh)) = &p.on else { return };
    let heat = tr.asks == Asks::Heat;
    let (lo, hi) = (p.low, p.top);
    let room = plate.room;
    let wide = 300f32.min(room.w - 40.0);
    // where it gives way or gets weak, and the highest value there is
    let (limit, most) = if heat { (ans.warmed.as_ref().map_or(f64::MAX, |h| h.weak.2), hi) } else { ans.strain.as_ref().map_or((f64::MAX, hi), |s| (s.limit, s.peak.stress * k)) };
    let at = move |x: f64| ((x - lo) / (hi - lo).max(1e-12)).clamp(0.0, 1.0) as f32;
    let (red, high) = ((limit <= hi * 1.0001).then(|| at(limit)), at(most));
    let bar = draw(move |b, n| {
        let r = n.r;
        let m = 60;
        for i in 0..m { b.part(rect(r.x + r.w * i as f32 / m as f32, r.y + 5.0, r.w / m as f32 + 0.5, 9.0), 0.0, 0, ramp((i as f32 + 0.5) / m as f32)); }
        if let Some(x) = red { b.fill(rect(r.x + r.w * x - 1.5, r.y + 1.0, 3.0, 17.0), 0.0, t.red); }
        let x = r.x + r.w * high;
        b.triangle(pt(x - 5.0, r.y - 2.0), pt(x + 5.0, r.y - 2.0), pt(x, r.y + 5.0), t.ink);
    }).size(wide, 18.0);
    let say = |x: f64| if heat { Said::from(degrees(x)) } else { mpa(x) };
    let under = row().w(wide).kid(text(if heat { say(lo) } else { Said::same("0") }, small().even()).ink(t.ink2)).kid(gap()).maybe(red.map(|_| text(if heat { say!("weaker from the red line on") } else { say!("gives way at the red line") }, small()).ink(t.red))).kid(gap()).kid(text(say(hi), small().even()).ink(t.ink2));
    let mut e = col().gap(2.0).pad(14.0, 8.0).round(R3).fill(t.float.fade(0.9)).ring(0.5, t.line).solid().kid(bar).kid(under);
    let mut high = 58.0;
    if !heat {
        let swing = p.swing;
        e = e.kid(if w.cut.open { row().min_h(30.0).kid(text(say!("Bending is not shown in a cut"), small()).ink(t.ink3)) } else { row().min_h(30.0).gap(6.0).kid(text(say!("Bending shown"), small()).ink(t.ink2)).kid(v.a.num(n(0, "swell"), "foot", How::Plain)).kid(text("×", small()).ink(t.ink3)).kid(gap()).kid(row().gap(7.0).cursor(Cursor::Hand).id("swing").click(act(move |a| if let Some(p) = &mut a.test { p.swing = !swing; })).kid(text(say!("Swing"), small()).ink(t.ink2)).kid(crate::kit::knob(t, swing))) });
        high = 90.0;
    }
    if !fresh { e = e.alpha(0.55); }
    let r = rect(room.mid().x - wide / 2.0 - 14.0, room.bottom() - high - 12.0, wide + 28.0, high);
    plate.set(r, e.w(wide + 28.0));
}
pub fn hint(a: &App) -> Said {
    let Some(p) = a.test() else { return Said::default() };
    match (p.hand, p.pick) {
        (Some(Hand::Add(k)), _) => say!("**Click** {}. **Esc** leaves it", k.about().3),
        (Some(Hand::Faces(_)), _) => say!("**Click** faces to add them or take them out. **Enter** when done"),
        (None, Some(id)) if a.trial_doc().and_then(|t| t.push(id)).is_some_and(|l| l.push == Push::Force) => say!("**Drag the round knob** to turn the arrow, **Shift + click** adds a face, **Del** takes it away"),
        (None, Some(_)) => say!("**Shift + click** adds a face, **Del** takes it away"),
        _ if a.trial_doc().is_some_and(|t| t.asks == Asks::Heat) => say!("**Point** at the part to read how warm it is, **click** a face, **W** shows the warmest spot"),
        _ => say!("**Point** at the part to read the stress, **click** a face to hold or pull it, **W** shows the weakest spot"),
    }
}